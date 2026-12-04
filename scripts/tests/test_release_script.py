"""`scripts/release.py`: one command from the release gate to the website, with
one halt for the release request (wave release-tempo, RT4, GH #1387).

Every case builds a throw-away world in a temporary directory: a private repo
with a release cut on master, a bare `origin` that stands for the public repo,
a website repo with its own bare remote, and stub tools. The repo's own tools
(`strand.sh`, `pipeline.py`, `make_export.py`, `german_scan.py`,
`tag_release.sh`, `publish_docs.sh`) are committed into the throw-away repo as
stubs at their real paths, so the release worktree carries them as the real
one does; `gh`, `ssh`, `scp` and `curl` are stubs in front of `PATH`. Every
stub appends its argv to one log, which is how the order of the steps is read.
No network, no real GitHub, no real host.

Run: `scripts/strand.sh test --unittest scripts.tests.test_release_script`.
"""
import contextlib
import hashlib
import io
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from scripts.tests import fake_ssh, store_isolation

SCRIPTS = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(SCRIPTS))
import release  # noqa: E402

SCRIPT = SCRIPTS / "release.py"
VERSION = "0.0.2"
WAVE = "w"
WDIR = "w-2026-11-01"
STRAND = "relgate-002"

STUB = r'''#!/usr/bin/env python3
import json, os, subprocess, sys
name = os.path.basename(sys.argv[0])
args = sys.argv[1:]
with open(os.environ["RELEASE_STUB_LOG"], "a") as f:
    f.write(json.dumps([name] + args) + "\n")
fail = os.path.join(os.environ["RELEASE_STUB_FAIL"], name)
if os.path.exists(fail):
    os.remove(fail)
    print(name + ": stub red")
    sys.exit(1)
def git(*a):
    return subprocess.run(["git", *a], check=True, capture_output=True, text=True).stdout.strip()
def opt(flag):
    return args[args.index(flag) + 1]
root = os.environ["RELEASE_STUB_ROOT"]
if name == "strand.sh":
    wt, strand = opt("-C"), opt("--strand")
    rev = git("-C", wt, "rev-parse", "HEAD")
    base = os.path.join(root, "plans", os.environ["RELEASE_STUB_WDIR"], "receipts", strand)
    os.makedirs(os.path.join(base, "run1"), exist_ok=True)
    with open(os.path.join(base, "run1", "receipt.json"), "w") as f:
        # a case adds the run and its stations (D82 #1686: cached parts)
        extra = json.loads(os.environ.get("RELEASE_STUB_RECEIPT") or "{}")
        json.dump(dict({"mode": "release", "rev": rev, "verdict": "GREEN"}, **extra), f)
    if not os.path.lexists(os.path.join(base, "latest")):
        os.symlink("run1", os.path.join(base, "latest"))
    print("GATE-SUMMARY release %s 3/3 9s GREEN" % rev[:7])
elif name == "pipeline.py":
    with open(opt("--receipt")) as f:
        rec = json.load(f)
    if "--write" in args:
        with open(os.path.join(opt("--write"), "docs", "status.en.md"), "w") as f:
            f.write("0.0.2 release gate ran 42 tests.\n")
    print("release-count: 42 tests (release %s)" % rec["rev"][:12])
elif name == "make_export.py":
    tree = git("-C", root, "rev-parse", opt("--rev") + "^{tree}")
    commit = subprocess.run(["git", "-C", root, "commit-tree", tree, "-p", opt("--parent")],
                            input="export\n", capture_output=True, text=True, check=True).stdout.strip()
    print("RECEIPT GRUEN -- Export-Commit: " + commit)
elif name == "tag_release.sh":
    git("-C", args[1], "tag", "-a", "v" + args[2], "-m", "v" + args[2], args[3])
elif name == "gh" and args[:2] == ["release", "download"]:
    # the release workflow's binary asset: <name>.tar.gz with <name>/meclaw
    # inside, and its sibling <name>.tar.gz.sha256 (the release's own sum)
    import hashlib, io, tarfile
    folder, name = opt("-D"), opt("-p").rstrip("*")[:-len(".tar.gz")]
    data = os.environ["RELEASE_STUB_ASSET"].encode()
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tf:
        info = tarfile.TarInfo(name + "/meclaw")
        info.size, info.mode = len(data), 0o755
        tf.addfile(info, io.BytesIO(data))
    with open(os.path.join(folder, name + ".tar.gz"), "wb") as f:
        f.write(buf.getvalue())
    digest = hashlib.sha256(buf.getvalue()).hexdigest()
    if os.path.exists(os.path.join(os.environ["RELEASE_STUB_FAIL"], "gh-asset-badsum")):
        digest = "0" * 64
    with open(os.path.join(folder, name + ".tar.gz.sha256"), "w") as f:
        f.write(digest + "  " + name + ".tar.gz\n")
elif name == "gh":
    hang = os.path.join(os.environ["RELEASE_STUB_FAIL"], "gh-hang")
    if args[:2] == ["run", "watch"] and os.path.exists(hang):
        import signal
        signal.pause()  # a stalled watch: no output, no exit, until killed
    if args[:2] == ["run", "list"]:
        run_id = 8 if opt("--workflow") == "release" else 7
        print(json.dumps([{"databaseId": run_id, "headSha": opt("--commit")}]))
    elif args[:2] == ["run", "view"]:
        red = os.path.join(os.environ["RELEASE_STUB_FAIL"], "gh-run-red-" + args[2])
        print(json.dumps({"conclusion": "failure" if os.path.exists(red) else "success"}))
    elif args[:2] == ["api", "graphql"] and "createDiscussion" not in " ".join(args):
        # the look-up before the create: red, or a discussion already there
        red = os.path.join(os.environ["RELEASE_STUB_FAIL"], "gh-lookup-red")
        if os.path.exists(red):
            print("gh: lookup red", file=sys.stderr)
            sys.exit(1)
        there = os.path.join(os.environ["RELEASE_STUB_FAIL"], "gh-discussion-there")
        nodes = []
        if os.path.exists(there):
            with open(there) as f:
                nodes = [{"title": f.read().strip(), "url": "https://example.invalid/d/0"}]
        nodes.append({"title": "meclaw 0.0.1", "url": "https://example.invalid/d/old"})
        print(json.dumps({"data": {"node": {"discussions": {"nodes": nodes}}}}))
    elif args[:2] == ["api", "graphql"]:
        print(json.dumps({"data": {"createDiscussion": {"discussion": {"url": "https://example.invalid/d/1"}}}}))
elif name == "curl":
    path = args[-1].split("//", 1)[1].partition("/")[2]
    follows = "--location" in args or any(
        a.startswith("-") and not a.startswith("--") and "L" in a for a in args[:-1])
    redirect = os.path.join(os.environ["RELEASE_STUB_FAIL"], "curl-redirect")
    if os.path.exists(redirect) and path.endswith("/") and not follows:
        # nginx of the website (GH #1396, `curl -sI` on a directory page such as `/blog/`):
        # 301 to the form without the slash; without -L curl prints this body
        # and exits 0, a 3xx is no -f error
        print("<html><head><title>301 Moved Permanently</title></head></html>")
        sys.exit(0)
    stale = os.path.join(os.environ["RELEASE_STUB_FAIL"], "curl-stale")
    if os.path.exists(stale) and open(stale).read().strip() == path:
        print("<p>a page the deploy never reached</p>")
        sys.exit(0)
    if path == "" or path.endswith("/"):
        path += "index.html"
    with open(os.path.join(os.environ["RELEASE_STUB_SITE"], path)) as f:
        sys.stdout.write(f.read())
'''

