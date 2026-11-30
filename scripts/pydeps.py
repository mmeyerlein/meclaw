#!/usr/bin/env python3
"""Lay the one set of third-party Python packages a code cell may import.

OR-W3-P-17 (#1666). No shipped code cell imported anything but the standard
library; code mode in the curator needs pydantic-monty (its client module and
the `monty` worker program of its runtime). `scripts/pydeps.lock` names every
wheel of that set with version and SHA-256. This script fetches them once,
refuses any wheel whose hash differs, and unpacks them into the prefix of the
system Python (default /usr/local: the module into
lib/python3.X/dist-packages, the program into bin/) -- no pip on the target
machine (the system Python is externally managed, PEP 668) and no venv: a cell's
sandbox reads and executes below /usr only, and its runner is the system
`python3`.

    pydeps.py check   [--prefix P] [--lock L]   names the set laid, or what is missing
    pydeps.py fetch   --dest DIR [--python cpXY] [--lock L]   only download and verify
    pydeps.py install [--wheels DIR] [--prefix P] [--lock L]  verify, unpack, check

`check` prints one `PYDEPS <name> <version> OK|MISSING|OTHER|BROKEN` line per
wheel and ends with `PYDEPS-SUMMARY OK <set> lock=<sha256>` (exit 0) or with
one sentence that names what is missing and how to lay it (exit 1). A test that
needs the package runs `check` first and fails with that last line -- it does
not skip. Installing below /usr/local needs root (`sudo python3 -I ...`).
Nothing but the wheel URLs of the lock is ever fetched.
"""
import argparse
import base64
import hashlib
import json
import os
import shutil
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

LOCK = Path(__file__).resolve().with_name("pydeps.lock")
PREFIX = Path("/usr/local")
MARKER = "MECLAW-PYDEPS"  # in the dist-info: the SHA-256 of the wheel it came from
FETCH_TIMEOUT_S = 120
HOW = "sudo python3 -I scripts/pydeps.py install"


class Refused(Exception):
    """A wheel or a lock this script will not lay."""


def this_python():
    return "cp%d%d" % sys.version_info[:2]


def site_dir(prefix):
    return prefix / ("lib/python%d.%d/dist-packages" % sys.version_info[:2])


def load_lock(path):
    lock = json.loads(path.read_text())
    return lock, hashlib.sha256(path.read_bytes()).hexdigest()


def wheels_for(lock, python):
    """The lock's wheels for one interpreter: every pure wheel, the client of its tag."""
    chosen, names = [], []
    for w in lock["wheels"]:
        if w["name"] not in names:
            names.append(w["name"])
        if w.get("python") in (None, python):
            chosen.append(w)
    lacking = [n for n in names if n not in {w["name"] for w in chosen}]
    if lacking:
        raise Refused("the lock has no wheel of %s for %s" % (", ".join(lacking), python))
    return chosen


def dist_name(w):
    return "%s-%s" % (w["name"].replace("-", "_"), w["version"])


def target_of(member, w, prefix):
    """Where one member of a wheel lands; None for parts this set does not lay."""
    data = dist_name(w) + ".data/"
    if member.startswith(data):
        kind, _, rest = member[len(data):].partition("/")
        if kind == "scripts":
            return prefix / "bin" / rest
        if kind in ("purelib", "platlib"):
            return site_dir(prefix) / rest
        return None
    return site_dir(prefix) / member


def record_hash(data):
    return "sha256=" + base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()


def check(lock, lock_hash, prefix):
    """One line per wheel; the summary last. Returns the exit code."""
    missing = []
    try:
        wheels = wheels_for(lock, this_python())
    except Refused as e:
        print("PYDEPS-SUMMARY MISSING %s is not laid on this machine (%s); no wheel fits this Python."
              % (lock["set"], e))
        return 1
    for w in wheels:
        info = site_dir(prefix) / (dist_name(w) + ".dist-info")
        state = "OK"
        if not info.is_dir():
            state = "MISSING"
        elif ((info / MARKER).read_text().strip() if (info / MARKER).is_file() else "") != w["sha256"]:
            state = "OTHER (not laid from the locked wheel)"
        else:
            for line in (info / "RECORD").read_text().splitlines():
                member, digest, _ = (line.rsplit(",", 2) + ["", ""])[:3]
                target = target_of(member, w, prefix) if digest else None
                if target is None:
                    continue
                if not target.is_file() or record_hash(target.read_bytes()) != digest:
                    state = "BROKEN %s" % target.relative_to(prefix)
                    break
        print("PYDEPS %s %s %s sha256=%s" % (w["name"], w["version"], state, w["sha256"]))
        if state != "OK":
            missing.append(w["name"])
    if not missing and prefix == PREFIX and str(site_dir(prefix)) not in sys.path:
        missing.append("%s on sys.path" % site_dir(prefix))
    if missing:
        print("PYDEPS-SUMMARY MISSING %s is not laid on this machine (missing: %s); lay it with: %s"
              % (lock["set"], ", ".join(missing), HOW))
        return 1
    print("PYDEPS-SUMMARY OK %s lock=%s" % (lock["set"], lock_hash))
    return 0


