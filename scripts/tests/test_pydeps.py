"""OR-W3-P-17 (#1666): scripts/pydeps.py lays exactly the wheels of scripts/pydeps.lock.

The one set of third-party Python packages a code cell may import (pydantic-monty
with its client and runtime, and typing-extensions) is checked and installed by
one script from one lock, unpacked into /usr/local without pip and without a venv.
The fake wheels here stand in for the real ones; the real lock is read as it is.
"""
import base64
import hashlib
import json
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

from scripts.tests import kit_time, store_isolation

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "pydeps.py"
LOCK = ROOT / "scripts" / "pydeps.lock"
PY = "cp%d%d" % sys.version_info[:2]
SITE = "lib/python%d.%d/dist-packages" % sys.version_info[:2]


def setUpModule():  # noqa: N802 -- unittest's name
    store_isolation.isolate()


def tearDownModule():  # noqa: N802 -- unittest's name
    store_isolation.restore()


def record_hash(data):
    return "sha256=" + base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()


def fake_wheel(d, name, version, files):
    """A wheel with its RECORD, as a build backend writes it."""
    dist = "%s-%s" % (name.replace("-", "_"), version)
    files = dict(files)
    files["%s.dist-info/METADATA" % dist] = ("Metadata-Version: 2.1\nName: %s\nVersion: %s\n" % (name, version)).encode()
    files["%s.dist-info/WHEEL" % dist] = b"Wheel-Version: 1.0\n"
    record = "".join("%s,%s,%d\n" % (p, record_hash(b), len(b)) for p, b in files.items())
    record += "%s.dist-info/RECORD,,\n" % dist
    path = Path(d) / ("%s-py3-none-any.whl" % dist)
    with zipfile.ZipFile(path, "w") as z:
        for p, b in files.items():
            info = zipfile.ZipInfo(p)
            info.external_attr = (0o100755 if "/scripts/" in p else 0o100644) << 16
            z.writestr(info, b)
        z.writestr("%s.dist-info/RECORD" % dist, record)
    return path


def fake_set(d):
    """Two fake wheels and a lock naming them: a module and a program."""
    wheels = Path(d) / "wheels"
    wheels.mkdir()
    a = fake_wheel(wheels, "fake-client", "1.0", {"fake_client/__init__.py": b"X = 1\n"})
    b = fake_wheel(wheels, "fake-runtime", "1.0", {"fake_runtime-1.0.data/scripts/fakebin": b"#!/bin/sh\necho hi\n"})
    lock = {"set": "fake 1.0", "wheels": [
        {"name": "fake-client", "version": "1.0", "python": PY, "file": a.name,
         "sha256": hashlib.sha256(a.read_bytes()).hexdigest(), "url": "https://invalid.example/" + a.name},
        {"name": "fake-runtime", "version": "1.0", "bin": ["fakebin"], "file": b.name,
         "sha256": hashlib.sha256(b.read_bytes()).hexdigest(), "url": "https://invalid.example/" + b.name},
    ]}
    lock_path = Path(d) / "pydeps.lock"
    lock_path.write_text(json.dumps(lock))
    return wheels, lock_path


def run(*args):
    return subprocess.run([sys.executable, "-I", str(SCRIPT), *args],
                          capture_output=True, text=True, timeout=kit_time.HANG)