# Stubs at the tools' paths inside the THROW-AWAY repo (never the real tools,
# so no path here is one the published tree has to carry).
REPO_TOOLS = ["/".join(p) for p in (
    ("scripts", "strand.sh"), ("scripts", "pipeline.py"), ("scripts", "tag_release.sh"),
    ("scripts", "publish_docs.sh"), ("plans/export-fixtures", "make_export.py"),
    ("plans/p5.5-fixtures", "german_scan.py"))]
# The fake `ssh` comes from its one maker (`fake_ssh.install_inert`, re-check
# M7e): it runs nothing of its arguments and appends `ssh <args>` as a text
# line to the same log, which `World.calls` reads beside the JSON lines.
PATH_TOOLS = ["gh", "scp", "curl"]

# the binary inside the stub's release asset
ASSET_BYTES = b"#!/bin/sh\necho meclaw 0.0.2\n"

PILL = ('<a class="pill" href="https://github.com/o/r/releases/tag/v{v}">v{v}</a>\n'
        '<a href="https://github.com/o/r/blob/v{v}/CHANGELOG.md">Changelog</a>\n')

SITE = {
    "index.html": '<script>{{"softwareVersion": "0.0.1"}}</script>\n' + PILL.format(v="0.0.1"),
    "404.html": PILL.format(v="0.0.1"),
    "blog/index.html": PILL.format(v="0.0.1"),
    "blog/post/index.html": PILL.format(v="0.0.1") + "<p>v0.0.1 means v0.0.1</p>\n",
    "llms.txt": ("## Releases\n\nCurrent version: 0.0.2. A new thing. The release gate passed 7 tests."
                 " Every release before it is in the history.\n\n"
                 "- [Changelog at v0.0.1](https://github.com/o/r/blob/v0.0.1/CHANGELOG.md): truth.\n"),
    "llms-full.txt": ("## Releases\n\nCurrent version: 0.0.2. A new thing. The release gate passed 7 tests.\n\n"
                      "Previous: 0.0.1. Old. The release gate passed 5 tests.\n\n"
                      "Previous: 0.0.0. Older. Changelog: https://github.com/o/r/blob/v0.0.0/CHANGELOG.md\n"),
    # the live sitemap's form: two alternate links between <loc> and <lastmod>
    "sitemap.xml": ('<?xml version="1.0" encoding="UTF-8"?>\n'
                    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"\n'
                    '        xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
                    "  <url>\n    <loc>https://site.invalid/</loc>\n"
                    '    <xhtml:link rel="alternate" hreflang="en" href="https://site.invalid/"/>\n'
                    '    <xhtml:link rel="alternate" hreflang="x-default" href="https://site.invalid/"/>\n'
                    "    <lastmod>2026-10-01</lastmod>\n    <changefreq>weekly</changefreq>\n"
                    "    <priority>1.0</priority>\n  </url>\n  <url>\n"
                    "    <loc>https://site.invalid/blog</loc>\n"
                    '    <xhtml:link rel="alternate" hreflang="en" href="https://site.invalid/blog"/>\n'
                    "    <lastmod>2026-09-01</lastmod>\n  </url>\n</urlset>\n"),
    "robots.txt": "User-agent: *\n",
}

CHANGELOG = ("# Changelog\n\n## [Unreleased]\n\n## [0.0.2] — 2026-11-01\n\n"
             "A new thing ships.\n\n### Fixed\n\n- a fix ([#1](https://example.invalid/1))\n\n"
             "## [0.0.1] — 2026-10-01\n\n- first\n")


# The helper's commits and tags carry their own identity: a runner without a git
# identity (the public CI's empty HOME) failed World's first commit (exit 128)
# in every class that does not patch one in (w1 asset fix 1).
GIT_IDENT = {"GIT_AUTHOR_NAME": "kit", "GIT_AUTHOR_EMAIL": "kit@example.invalid",
             "GIT_COMMITTER_NAME": "kit", "GIT_COMMITTER_EMAIL": "kit@example.invalid"}


def git(repo, *args, stdin=None):
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True,
                          check=True, input=stdin, env={**os.environ, **GIT_IDENT}).stdout.strip()