def verified(wheels, src):
    """Every wheel's bytes, each against its lock hash -- all before anything is written."""
    out = []
    for w in wheels:
        path = src / w["file"]
        data = path.read_bytes() if path.is_file() else None
        if data is None:
            raise Refused("%s is not in %s" % (w["file"], src))
        got = hashlib.sha256(data).hexdigest()
        if got != w["sha256"]:
            raise Refused("%s sha256 %s is not the lock's %s" % (w["file"], got, w["sha256"]))
        out.append((w, path))
    return out


def fetch(wheels, dest):
    dest.mkdir(parents=True, exist_ok=True)
    for w in wheels:
        path = dest / w["file"]
        if path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == w["sha256"]:
            continue
        with urllib.request.urlopen(w["url"], timeout=FETCH_TIMEOUT_S) as r:
            data = r.read()
        part = path.with_suffix(".part")
        part.write_bytes(data)
        os.replace(part, path)
    return verified(wheels, dest)


def plan_of(w, path, prefix):
    """(member, target, mode) for every member; refuses a member that leaves the prefix."""
    plan = []
    with zipfile.ZipFile(path) as z:
        for info in z.infolist():
            if info.is_dir():
                continue
            target = target_of(info.filename, w, prefix)
            if target is None:
                continue
            if ".." in Path(info.filename).parts or Path(info.filename).is_absolute():
                raise Refused("%s carries the path %s" % (w["file"], info.filename))
            mode = 0o755 if (info.external_attr >> 16) & 0o111 else 0o644
            plan.append((info.filename, target, mode))
    return plan


def drop_other_versions(w, prefix):
    """A laid version of the same package other than the locked one goes first."""
    stem = w["name"].replace("-", "_") + "-"
    for info in site_dir(prefix).glob(stem + "*.dist-info"):
        if info.name == dist_name(w) + ".dist-info" or not info.name[len(stem):][:1].isdigit():
            continue
        old = dict(w, version=info.name[len(stem):-len(".dist-info")])
        record = info / "RECORD"
        for line in record.read_text().splitlines() if record.is_file() else []:
            target = target_of(line.rsplit(",", 2)[0], old, prefix)
            if target is not None and target.is_file():
                target.unlink()
        shutil.rmtree(info)


def lay(pairs, prefix):
    plans = [(w, path, plan_of(w, path, prefix)) for w, path in pairs]
    for w, path, plan in plans:
        drop_other_versions(w, prefix)
        with zipfile.ZipFile(path) as z:
            for member, target, mode in plan:
                target.parent.mkdir(parents=True, exist_ok=True)
                part = target.with_name(target.name + ".pydeps-part")
                part.write_bytes(z.read(member))
                part.chmod(mode)
                os.replace(part, target)
        info = site_dir(prefix) / (dist_name(w) + ".dist-info")
        (info / "INSTALLER").write_text("meclaw-pydeps\n")
        (info / MARKER).write_text(w["sha256"] + "\n")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("verb", choices=("check", "fetch", "install"))
    ap.add_argument("--lock", type=Path, default=LOCK)
    ap.add_argument("--prefix", type=Path, default=PREFIX)
    ap.add_argument("--wheels", type=Path, help="install: a directory holding the fetched wheels")
    ap.add_argument("--dest", type=Path, help="fetch: where the wheels go")
    ap.add_argument("--python", default=this_python(), help="fetch: the interpreter tag, cpXY")
    a = ap.parse_args(argv)
    lock, lock_hash = load_lock(a.lock)
    if a.verb == "check":
        return check(lock, lock_hash, a.prefix)
    try:
        if a.verb == "fetch":
            if a.dest is None:
                ap.error("fetch needs --dest")
            pairs = fetch(wheels_for(lock, a.python), a.dest)
            for w, path in pairs:
                print("PYDEPS FETCHED %s sha256=%s" % (path.name, w["sha256"]))
            return 0
        wheels = wheels_for(lock, this_python())
        if a.wheels is not None:
            pairs = verified(wheels, a.wheels)
            lay(pairs, a.prefix)
        else:
            with tempfile.TemporaryDirectory(prefix="pydeps-") as d:
                lay(fetch(wheels, Path(d)), a.prefix)
    except Refused as e:
        print("PYDEPS REFUSED %s" % e)
        return 1
    except PermissionError as e:
        print("PYDEPS REFUSED no right to write %s (%s); run it as root: %s" % (a.prefix, e.filename, HOW))
        return 2
    return check(lock, lock_hash, a.prefix)


if __name__ == "__main__":
    sys.exit(main())