class Pydeps(unittest.TestCase):
    def test_the_lock_names_version_and_hash_of_every_wheel(self):
        lock = json.loads(LOCK.read_text())
        self.assertEqual("pydantic-monty 1.7.0", lock["set"])
        names = {}
        for w in lock["wheels"]:
            self.assertRegex(w["sha256"], r"^[0-9a-f]{64}$", w["file"])
            dist = "%s-%s-" % (w["name"].replace("-", "_"), w["version"])
            self.assertTrue(w["file"].startswith(dist), w["file"])
            self.assertTrue(w["url"].startswith("https://files.pythonhosted.org/"), w["url"])
            self.assertTrue(w["url"].endswith("/" + w["file"]), w["url"])
            names.setdefault(w["name"], set()).add(w["version"])
        self.assertEqual({"pydantic-monty": {"1.7.0"}, "pydantic-monty-client": {"1.7.0"},
                          "pydantic-monty-runtime": {"1.7.0"}, "typing-extensions": {"4.16.0"}}, names)
        clients = [w for w in lock["wheels"] if w["name"] == "pydantic-monty-client"]
        self.assertIn("cp312", {w["python"] for w in clients})  # the system Python of every machine
        for w in clients:
            self.assertIn("-%s-%s-manylinux_2_28_x86_64.whl" % (w["python"], w["python"]), w["file"])
        runtime, = [w for w in lock["wheels"] if w["name"] == "pydantic-monty-runtime"]
        self.assertEqual(["monty"], runtime["bin"])

    def test_check_names_what_is_missing(self):
        with tempfile.TemporaryDirectory() as d:
            res = run("check", "--prefix", str(Path(d) / "usr"))
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        lines = res.stdout.strip().splitlines()
        for name, version in (("pydantic-monty", "1.7.0"), ("pydantic-monty-client", "1.7.0"),
                              ("pydantic-monty-runtime", "1.7.0"), ("typing-extensions", "4.16.0")):
            want = "PYDEPS %s %s MISSING sha256=" % (name, version)
            self.assertTrue(any(line.startswith(want) for line in lines), (want, lines))
        self.assertTrue(lines[-1].startswith("PYDEPS-SUMMARY MISSING"), lines[-1])

    def test_a_wheel_with_another_hash_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            wheels, lock = fake_set(d)
            first = sorted(wheels.iterdir())[0]
            with zipfile.ZipFile(first, "a") as z:
                z.writestr("planted.py", b"import os\n")
            prefix = Path(d) / "usr"
            res = run("install", "--lock", str(lock), "--wheels", str(wheels), "--prefix", str(prefix))
            written = sorted(str(p) for p in prefix.rglob("*")) if prefix.exists() else []
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertRegex(res.stdout, r"PYDEPS REFUSED %s sha256 [0-9a-f]{64} is not the lock's [0-9a-f]{64}"
                         % re.escape(first.name))
        self.assertEqual([], written, "nothing is laid when one wheel is refused")

    def test_install_lays_module_and_program_and_check_then_names_the_set(self):
        with tempfile.TemporaryDirectory() as d:
            wheels, lock = fake_set(d)
            prefix = Path(d) / "usr"
            res = run("install", "--lock", str(lock), "--wheels", str(wheels), "--prefix", str(prefix))
            self.assertEqual(0, res.returncode, res.stdout + res.stderr)
            self.assertEqual("X = 1\n", (prefix / SITE / "fake_client" / "__init__.py").read_text())
            program = prefix / "bin" / "fakebin"
            self.assertTrue(program.stat().st_mode & 0o111, "the program is executable")
            check = run("check", "--lock", str(lock), "--prefix", str(prefix))
            self.assertEqual(0, check.returncode, check.stdout + check.stderr)
            lock_hash = hashlib.sha256(lock.read_bytes()).hexdigest()
            self.assertIn("PYDEPS fake-client 1.0 OK sha256=", check.stdout)
            self.assertIn("PYDEPS-SUMMARY OK fake 1.0 lock=%s" % lock_hash, check.stdout)
            # a file changed after the install is named, not passed over
            program.write_text("#!/bin/sh\necho changed\n")
            again = run("check", "--lock", str(lock), "--prefix", str(prefix))
        self.assertEqual(1, again.returncode, again.stdout)
        self.assertIn("PYDEPS fake-runtime 1.0 BROKEN bin/fakebin", again.stdout)

    def test_a_test_that_needs_monty_ends_with_a_sentence_naming_the_script(self):
        # The way for a test that needs the package (strand montyprobe): run
        # `python3 -I scripts/pydeps.py check`; a non-zero exit fails the test
        # with the last line, which says how to lay the set -- never a skip.
        with tempfile.TemporaryDirectory() as d:
            res = run("check", "--prefix", str(Path(d) / "usr"))
        last = res.stdout.strip().splitlines()[-1]
        self.assertNotEqual(0, res.returncode)
        self.assertIn("pydantic-monty 1.7.0 is not laid on this machine", last)
        self.assertIn("sudo python3 -I scripts/pydeps.py install", last)