def write(base, files):
    for rel, text in files.items():
        path = base / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class World:
    """The throw-away repos, stubs, config and environment of one case."""

    def __init__(self, tmp, *, version=VERSION, discussion=True, watch_timeout_s=60, site_files=None,
                 site=None):
        self.tmp = tmp
        self.root = tmp / "meclaw-core"
        self.site = tmp / "site"
        self.log = tmp / "stub.log"
        self.fail = tmp / "fail"
        self.fail.mkdir()
        bindir = tmp / "bin"
        bindir.mkdir()
        for name in PATH_TOOLS:
            (bindir / name).write_text(STUB)
            (bindir / name).chmod(0o755)
        self.env = dict(os.environ)
        fake_ssh.install_inert(bindir, "release chain: the website backup is logged, nothing runs",
                               env=self.env, log=self.log, rc=0)
        self.env.update({
            "PATH": f"{bindir}:{self.env['PATH']}",
            "RELEASE_STUB_LOG": str(self.log), "RELEASE_STUB_FAIL": str(self.fail),
            "RELEASE_STUB_ROOT": str(self.root), "RELEASE_STUB_WDIR": WDIR,
            "RELEASE_STUB_SITE": str(self.site),
            "RELEASE_STUB_ASSET": ASSET_BYTES.decode(),
            "MECLAW_WORKTREE_ROOT": str(tmp / "wellen"),
            # no host file: without --host the gate goes as before, no lane is probed
            "MECLAW_LANES_FILE": str(tmp / "no-lanes"),
            "GIT_AUTHOR_NAME": "kit", "GIT_AUTHOR_EMAIL": "kit@example.invalid",
            "GIT_COMMITTER_NAME": "kit", "GIT_COMMITTER_EMAIL": "kit@example.invalid",
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
        })

        # the public repo and the private one; github-main = origin/main = the last export
        self.origin = tmp / "origin.git"
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(self.origin)], check=True)
        subprocess.run(["git", "init", "-q", "-b", "master", str(self.root)], check=True)
        write(self.root, {"README.md": "public\n"})
        git(self.root, "add", "-A")
        git(self.root, "commit", "-q", "-m", "first export")
        git(self.root, "remote", "add", "origin", str(self.origin))
        git(self.root, "push", "-q", "origin", "master:main")
        git(self.root, "branch", "github-main", "master")
        files = {
            "Cargo.toml": f'[workspace]\n\n[workspace.package]\nversion = "{version}"\n',
            "CHANGELOG.md": CHANGELOG,
            "docs/status.en.md": "0.0.2 integration pass ran 40 tests.\n",
            f"plans/{WDIR}/README.md": "wave\n",
        }
        files.update({rel: STUB for rel in REPO_TOOLS})
        write(self.root, files)
        for rel in REPO_TOOLS:
            (self.root / rel).chmod(0o755)
        git(self.root, "add", "-A")
        git(self.root, "commit", "-q", "-m", "Release 0.0.2")

        self.site_origin = tmp / "site.git"
        subprocess.run(["git", "init", "-q", "--bare", "-b", "master", str(self.site_origin)], check=True)
        subprocess.run(["git", "init", "-q", "-b", "master", str(self.site)], check=True)
        write(self.site, site or SITE)
        git(self.site, "add", "-A")
        git(self.site, "commit", "-q", "-m", "site")
        git(self.site, "remote", "add", "origin", str(self.site_origin))
        git(self.site, "push", "-q", "origin", "master")

        self.config = tmp / "release.toml"
        self.asset_dir = tmp / "kb-bin"
        text = (f'gh_repo = "o/r"\n\n[ci]\nwatch_timeout_s = {watch_timeout_s}\nfind_tries = 1\n'
                'find_interval_s = 0\n\n'
                f'[website]\nrepo = "{self.site}"\nbranch = "master"\nurl = "https://site.invalid"\n'
                'ssh = "web@203.0.113.1"\nroot = "/srv/site"\nbackup_dir = "/srv/backup"\n')
        if site_files is not None:
            text += "files = " + json.dumps(site_files) + "\n"
        if discussion:
            text += '\n[discussion]\nrepository_id = "R_x"\ncategory_id = "DIC_y"\n'
        text += f'\n[asset]\ndir = "{self.asset_dir}"\n'
        self.config.write_text(text)

    def run(self, phase, *extra):
        args = [sys.executable, "-I", str(SCRIPT), phase, VERSION, "--wave", WAVE,
                "--repo", str(self.root), "--config", str(self.config)]
        if phase == "prepare":
            args += ["--strand", STRAND]
        proc = subprocess.run(args + list(extra), capture_output=True, text=True, env=self.env)
        return proc.returncode, proc.stdout + proc.stderr

    def calls(self):
        if not self.log.exists():
            return []
        return [json.loads(line) if line.startswith("[") else line.split(" ", 1)
                for line in self.log.read_text().splitlines()]

    def names(self):
        return [c[0] if c[0] != "gh" else "gh " + " ".join(c[1:3]) for c in self.calls()]

    def creates(self):
        return [c for c in self.calls() if c[0] == "gh" and "createDiscussion" in " ".join(c)]

    def lookups(self):
        return [c for c in self.calls() if c[0] == "gh" and c[1:3] == ["api", "graphql"]
                and "createDiscussion" not in " ".join(c)]

    def state(self):
        path = self.root / "plans" / WDIR / f"release-{VERSION}.state"
        return [json.loads(line) for line in path.read_text().splitlines()]


class ReleaseScript(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        # the test's own git calls commit too; patched for the case only, the
        # gate-selftest process is shared (review M5)
        ident = mock.patch.dict(os.environ, {
            "GIT_AUTHOR_NAME": "kit", "GIT_AUTHOR_EMAIL": "kit@example.invalid",
            "GIT_COMMITTER_NAME": "kit", "GIT_COMMITTER_EMAIL": "kit@example.invalid"})
        ident.start()
        self.addCleanup(ident.stop)

    def tearDown(self):
        self._tmp.cleanup()

    def test_prepare_runs_in_order_and_halts_with_the_request(self):
        w = World(self.tmp)
        rc, out = w.run("prepare")
        self.assertEqual(rc, 0, out)
        self.assertEqual(w.names(), ["german_scan.py", "german_scan.py", "strand.sh",
                                     "pipeline.py", "make_export.py"])
        request = [line for line in out.splitlines() if line.startswith("RELEASE-REQUEST")]
        self.assertEqual(len(request), 1, out)
        tail = out[out.index("RELEASE-REQUEST"):].strip().splitlines()
        self.assertEqual(len(tail), 4, out)
        self.assertIn("publish 0.0.2 --wave w", tail[3])
        # the halt: nothing public happened
        self.assertEqual(git(w.origin, "rev-parse", "main"), git(w.root, "rev-parse", "github-main"))
        ends = [e["step"] for e in w.state() if e["event"] == "end" and e["verdict"] == "GREEN"]
        self.assertEqual(ends, list(release.PREPARE))
        # the test count landed as a commit on top of the cut, master untouched
        data = release.State(w.root / "plans" / WDIR / f"release-{VERSION}.state").data()
        wt = pathlib.Path(data["worktree"])
        self.assertEqual(git(wt, "rev-parse", "HEAD~1"), git(w.root, "rev-parse", "master"))
        self.assertIn("42 tests", (wt / "docs/status.en.md").read_text())
        notes = pathlib.Path(data["notes"]).read_text()
        self.assertTrue(notes.startswith("A new thing ships."), notes)
        self.assertNotIn("0.0.1", notes)

    def gate_argv(self, w):
        gates = [c for c in w.calls() if c[0] == "strand.sh"]
        self.assertEqual(len(gates), 1, w.calls())
        return gates[0]

    def test_prepare_passes_the_host_to_the_release_gate(self):
        # GH #1392: the release gate is bound by capacity (d43: 39.7-41.7 min on
        # 24 vCPU, about 51 on 12); `--host` names the lane, the admission keeps it
        w = World(self.tmp)
        rc, out = w.run("prepare", "--host", "build04")
        self.assertEqual(rc, 0, out)
        argv = self.gate_argv(w)
        self.assertEqual(argv[argv.index("--host") + 1], "build04", argv)
        data = release.State(w.root / "plans" / WDIR / f"release-{VERSION}.state").data()
        self.assertEqual(data["lane"], "build04")
        tail = out[out.index("RELEASE-REQUEST"):].strip().splitlines()
        self.assertEqual(len(tail), 4, out)
        self.assertIn("lane=build04", tail[2])

    def test_without_a_host_the_widest_reachable_lane_is_chosen(self):
        from pipeline import lane as lane_mod
        lanes = [lane_mod.Lane(name=n, ssh="u@%s.invalid" % n, cls=c) for n, c in
                 (("build02", "lane"), ("build09", "lane"), ("build01", "lane"),
                  ("build05", "lane"), ("mm-os01", "egon"))]
        fake = mock.Mock()
        fake.load_lanes.return_value = lanes
        # build09 is the widest but does not answer; build01/build05 tie at 24
        # (the name decides); the owner's machine is never a release lane
        fake.status.side_effect = lambda ln: ("unreachable  state off" if ln.name == "build09"
                                              else "reachable  fs ext4 free 200G state idle")
        width = {"build02": 12, "build09": 48, "build01": 24, "build05": 24, "mm-os01": 64}
        fake.fingerprint.side_effect = lambda ln: {"vcpu": width[ln.name]}
        w = World(self.tmp)
        args = ["prepare", VERSION, "--wave", WAVE, "--repo", str(w.root), "--config",
                str(w.config), "--strand", STRAND]
        out = io.StringIO()
        with mock.patch.dict(os.environ, w.env, clear=True), \
                mock.patch.object(release, "lane_module", return_value=fake), \
                contextlib.redirect_stdout(out):
            rc = release.main(args)
        out = out.getvalue()
        self.assertEqual(rc, 0, out)
        argv = self.gate_argv(w)
        self.assertEqual(argv[argv.index("--host") + 1], "build01", argv)
        self.assertNotIn("build09", [c.args[0].name for c in fake.fingerprint.call_args_list])
        data = release.State(w.root / "plans" / WDIR / f"release-{VERSION}.state").data()
        self.assertEqual(data["lane"], "build01")
        self.assertIn("lane=build01", out[out.index("RELEASE-REQUEST"):])

    def last_train(self, w, lane="build02"):
        """A private store under the world: the last train's merge gate on a commit
        master carries ran on `lane`; newer passes that are no train beside it --
        a strand gate on a branch commit (build05) and a release gate (build09)."""
        from pipeline import store
        db_path = self.tmp / "store" / "pipeline.db"
        db_path.parent.mkdir(exist_ok=True)
        w.env["MECLAW_PIPELINE_DB"] = str(db_path)
        db = store.open(db_path)
        self.addCleanup(store.close, db)
        on_master = git(w.root, "rev-parse", "master~1")
        side = git(w.root, "commit-tree", "-p", on_master, "-m", "side",
                   git(w.root, "rev-parse", "master~1^{tree}"))
        cut = git(w.root, "rev-parse", "master")
        for n, (mode, rev, runner) in enumerate((("strand", on_master, lane),
                                                  ("strand", side, "build05"),
                                                  ("release", cut, "build09"))):
            run = "run-%d" % n
            at = "2026-11-27T0%d:00:00Z" % n
            store.journal_add(db, at, None, run, "status", "pass_planned", None,
                              {"run": run, "mode": mode, "repo": "meclaw", "rev": rev,
                               "base": on_master, "stations": [], "reason": "t",
                               "cache_known": 0, "dirty": False})
            store.journal_add(db, at, None, run, "note", "run_dispatched", None,
                              {"run": run, "runner": runner, "tree": "tree", "attempt": 1,
                               "round": 1, "deadline_at": None, "ws": None})

    def prepare_with_lanes(self, w, busy=()):
        from pipeline import lane as lane_mod
        lanes = [lane_mod.Lane(name=n, ssh="u@%s.invalid" % n, cls=c) for n, c in
                 (("build02", "lane"), ("build01", "lane"), ("build05", "lane"),
                  ("build09", "lane"), ("mm-os01", "egon"))]
        fake = mock.Mock()
        fake.load_lanes.return_value = lanes
        fake.status.side_effect = lambda ln: (
            "reachable  fs ext4 free 200G state %s" % ("busy" if ln.name in busy else "idle"))
        width = {"build02": 12, "build01": 24, "build05": 16, "build09": 8, "mm-os01": 64}
        fake.fingerprint.side_effect = lambda ln: {"vcpu": width[ln.name]}
        args = ["prepare", VERSION, "--wave", WAVE, "--repo", str(w.root), "--config",
                str(w.config), "--strand", STRAND]
        out = io.StringIO()
        with mock.patch.dict(os.environ, w.env, clear=True), \
                mock.patch.object(release, "lane_module", return_value=fake), \
                contextlib.redirect_stdout(out):
            rc = release.main(args)
        return rc, out.getvalue()

    def test_the_release_gate_prefers_the_lane_of_the_last_train(self):
        # D82 release (#1686): the release gate goes where the last train gated
        # (its cache hits lie there) while that lane is free; a strand gate on
        # a branch commit and an older release gate are no train
        w = World(self.tmp)
        self.last_train(w)
        rc, out = self.prepare_with_lanes(w)
        self.assertEqual(rc, 0, out)
        argv = self.gate_argv(w)
        self.assertEqual(argv[argv.index("--host") + 1], "build02", argv)
        self.assertIn("the lane of the last train", out)
        data = release.State(w.root / "plans" / WDIR / f"release-{VERSION}.state").data()
        self.assertEqual(data["lane"], "build02")

    def test_a_busy_lane_of_the_last_train_gives_way_to_the_widest(self):
        w = World(self.tmp)
        self.last_train(w)
        rc, out = self.prepare_with_lanes(w, busy=("build02",))
        self.assertEqual(rc, 0, out)
        argv = self.gate_argv(w)
        self.assertEqual(argv[argv.index("--host") + 1], "build01", argv)
        self.assertIn("build02", out)
        self.assertIn("busy", out)

    def test_the_lock_of_master_is_named_with_begin_and_end(self):
        # D82 release (#1686): prepare and publish name the lock of master --
        # the same state the train waits on (master's version has its released
        # section, no tag yet): begin at the cut, end at publish's tag
        w = World(self.tmp)
        cut = git(w.root, "rev-parse", "master")
        begin = git(w.root, "show", "-s", "--format=%cI", cut)
        lock = release.master_lock(w.root)
        self.assertEqual((lock["version"], lock["cut"], lock["begin"], lock["end"]),
                         (VERSION, cut, begin, None))
        rc, out = w.run("prepare")
        self.assertEqual(rc, 0, out)
        lines = [line for line in out.splitlines() if line.startswith("MASTER-LOCK ")]
        self.assertEqual(lines, [f"MASTER-LOCK {VERSION} begin {begin} cut={cut[:12]} "
                                 f"end open until publish tags v{VERSION}"], out)
        self.assertLess(out.index("MASTER-LOCK "), out.index("RELEASE-REQUEST"))
        rc, out = w.run("publish")
        self.assertEqual(rc, 0, out)
        lock = release.master_lock(w.root)
        end = git(w.root, "for-each-ref", "--format=%(creatordate:iso-strict)",
                  f"refs/tags/v{VERSION}")
        self.assertEqual((lock["cut"], lock["begin"], lock["end"], lock["tag"]),
                         (cut, begin, end, f"v{VERSION}"))
        lines = [line for line in out.splitlines() if line.startswith("MASTER-LOCK ")]
        self.assertEqual(lines, [f"MASTER-LOCK {VERSION} begin {begin} cut={cut[:12]} "
                                 f"end {end} tag=v{VERSION}"], out)
        self.assertTrue(out.strip().splitlines()[-1].startswith("RELEASE "), out)

    def test_the_release_state_counts_cached_seconds(self):
        # D82 release (#1686): the state is the stop watch -- every step's end
        # line carries its seconds, and the gate's also its parts: those it ran
        # and those the cache served, with the test seconds the cache saved
        # (the source run's own test results, a cached source followed)
        from pipeline import store
        w = World(self.tmp)
        db_path = self.tmp / "store" / "pipeline.db"
        db_path.parent.mkdir()
        w.env["MECLAW_PIPELINE_DB"] = str(db_path)
        db = store.open(db_path)
        self.addCleanup(store.close, db)
        rows = [("run-old", "station_started", {"station": "tests"}),
                ("run-old", "test_result", {"station": "tests", "part": "c::a", "verdict": "GREEN",
                                            "secs": 20.0, "tests": {"total": 5}}),
                ("run-src", "station_started", {"station": "tests"}),
                ("run-src", "cache_hit", {"station": "tests", "part": "c::a", "key": "k0",
                                          "from_run": "run-old"}),
                ("run-src", "test_result", {"station": "tests", "part": "c::b", "verdict": "GREEN",
                                            "secs": 12.5, "tests": {"total": 3}}),
                ("run-src", "station_started", {"station": "doctests"}),
                ("run-src", "test_result", {"station": "doctests", "part": "d1", "verdict": "GREEN",
                                            "secs": 3.0, "tests": {"total": 1}}),
                ("run-src", "test_result", {"station": "doctests", "part": "d2", "verdict": "GREEN",
                                            "secs": 2.0, "tests": {"total": 1}}),
                ("run-rel", "station_started", {"station": "tests"}),
                ("run-rel", "cache_hit", {"station": "tests", "part": "c::a", "key": "k1",
                                          "from_run": "run-src"}),
                ("run-rel", "cache_hit", {"station": "tests", "part": "c::b", "key": "k2",
                                          "from_run": "run-src"}),
                ("run-rel", "test_result", {"station": "tests", "part": "c::c", "verdict": "GREEN",
                                            "secs": 4.0, "tests": {"total": 2}}),
                ("run-rel", "cache_hit", {"station": "doctests", "part": "", "key": "k3",
                                          "from_run": "run-src"})]
        for i, (run, event, data) in enumerate(rows):
            store.journal_add(db, "2026-11-27T00:00:%02dZ" % i, None, run, "note", event, None,
                              dict(data, run=run))
        w.env["RELEASE_STUB_RECEIPT"] = json.dumps({"run": "run-rel", "stations": [
            {"name": "clippy", "verdict": "GREEN", "parts": 0, "cache_from": None},
            {"name": "tests", "verdict": "GREEN", "parts": 1, "cache_from": "run-src"},
            {"name": "doctests", "verdict": "CACHED", "parts": 0, "cache_from": "run-src"}]})
        rc, out = w.run("prepare")
        self.assertEqual(rc, 0, out)
        ends = [e for e in w.state() if e["event"] == "end"]
        self.assertEqual([e["step"] for e in ends], list(release.PREPARE))
        for e in ends:
            self.assertIsInstance(e.get("secs"), (int, float), e)
        gate = next(e for e in ends if e["step"] == "gate")["data"]
        # ran: c::c; cached: c::a (through run-src to run-old, 20 s), c::b (12.5 s),
        # the whole doctests station (d1 + d2, 5 s)
        self.assertEqual((gate["parts"], gate["parts_cached"], gate["cached_secs"]),
                         (1, 4, 37.5), gate)

    def test_master_without_a_released_section_is_not_locked(self):
        # 0.0.3 has no `## [0.0.3]` in CHANGELOG: the pin first took 0.0.1, whose
        # old section the fixture's CHANGELOG carries -- a lock by the contract
        w = World(self.tmp, version="0.0.3")
        self.assertIsNone(release.master_lock(w.root))

    def test_prepare_refuses_a_master_without_the_cut(self):
        w = World(self.tmp, version="0.0.1")
        rc, out = w.run("prepare")
        self.assertEqual(rc, 2, out)
        self.assertIn("0.0.1", out)
        self.assertEqual(w.calls(), [])

    def test_a_red_step_stops_and_resumes_there_with_a_reason(self):
        w = World(self.tmp)
        (w.fail / "make_export.py").write_text("")
        rc, out = w.run("prepare")
        self.assertEqual(rc, 1, out)
        self.assertIn("export", out)
        rc, out = w.run("prepare")
        self.assertEqual(rc, 2, out)
        self.assertIn("--reason", out)
        rc, out = w.run("prepare", "--reason", "stub fixed")
        self.assertEqual(rc, 0, out)
        names = w.names()
        self.assertEqual(names.count("strand.sh"), 1, names)
        self.assertEqual(names.count("pipeline.py"), 1, names)
        self.assertEqual(names.count("make_export.py"), 2, names)
        self.assertIn({"step": "export", "event": "retry", "reason": "stub fixed"},
                      [{k: e[k] for k in ("step", "event", "reason")} for e in w.state()
                       if e["event"] == "retry"])

    def test_publish_runs_the_chain_and_rewrites_every_pill(self):
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        before = len(w.calls())
        rc, out = w.run("publish")
        self.assertEqual(rc, 0, out)
        names = w.names()[before:]
        self.assertEqual(names[:9], ["tag_release.sh", "gh run list", "gh run watch", "gh run view",
                                     "gh run list", "gh run watch", "gh run view",
                                     "gh release edit", "gh api graphql"], names)
        self.assertEqual(names[9], "gh api graphql", names)  # look-up, then the one create
        self.assertEqual(len(w.creates()), 1, names)
        self.assertEqual(names[10], "ssh", names)
        self.assertIn("publish_docs.sh", names)
        self.assertEqual(names[-2:], ["curl", "gh release download"], names)
        self.assertEqual((w.asset_dir / f"meclaw-{VERSION}-asset").read_bytes(), ASSET_BYTES)
        data = release.State(w.root / "plans" / WDIR / f"release-{VERSION}.state").data()
        export = data["export"]
        self.assertEqual(git(w.origin, "rev-parse", "main"), export)
        self.assertEqual(git(w.root, "rev-parse", "github-main"), export)
        self.assertEqual(git(w.root, "rev-parse", "master"), data["release_head"])
        self.assertRegex(out.strip().splitlines()[-1],
                         r"^RELEASE 0\.0\.2 tag=[0-9a-f]{12} ci=success release=success website=ok$")
        # every pill, release link and changelog link on the new version
        for rel in ("index.html", "404.html", "blog/index.html", "blog/post/index.html"):
            text = (w.site / rel).read_text()
            self.assertEqual(text.count("v0.0.2"), 3, rel)
            self.assertNotIn("releases/tag/v0.0.1", text, rel)
        self.assertIn("v0.0.1 means v0.0.1", (w.site / "blog/post/index.html").read_text())
        self.assertIn('"softwareVersion": "0.0.2"', (w.site / "index.html").read_text())
        llms = (w.site / "llms.txt").read_text()
        self.assertIn("The release gate passed 42 tests.", llms)
        self.assertIn("Changelog at v0.0.2](https://github.com/o/r/blob/v0.0.2/CHANGELOG.md)", llms)
        full = (w.site / "llms-full.txt").read_text()
        self.assertIn("The release gate passed 42 tests.", full)
        self.assertIn("Previous: 0.0.1. Old. The release gate passed 5 tests.", full)
        self.assertIn("Previous: 0.0.0. Older. Changelog: https://github.com/o/r/blob/v0.0.0/CHANGELOG.md",
                      full)
        sitemap = (w.site / "sitemap.xml").read_text()
        self.assertEqual(release.sitemap_lastmod(sitemap, "https://site.invalid/"), "2026-11-01", sitemap)
        self.assertIn("<lastmod>2026-09-01</lastmod>", sitemap)
        self.assertNotIn("2026-10-01", sitemap)
        self.assertEqual(git(w.site_origin, "rev-parse", "master"), git(w.site, "rev-parse", "HEAD"))
        scp = [c for c in w.calls() if c[0] == "scp"]
        shipped = {c[-1].split(":", 1)[1] for c in scp}
        self.assertEqual(shipped, {"/srv/site/" + r for r in (
            "index.html", "404.html", "blog/index.html", "blog/post/index.html",
            "llms.txt", "llms-full.txt", "sitemap.xml")})
        # a second publish repeats nothing
        again = len(w.calls())
        rc, out = w.run("publish")
        self.assertEqual(rc, 0, out)
        self.assertEqual(len(w.calls()), again)

    def test_publish_refuses_a_moved_master(self):
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        public = git(w.origin, "rev-parse", "main")
        write(w.root, {"x.txt": "late\n"})
        git(w.root, "add", "x.txt")
        git(w.root, "commit", "-q", "-m", "late merge")
        before = len(w.calls())
        rc, out = w.run("publish")
        self.assertEqual(rc, 2, out)
        self.assertIn("master", out)
        self.assertEqual(git(w.origin, "rev-parse", "main"), public)
        self.assertEqual(len(w.calls()), before)

    def test_publish_dry_run_touches_nothing(self):
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        public = git(w.origin, "rev-parse", "main")
        before = len(w.calls())
        state_before = len(w.state())
        rc, out = w.run("publish", "--dry-run")
        self.assertEqual(rc, 0, out)
        self.assertEqual(len(w.calls()), before)
        self.assertEqual(len(w.state()), state_before)
        self.assertEqual(git(w.origin, "rev-parse", "main"), public)
        steps = [line.split()[1] for line in out.splitlines() if line.startswith("DRY ")]
        self.assertEqual(steps, list(release.PUBLISH))
        self.assertEqual(git(w.site, "status", "--porcelain"), "")

    def test_discussion_without_config_is_red_and_writes_nothing(self):
        w = World(self.tmp, discussion=False)
        self.assertEqual(w.run("prepare")[0], 0)
        rc, out = w.run("publish")
        self.assertEqual(rc, 1, out)
        self.assertIn("discussion", out)
        self.assertNotIn("gh api graphql", w.names())
        self.assertNotIn("ssh", w.names())

    def test_a_discussion_already_there_is_reported_not_created_again(self):
        # Ctrl-C mid-step left `start` without `end`; the rerun must not post twice
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        (w.fail / "gh-discussion-there").write_text("meclaw 0.0.2")
        rc, out = w.run("publish")
        self.assertEqual(rc, 0, out)
        self.assertEqual(len(w.lookups()), 1, w.names())
        self.assertEqual(w.creates(), [], w.names())
        self.assertIn("https://example.invalid/d/0", out)
        end = [e for e in w.state() if e["step"] == "discussion" and e["event"] == "end"]
        self.assertEqual([e["verdict"] for e in end], ["GREEN"], out)
        self.assertEqual(end[0]["data"]["discussion"], "https://example.invalid/d/0")

    def test_a_failed_lookup_is_red_and_creates_nothing(self):
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        (w.fail / "gh-lookup-red").write_text("")
        rc, out = w.run("publish")
        self.assertEqual(rc, 1, out)
        self.assertEqual(len(w.lookups()), 1, w.names())
        self.assertEqual(w.creates(), [], w.names())
        end = [e for e in w.state() if e["step"] == "discussion" and e["event"] == "end"]
        self.assertEqual([e["verdict"] for e in end], ["RED"], out)
        self.assertNotIn("ssh", w.names())

    def test_a_silent_watch_meets_the_hang_mark(self):
        # a stalled `gh run watch` prints nothing; the mark must still end it
        w = World(self.tmp, watch_timeout_s=1)
        self.assertEqual(w.run("prepare")[0], 0)
        (w.fail / "gh-hang").write_text("")
        rc, out = w.run("publish")
        self.assertEqual(rc, 1, out)
        end = [e for e in w.state() if e["step"] == "ci" and e["event"] == "end"]
        self.assertEqual([e["verdict"] for e in end], ["RED"], out)
        self.assertIn("HANG", end[0]["reason"])
        self.assertNotIn("gh run view", w.names())

    def test_a_redirect_on_the_way_is_followed(self):
        # GH #1396: at 0.78.1 nginx answered `blog/` with 301 to `blog`; curl
        # without -L read the redirect body and the live check went red on
        # four pages, website-push never ran
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        (w.fail / "curl-redirect").write_text("")
        rc, out = w.run("publish")
        self.assertEqual(rc, 0, out)
        end = [e for e in w.state() if e["step"] == "live-check" and e["event"] == "end"]
        self.assertEqual([e["verdict"] for e in end], ["GREEN"], out)
        self.assertEqual(git(w.site_origin, "rev-parse", "master"), git(w.site, "rev-parse", "HEAD"))

    def test_a_missing_version_still_names_page_and_version(self):
        w = World(self.tmp)
        self.assertEqual(w.run("prepare")[0], 0)
        (w.fail / "curl-redirect").write_text("")
        (w.fail / "curl-stale").write_text("blog/")
        rc, out = w.run("publish")
        self.assertEqual(rc, 1, out)
        last = w.state()[-1]
        self.assertEqual((last["step"], last["event"], last["verdict"]), ("live-check", "end", "RED"), out)
        self.assertEqual(last["reason"], f"live check: blog/index.html: no v{VERSION}", out)
        self.assertNotIn("website-push", [e["step"] for e in w.state()])

    def test_an_unexpected_error_ends_the_step_red(self):
        w = World(self.tmp, site_files=["llms.txt", "gone.txt"])
        rc, out = w.run("prepare")
        self.assertEqual(rc, 1, out)
        last = w.state()[-1]
        self.assertEqual((last["step"], last["event"], last["verdict"]), ("website-check", "end", "RED"), out)
        self.assertIn("gone.txt", last["reason"])
        self.assertNotIn("Traceback", out)


class ReleaseAudit(unittest.TestCase):
    def test_the_release_audit_exports_the_gated_commit(self):
        # D82 release (#1686): the release gate's export audit names the commit
        # of the release tree (HEAD of the gated worktree), never make_export's
        # default `master`: a master moved during the gate exported another tree
        import gate_plan as gp
        for mode, dry in (("release", False), ("integration", True)):
            audit = [s for s in gp.plan(["docs/x.md"], mode, repo=None) if s.name == "export-audit"]
            self.assertEqual(len(audit), 1, mode)
            argv = audit[0].cmds[0]
            self.assertIn("--rev", argv, mode)
            self.assertEqual(argv[argv.index("--rev") + 1], "HEAD", mode)
            self.assertNotIn("master", argv, mode)
            self.assertEqual("--skip-cargo" in argv, dry, mode)
            self.assertIn("{receipt}", argv, mode)


# The website before the hand step of every release up to 0.89.6 (GH #1592,
# nr. 44): its `Current version:` paragraph still names the last release.
OLD_SITE = dict(SITE, **{
    "llms.txt": ("## Releases\n\nCurrent version: 0.0.1. Old. The release gate passed 5 tests.\n\n"
                 "- [Changelog at v0.0.1](https://github.com/o/r/blob/v0.0.1/CHANGELOG.md): truth.\n"),
    "llms-full.txt": ("## Releases\n\nCurrent version: 0.0.1. Old. The release gate passed 5 tests.\n\n"
                      "Previous: 0.0.0. Older. Changelog: https://github.com/o/r/blob/v0.0.0/CHANGELOG.md\n"),
})


class WebsiteParagraph(unittest.TestCase):
    """GH #1592 (nr. 44): prepare writes the `Current version:` paragraph out of
    the CHANGELOG intro and moves the one before into the history; up to 0.89.6
    website-check went red on seven releases until an agent wrote it by hand."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)

    def test_prepare_writes_the_paragraph_and_moves_the_old_one_into_the_history(self):
        w = World(self.tmp, site=OLD_SITE)
        before = git(w.site, "rev-parse", "HEAD")
        rc, out = w.run("prepare")
        self.assertEqual(rc, 0, out)
        new = "Current version: 0.0.2. A new thing ships. The release gate passed 42 tests."
        llms = (w.site / "llms.txt").read_text()
        self.assertIn("## Releases\n\n" + new + "\n\n- [Changelog", llms)
        self.assertNotIn("0.0.1. Old.", llms)
        full = (w.site / "llms-full.txt").read_text()
        self.assertIn("## Releases\n\n" + new + "\n\nPrevious: 0.0.1. Old. The release gate passed 5 tests."
                      "\n\nPrevious: 0.0.0. Older.", full)
        # one website commit, nothing left dirty, nothing pushed
        self.assertNotEqual(git(w.site, "rev-parse", "HEAD"), before)
        self.assertEqual(git(w.site, "status", "--porcelain"), "")
        self.assertEqual(git(w.site_origin, "rev-parse", "master"), before)
        rc, out = w.run("publish")
        self.assertEqual(rc, 0, out)
        self.assertIn("passed 42 tests", (w.site / "llms.txt").read_text())

    def test_the_paragraph_drops_code_marks_and_issue_links(self):
        intro = ("This keeps `role: system` out ([#1579](https://x.invalid/1579)). "
                 "See [the docs](https://x.invalid/d) and [#7](https://x.invalid/7)")
        self.assertEqual(release.site_paragraph("0.3.0", intro, 9),
                         "Current version: 0.3.0. This keeps role: system out. See the docs and #7. "
                         "The release gate passed 9 tests.")

    def test_a_paragraph_already_there_stays_byte_equal(self):
        text = SITE["llms-full.txt"]
        para = release.site_paragraph("0.0.2", "Other words.", 42)
        self.assertEqual(release.write_current_paragraph(text, "0.0.2", para), text)


class Asset(unittest.TestCase):
    """Step 5 of the release chain (leser-schnitt-kette (1) nr. 5): the asset
    landed in ~/kb/bin by a hand command, `gh release download` plus sha256."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)
        self.w = World(self.tmp)
        git(self.w.root, "tag", "-a", f"v{VERSION}", "-m", f"v{VERSION}")
        self.commit = git(self.w.root, "rev-parse", f"v{VERSION}^{{commit}}")

    def test_the_right_sum_lands_the_binary_with_its_origin(self):
        w = self.w
        rc, out = w.run("asset")
        self.assertEqual(rc, 0, out)
        binary = w.asset_dir / f"meclaw-{VERSION}-asset"
        self.assertEqual(binary.read_bytes(), ASSET_BYTES)
        self.assertTrue(os.access(binary, os.X_OK))
        sha = hashlib.sha256(ASSET_BYTES).hexdigest()
        origin = json.loads((w.asset_dir / f"meclaw-{VERSION}-asset.origin.json").read_text())
        self.assertEqual({k: origin[k] for k in ("version", "commit", "sha256")},
                         {"version": VERSION, "commit": self.commit, "sha256": sha})
        self.assertIn("meclaw-0.0.2-x86_64-unknown-linux-musl.tar.gz", origin["source"])
        self.assertEqual(json.loads(out.strip().splitlines()[-1]),
                         {"version": VERSION, "commit": self.commit, "sha256": sha})
        self.assertEqual(sorted(p.name for p in w.asset_dir.iterdir()),
                         [f"meclaw-{VERSION}-asset", f"meclaw-{VERSION}-asset.origin.json"])

    def test_a_wrong_sum_is_red_and_lands_nothing(self):
        w = self.w
        (w.fail / "gh-asset-badsum").write_text("")
        rc, out = w.run("asset")
        self.assertEqual(rc, 1, out)
        self.assertIn("sha256", out)
        self.assertEqual(list(w.asset_dir.iterdir()) if w.asset_dir.exists() else [], [])


class AcceptRed(unittest.TestCase):
    """GH #1592 (nr. 46): a red public CI could not be accepted; 0.89.2 wrote its
    GREEN line `ci: failure-accepted-OR-54g-300` into the state by hand."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)
        self.w = World(self.tmp)
        self.assertEqual(self.w.run("prepare")[0], 0)

    def test_a_red_ci_is_accepted_only_with_a_ruling(self):
        w = self.w
        (w.fail / "gh-run-red-7").write_text("")
        rc, out = w.run("publish")
        self.assertEqual(rc, 1, out)
        self.assertEqual([e["verdict"] for e in w.state() if e["step"] == "ci" and e["event"] == "end"],
                         ["RED"], out)
        rc, out = w.run("publish", "--accept-red", "ci:a flake, no ruling")
        self.assertEqual(rc, 2, out)
        self.assertIn("OR-", out)
        rc, out = w.run("publish", "--accept-red", "ci:OR-54s-1: the known flake of the public CI")
        self.assertEqual(rc, 0, out)
        ends = [e for e in w.state() if e["step"] == "ci" and e["event"] == "end"]
        self.assertEqual([e["verdict"] for e in ends], ["RED", "GREEN"], out)
        self.assertEqual(ends[-1]["data"], {"ci": "failure-accepted-OR-54s-1", "ci_run": "7"})
        accepted = [e for e in w.state() if e["step"] == "ci" and e["event"] == "accepted"]
        self.assertEqual([e["reason"] for e in accepted], ["OR-54s-1: the known flake of the public CI"])
        self.assertIn("ci=failure-accepted-OR-54s-1 release=success", out.strip().splitlines()[-1])

    def test_prepare_takes_no_decide(self):
        # d54s kit F1 (R-54-8): no gate station asks, so prepare has no answer
        # to pass on -- `--decide` is an unknown argument.
        rc, out = self.w.run("prepare", "--decide", "x=without:OR-54s-1: y")
        self.assertEqual(rc, 2, out)
        self.assertIn("--decide", out)

    def test_the_release_run_takes_no_acceptance(self):
        w = self.w
        rc, out = w.run("publish", "--accept-red", "release-run:OR-54s-2: assets")
        self.assertEqual(rc, 2, out)
        (w.fail / "gh-run-red-8").write_text("")
        rc, out = w.run("publish", "--accept-red", "ci:OR-54s-1: the known flake")
        self.assertEqual(rc, 1, out)
        last = w.state()[-1]
        self.assertEqual((last["step"], last["verdict"]), ("release-run", "RED"), out)


class Rewrite(unittest.TestCase):
    def test_every_pill_place_takes_the_new_version(self):
        text = SITE["index.html"] + SITE["blog/post/index.html"]
        out = release.rewrite_site_text("index.html", text, "0.3.0", 9, "2026-11-02", "https://s")
        self.assertNotIn("0.0.1/", out)
        self.assertNotIn(">v0.0.1<", out)
        self.assertEqual(out.count("releases/tag/v0.3.0"), 2)
        self.assertEqual(out.count("blob/v0.3.0/CHANGELOG.md"), 2)
        self.assertIn("v0.0.1 means v0.0.1", out)

    def test_historic_release_links_stay_byte_equal(self):
        text = ("Current version: 0.0.2. New.\n\n"
                "Previous: 0.0.1. Old: https://github.com/o/r/blob/v0.0.1/CHANGELOG.md and "
                "https://github.com/o/r/releases/tag/v0.0.1 and "
                "https://github.com/o/r/releases/download/v0.0.1/x.tgz\n")
        self.assertEqual(release.rewrite_site_text("llms-full.txt", text, "0.0.2", None, None, "https://s"),
                         text)
        html = '<p>See <a href="https://github.com/o/r/releases/tag/v0.0.1">the old one</a></p>\n'
        self.assertEqual(release.rewrite_site_text("blog/post/index.html", html, "0.0.2", None, None,
                                                   "https://s"), html)

    def test_sitemap_date_lands_in_the_root_block(self):
        out = release.rewrite_site_text("sitemap.xml", SITE["sitemap.xml"], "0.0.2", None, "2026-11-02",
                                        "https://site.invalid")
        self.assertEqual(release.sitemap_lastmod(out, "https://site.invalid/"), "2026-11-02")
        self.assertEqual(release.sitemap_lastmod(out, "https://site.invalid/blog"), "2026-09-01")


class Read(unittest.TestCase):
    def test_a_missing_tool_is_red_not_a_traceback(self):
        with self.assertRaisesRegex(release.Red, "cannot start"):
            release.read(["/nonexistent/release-tool"])


if __name__ == "__main__":
    unittest.main()
