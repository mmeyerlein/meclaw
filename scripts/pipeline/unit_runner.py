#!/usr/bin/env python3
"""meclaw -- the unit runner: one `unittest` process per file, dir or module, in a pool.

WHY THIS EXISTS
===============
The satellites run their Python tests one file per process, serially:
soul2me's `unit` station spends 1 159-1 647 s on 201 files, orga-hive's 758 s.
Each file is independent, so the time is a pool away from a fraction of it.
A satellite station with `parallel.by` in file|dir|module calls this runner
through the core (W10, `pipeline/stations.json`):

    {python} {pipeline}/unit_runner.py --root {root} --by file --workers {workers}
        --include 'tests/test_*.py' --exclude 'tests/lab/**' --slots {slots}
        [--run unittest|script] [--top root|unit] [--slot-env NAME] [--python EXE]
        [--timeout-s N] [--jsonl FILE --run-id ID --station NAME] [--list]

`--include` and `--exclude` repeat. `--list` prints the units (`UNIT <unit>`
each, then `UNIT-LIST <n>`) and runs nothing; exit 1 when none matched.

UNITS
=====
`--include` / `--exclude` are fnmatch patterns over paths relative to
`--root` (`*` crosses `/`, as in the station register). by=file and
by=module: one unit per matching file, run as `<python> -m unittest
<dotted.module>` from the root. by=dir: one unit per directory that holds a
matching file, run as `<python> -m unittest <its matching modules>` -- the
directory's files, never a recursive `discover`, so an excluded or nested
directory is not run twice.

`--run script` (by=file|module): each file runs as `<python> <file>` from the
root, as soul2me's old gate did -- the tree mixes unittest modules and case
scripts; the file's exit code is the verdict. `--top unit` (by=dir): the
units are the DIRECTORIES that match an include (not descended into), each
run as `<python> -m unittest discover -s <dir> -t <dir>` -- a dir without
`__init__.py` whose modules import their neighbours (`import _setup`).

`--by-module-in DIR` (by=dir, repeats; #1695): the named directory
is split into one unit per module, `<dir>/<module>.py`; the other directories
stay one unit each. With `--top unit` the modules are the directory's
`test*.py` (discover's pattern), each run as `discover -s <dir> -t <dir> -p
<module>.py`; a module unit's files for the selection are itself and the
directory's files that are no test module (what reached the directory reaches
it). The key command of `--reuse-key` gets module units in that form.

Every unit runs with the root at the head of PYTHONPATH, so a script finds
`tests.support...` like a module run from the root does.

SLOTS
=====
Every worker holds exactly ONE slot for its whole life: worker i gets
`slots[i]` and passes it to each unit it runs as `MECLAW_SLOT`, its index as
`MECLAW_WORKER`, and with `--slot-env NAME` also as `NAME` (soul2me's
`SOUL2ME_LAB_SLOT`). Fewer slots than workers is a usage error (exit 2),
never two workers on one slot. Without `--slots` the slots are `0..k-1`.

OUTPUT
======
After the pool is done, sorted by unit -- the same order in every run:

    UNIT <unit> <secs>s <GREEN|RED> tests=<n|n/a> fail=<n> [-- <reason>]
    UNIT-SUMMARY <green>/<total> <secs>s <GREEN|RED>

The tail of each RED unit's output goes to stderr. A unit that runs longer
than `--timeout-s` is killed with its process group and is RED with the
reason `timeout after <n>s`. `tests` comes from the unit's unittest or
pytest summary line; without one it is `n/a` (null in the jsonl), never 0.
Exit 5 ("no tests ran") is GREEN only without failures and errors -- a
failed set-up exits 5 too (GH #1313). No unit at all is RED. Exit 0 GREEN, 1 RED,
2 usage. `--jsonl FILE` writes one `test_result` stream line per unit
(`scripts/pipeline/events.py`: `{at, run, kind: note, event: test_result,
text, data: {run, station, part, verdict, secs, tests, fail[, reason]}}`).

SELECTION (#1605)
=================
`--select imports --changed <path> ...` runs only the units whose hull
reaches a changed path (`Hulls`: imports, transitively -- `tests.support`,
`lab/`, `apps/`, `scripts/` on sys.path, a directory a file names as a base --
plus the repository paths the text names, followed through every named
Python file and script -- a test that runs `scripts/go.sh` reaches what go.sh
names, bare or behind `$ROOT/`; a named data file (JSON, TOML, a fixture) is
a leaf: only a diff at that file selects through it; a named directory without
Python below it holds its data files; a changed data file no hull reaches
selects the units naming its deepest named ancestor directory, Python tree or
not). `--guard GLOB` (repeats) names units that
run anyway: tree scanners, whose reads no import shows. A changed file no
hull reaches adds no unit (#1618); fail-safe, every unit runs, only for a
changed path no hull reaches that cannot be read (gone, unreadable) or a
Python file an unresolved import of the hulls may name; `--select-all
REASON` (release, ci) runs every unit. The summary (and `--list`'s `UNIT-LIST`) ends in
` -- selected <k> of <n> files: <reason>`; a diff that reaches no unit is
GREEN with `selected 0 of <n>`. The station register hands these flags to a
station with `"select": "imports"` (`register.py`), a lab station per
directory or module as well, and asks `reach` at plan time: a station whose
diff reaches no unit does not run and says so in the plan (#1695).

REUSE (#1695)
=============
`--reuse-key '<json argv>'` names the repository's key command (the station
file's `"reuse": {"key": [...]}`, `register.py`): run from the root with the
units appended as arguments, it prints one line `<unit> <key>` per unit --
the unit's input key, which the repository owns (the core knows neither its
sets nor its binaries). A value that is no non-empty JSON list of strings is a
usage error (exit 2). Before the pool the runner asks the key command for
every unit it would run and the kit's store (`store.default_path()`, table
`unit_reuse`, created here and nowhere else) for each key: the same repository,
station, unit and key, GREEN, at most seven days before `store.now()` (and not
after it) -- the unit is
`UNIT <unit> 0.0s CACHED ... -- <secs>s saved, key <k> from run <r> at <at>`
and does not run; CACHED counts as passed in the summary. After the pool every
GREEN unit is stored under its key (never RED, never a unit without a key).
`--full` asks no store (every unit runs, GREEN is still stored): the night's
full pass. A key command that fails, or a store that cannot be read, serves
nothing -- every unit runs. The station's numbers stand in one line before the
summary, `UNIT-REUSE ran=<n> cached=<c> saved=<s>s[ -- <why>]` (`reuse_counts`
reads it back), and a CACHED unit's jsonl line carries `saved_s`. The
register hands `--station=<name>` with the key, so stations stay apart, and
`--reuse-repo=<word>` (its register word; by hand: the register word of
`--root`, else the core's), so repositories stay apart -- the store is the
machine's, and a GREEN unit never serves another repository.

The store is the coordinator's, not the lane's (#1695): a
station planned by the register gets `--reuse-hits '<json>'`, the units the
coordinator found in the kit's store under an equal GREEN key
(`{unit: {key, secs, tests, run, at}}`, asked at plan time in the tree of the
run). Then the runner asks and writes no store of its own: it serves a unit
whose key on the lane equals the handed one, runs the rest and prints
`UNIT-KEY <unit> <key>` for every unit it ran, so the coordinator stores
the GREEN ones from the station log (`register.reuse_after`). `--full`
serves no hit. Without `--reuse-hits` (a run by hand) the runner asks
`store.default_path()` itself as above.

Standard library only: the runner travels in the kit to a lane
(`/srv/target/kit/<sha8>/scripts/pipeline/`) and runs there as a script.
"""

import argparse
import concurrent.futures
import datetime
import fnmatch
import json
import os
import queue
import re
import signal
import subprocess
import sys
import threading
import time

try:  # as part of the package (tests, `pipeline.py`) ...
    from . import events as _events
    from . import hang_dump
    from . import store as _store
except ImportError:  # ... or as a script from the kit
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    from pipeline import events as _events  # noqa: E402
    from pipeline import hang_dump  # noqa: E402
    from pipeline import store as _store  # noqa: E402

BY = ("file", "dir", "module")
RUN = ("unittest", "script")
TOP = ("root", "unit")
SKIP_DIRS = frozenset({".git", "__pycache__", "node_modules", ".venv", "venv", "target",
                       "build", ".mypy_cache", ".pytest_cache"})
TAIL_LINES = 30
FAILURE_LINE = re.compile(r"^(FAIL:|ERROR:|not ok\b|FAILED\b|Traceback )")


def keep_failures(lines, n):
    """The last `n` lines of a RED unit plus every failure line above them
    (`FAIL:`/`ERROR:`/`not ok`/`FAILED`/`Traceback`, W10 kit finding K2)."""
    if len(lines) <= n:
        return list(lines)
    head = [l for l in lines[:-n] if FAILURE_LINE.match(l.lstrip())]
    if len(head) > FAILURE_HEAD_MAX:  # review Zb R2 M4: the head is capped too
        more = len(head) - FAILURE_HEAD_MAX
        head = head[:FAILURE_HEAD_MAX] + ["... %d more failure lines in the unit log" % more]
    return head + list(lines[-n:])


FAILURE_HEAD_MAX = 200
UNIT_LOG_MAX_B = 8 << 20  # the last 8 MiB of a unit's output


def _write_unit_logs(dirpath, results):
    try:
        os.makedirs(dirpath, exist_ok=True)
        taken = set()
        for res in results:
            name = re.sub(r"[^A-Za-z0-9_.-]+", "_", str(res["unit"])).strip("._") or "unit"
            stem, i = name, 1
            while name in taken:  # `a/b` and `a_b` sanitize alike (R2 M4)
                i += 1
                name = "%s-%d" % (stem, i)
            taken.add(name)
            text = res.get("output") or ""
            if len(text) > UNIT_LOG_MAX_B:
                text = "... %d characters cut\n" % (len(text) - UNIT_LOG_MAX_B) + text[-UNIT_LOG_MAX_B:]
            with open(os.path.join(dirpath, name + ".log"), "w", encoding="utf-8") as fh:
                fh.write(text)
    except OSError as exc:
        print("unit_runner: unit logs not written to %s (%s)" % (dirpath, exc), file=sys.stderr)
DEFAULT_TIMEOUT_S = 1800

_RAN = re.compile(r"^Ran (\d+) tests? in ", re.MULTILINE)
_FAILED = re.compile(r"^FAILED \(([^)]*)\)", re.MULTILINE)
# pytest's closing line, decorated (`=== 4 passed, 1 failed in 0.31s ===`) or
# quiet (`4 passed in 0.31s`): the script mode's second readable count (#1313).
_PYTEST = re.compile(r"^=*\s*(\d+ [a-z]+(?:, \d+ [a-z]+)*) in [\d.]+s\b", re.MULTILINE)
_PYTEST_RAN = ("passed", "failed", "error", "errors", "skipped", "xfailed", "xpassed")
_PYTEST_FAIL = ("failed", "error", "errors")


# --- the units ------------------------------------------------------------------

def _matches(rel, patterns):
    return any(fnmatch.fnmatch(rel, p) for p in patterns)


def _walk_roots(patterns):
    """The literal directory prefix of each include pattern -- where to walk."""
    out = set()
    for p in patterns:
        parts = []
        for part in p.split("/")[:-1]:
            if any(c in part for c in "*?["):
                break
            parts.append(part)
        out.add("/".join(parts))
    # a prefix inside another one is walked with it
    return sorted(r for r in out if not any(o != r and (o == "" or r.startswith(o + "/"))
                                            for o in out))


def find_files(root, include, exclude=()):
    """Sorted relative paths under `root` that match `include` and not `exclude`."""
    found = set()
    for top in _walk_roots(include):
        start = os.path.join(root, top) if top else root
        for cur, dirs, files in os.walk(start):
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
            for f in files:
                rel = os.path.relpath(os.path.join(cur, f), root).replace(os.sep, "/")
                if _matches(rel, include) and not _matches(rel, exclude):
                    found.add(rel)
    return sorted(found)


def module_of(rel):
    return rel[:-3].replace("/", ".") if rel.endswith(".py") else rel.replace("/", ".")


def find_dirs(root, include, exclude=()):
    """Sorted relative directories under `root` that match `include` and not
    `exclude`; a matching directory is not descended into."""
    found = set()
    for top in _walk_roots(include):
        start = os.path.join(root, top) if top else root
        for cur, dirs, _files in os.walk(start):
            keep = []
            for d in sorted(dirs):
                if d in SKIP_DIRS:
                    continue
                rel = os.path.relpath(os.path.join(cur, d), root).replace(os.sep, "/")
                if _matches(rel, include):
                    if not _matches(rel, exclude):
                        found.add(rel)
                    continue
                keep.append(d)
            dirs[:] = keep
    return sorted(found)


# the modules of a `--top unit` directory run by module: unittest's discover pattern
DISCOVER_PATTERN = "test*.py"


def _dir_modules(root, d):
    """The test modules directly in `d` (`<d>/<module>.py`), as discover finds them."""
    try:
        names = os.listdir(os.path.join(root, d))
    except OSError:
        return []
    return sorted("%s/%s" % (d, f) for f in names
                  if fnmatch.fnmatch(f, DISCOVER_PATTERN) and f.endswith(".py")
                  and os.path.isfile(os.path.join(root, d, f)))


def _test_subpackages(root, d):
    """The packages below `d` that hold a test module: discover on `d` ran
    them, the modules directly in `d` do not."""
    out = []
    for here, dirs, files in os.walk(os.path.join(root, d)):
        dirs[:] = sorted(x for x in dirs if x not in SKIP_DIRS)
        rel = os.path.relpath(here, root).replace(os.sep, "/")
        if rel != d and "__init__.py" in files and any(
                fnmatch.fnmatch(f, DISCOVER_PATTERN) and f.endswith(".py") for f in files):
            out.append(rel)
    return out


def units(root, by, include, exclude=(), top="root", by_module_in=()):
    """`[(unit, [modules])]`, sorted by unit (by=dir with top=unit: `[(dir, [])]`).
    by=dir: a directory named in `by_module_in` gives one unit per module
    (`<dir>/<module>.py`) instead of one for the directory (#1695). ValueError
    for such a directory (top=unit) with test subpackages: they would not run."""
    split = {d.strip("/") for d in by_module_in or ()}
    if by == "dir" and top == "unit":
        out = []
        for d in find_dirs(root, include, exclude):
            if d in split:
                subs = _test_subpackages(root, d)
                if subs:
                    raise ValueError("--by-module-in %s: test subpackage(s) %s would not run "
                                     "by module; name them or keep the directory one unit"
                                     % (d, ", ".join(subs)))
            out += [(m, []) for m in _dir_modules(root, d)] if d in split else [(d, [])]
        return sorted(out)
    files = find_files(root, include, exclude)
    if by in ("file", "module"):
        return [(rel, [module_of(rel)]) for rel in files]
    groups, out = {}, []
    for rel in files:
        d = os.path.dirname(rel) or "."
        if d in split:
            out.append((rel, [module_of(rel)]))
        else:
            groups.setdefault(d, []).append(module_of(rel))
    return sorted(out + list(groups.items()))


# --- the selection (#1605) ------------------------------------------------------

# A changed path that no hull holds and that is only documentation selects nothing.
DOC_SUFFIXES = (".md", ".rst")
DOC_DIRS = ("docs/",)
_DOTTED = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)+$")
_PATHISH = re.compile(r"^[A-Za-z0-9_.@+-][A-Za-z0-9_./@+-]*$")
# where an absolute import is looked up: the root, scripts/ (the satellites put
# it on sys.path), the importing file's own directory (a script's sys.path[0])
IMPORT_BASES = ("", "scripts")


def is_doc(rel):
    return rel.startswith(DOC_DIRS) or rel.endswith(DOC_SUFFIXES)


# What a file names, read by pattern (the stdlib parser costs ~10 ms a file,
# a satellite's unit hull reads ~900 files): import lines (lazy ones too,
# parenthesised names across lines), quoted path-like strings, and runs of them
# joined by `,` or `/` (`os.path.join(ROOT, "lab", "x.json")`, `ROOT / "sets" / "a"`).
_IMPORT = re.compile(r"^[ \t]*import[ \t]+([\w., \t]+)", re.M)
_FROM = re.compile(r"^[ \t]*from[ \t]+(\.*)([\w.]*)[ \t]+import[ \t]+(\([^)]*\)|[^\n#;]+)", re.M)
_QUOTED = re.compile(r"""(["'])([A-Za-z0-9_./@+-]{1,300})\1""")
_RUN = re.compile(r"""(?:(["'])[A-Za-z0-9_.@+-]{1,100}\1[ \t]*[,/][ \t]*)+(["'])[A-Za-z0-9_.@+-]{1,100}\2""")
_PIECE = re.compile(r"""(["'])([A-Za-z0-9_.@+-]{1,100})\1""")
# a script names paths unquoted or behind a
# variable (`python3 scripts/x.py`, `"$ROOT/scripts/x.py"`): every bare
# path-like word, and every tail of it after a `/`
_BARE = re.compile(r"[A-Za-z0-9_./@+-]{1,300}")
# a non-Python file larger than this is data, read as a leaf (it names nothing)
TEXT_MAX_B = 1 << 20
# a script runs what it names, so a test reaches through it; every other
# non-Python file (JSON, TOML, JSONL, a fixture) is data: a leaf (Befund #1605)
SCRIPT_SUFFIXES = (".sh", ".bash", ".zsh", ".js", ".mjs", ".cjs")


def _names(text):
    out = []
    for item in text.strip("() \t\n").replace("\n", ",").split(","):
        name = item.strip().split(" as ")[0].strip().rstrip("\\").strip()
        if name and name != "*" and re.match(r"^[\w.]+$", name):
            out.append(name)
    return out


class Hulls:
    """The hull of a file: the repository files it imports (transitively,
    lazy imports and `importlib.import_module("x")` included) and the
    repository paths its text names (`"scripts/lab.py"`,
    `os.path.join(ROOT, "lab", "x.json")`, `Path(ROOT) / "sets" / "a.json"`) --
    a named file is followed like an import: a Python file, and every other
    script (a shell script names `scripts/x.py` bare or behind `$ROOT/`;
    `SCRIPT_SUFFIXES` or a `#!` line). Every other file is data and a leaf:
    it is in the hull, so a diff at exactly that file selects the test, but
    what it names is not followed.
    A named DIRECTORY without Python below it is data: it holds the files
    below it (`lab/aufnahmen` -> `lab/aufnahmen/r0c.jsonl`; documentation only
    by its own name). One that holds Python files may go onto sys.path and is
    a base for absolute imports in every file
    (`sys.path.insert(0, ".../lab/aufgaben")`, then `import kolonie`). A name
    that resolves to a changed path counts even when the file is gone."""

    def __init__(self, root, changed=()):
        self.root = root
        self.changed = set(changed)
        self.files, self.pydirs = set(), set()
        for cur, dirs, files in os.walk(root):
            dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
            for f in files:
                rel = os.path.relpath(os.path.join(cur, f), root).replace(os.sep, "/")
                self.files.add(rel)
                if f.endswith(".py"):
                    self.pydirs.add(os.path.dirname(rel))
        self.alldirs, self.pytrees = set(), set()
        for rel in self.files:
            d = os.path.dirname(rel)
            while d and d not in self.alldirs:
                self.alldirs.add(d)
                d = os.path.dirname(d)
        for d in self.pydirs:
            while d and d not in self.pytrees:
                self.pytrees.add(d)
                d = os.path.dirname(d)
        self.bases = set(IMPORT_BASES)
        self._raw, self._pcache, self._mcache = {}, {}, {}
        self._refs, self._dirs, self._hull, self._unres = {}, {}, {}, {}
        self._named = {}

    def _exists(self, rel):
        return rel in self.files or rel in self.changed

    def _module(self, dotted, here):
        key = (dotted, here)
        if key in self._mcache:
            return self._mcache[key]
        found = self._mcache[key] = set()
        parts = dotted.split(".")
        for base in self.bases | {here}:
            stem = base
            for part in parts:
                stem = stem + "/" + part if stem else part
                for cand in (stem + ".py", stem + "/__init__.py"):
                    if self._exists(cand):
                        found.add(cand)
        return found

    def _path(self, text, here, dirs):
        key = (text, here)
        if key in self._pcache:
            found, named = self._pcache[key]
            dirs |= named
            return found
        found, named = set(), set()
        self._pcache[key] = (found, named)
        for base in ("", here):
            cand = os.path.normpath(os.path.join(base, text)).replace(os.sep, "/")
            if cand.startswith("../") or cand in (".", ".."):
                continue
            if self._exists(cand):
                found.add(cand)
            elif cand in self.alldirs:
                named.add(cand)  # a base when it holds Python, else its data
        dirs |= named
        return found

    def raw(self, rel):
        """What `rel` names, read once: `[(kind, ...)]`."""
        if rel in self._raw:
            return self._raw[rel]
        out = []
        self._raw[rel] = out
        py = rel.endswith(".py")
        path = os.path.join(self.root, rel)
        try:
            if not py and os.path.getsize(path) > TEXT_MAX_B:
                return out
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
        except OSError:
            return out
        if not py and "\0" in text[:4096]:
            return out  # binary
        for m in _IMPORT.finditer(text):
            out += [("mod", n) for n in _names(m.group(1))]
        for m in _FROM.finditer(text):
            dots, module, names = len(m.group(1)), m.group(2), _names(m.group(3))
            if dots:
                out.append(("rel", dots, module, names))
            elif module:
                out.append(("mod", module))
                out += [("mod", "%s.%s" % (module, n)) for n in names]
        texts = [m.group(2) for m in _QUOTED.finditer(text)]
        texts += ["/".join(p.group(2) for p in _PIECE.finditer(m.group(0)))
                  for m in _RUN.finditer(text)]
        if not py:
            for word in set(_BARE.findall(text)):
                if "/" in word:
                    parts = word.strip("/").split("/")
                    texts += ["/".join(parts[i:]) for i in range(len(parts))]
                elif "." in word:
                    texts.append(word)
        for t in dict.fromkeys(texts):
            if _DOTTED.match(t):
                out.append(("mod", t))
            if _PATHISH.match(t):
                out.append(("path", t))
        return out

    def is_script(self, rel):
        """`rel` runs what it names: a script suffix or a `#!` line."""
        if rel.endswith(SCRIPT_SUFFIXES):
            return True
        try:
            with open(os.path.join(self.root, rel), "rb") as fh:
                return fh.read(2) == b"#!"
        except OSError:
            return False

    def refs(self, rel):
        """The repository files `rel` names directly (imports and paths)."""
        if rel in self._refs:
            return self._refs[rel]
        out, dirs, unres = set(), set(), set()
        here = os.path.dirname(rel)
        pkg = here.split("/") if here else []
        for item in self.raw(rel):
            if item[0] == "mod":
                found = self._module(item[1], here)
                out |= found
                if not found:
                    unres.add(item[1])
            elif item[0] == "path":
                out |= self._path(item[1], here, dirs)
            else:
                _kind, level, module, names = item
                up = pkg[:len(pkg) - (level - 1)] if level - 1 <= len(pkg) else []
                mod = ".".join(up + ([module] if module else []))
                for name in ([mod] if mod else []) + [mod + "." + n if mod else n for n in names]:
                    stem = name.replace(".", "/")
                    found = {c for c in (stem + ".py", stem + "/__init__.py") if self._exists(c)}
                    out |= found
                    if not found:
                        unres.add(name)
        out.discard(rel)
        self._refs[rel] = out
        self._dirs[rel] = dirs
        self._unres[rel] = unres
        return out

    def unresolved(self):
        """The dotted names the files read so far import and no repository
        file resolves (a sys.path entry the text does not show, a package
        outside the tree)."""
        return set().union(*self._unres.values()) if self._unres else set()

    def hull(self, rel):
        """`(files, dirs)`: `rel` and every repository file it reaches,
        transitively, and the directories those files name."""
        if rel in self._hull:
            return self._hull[rel]
        seen, dirs, named, todo = set(), set(), set(), [rel]
        while todo:
            cur = todo.pop()
            if cur in seen:
                continue
            seen.add(cur)
            if cur == rel or cur.endswith(".py") or self.is_script(cur):
                # Python and scripts are followed: a test that runs `scripts/go.sh`
                # reaches what go.sh names (Review #1605); data is a leaf (Befund #1605)
                todo += [r for r in self.refs(cur) if r not in seen]
                dirs |= self._dirs[cur] - self.pytrees
                named |= self._dirs[cur]
        self._hull[rel] = (seen, dirs)
        self._named[rel] = named
        return seen, dirs

    def named(self, rel):
        """Every directory the hull of `rel` names, Python trees included
        (`hull` keeps only the ones without Python below them)."""
        self.hull(rel)
        return self._named[rel]

    def settle(self, rels):
        """Hull every file of `rels`; again while the directories they name
        grew the import bases (a directory named late reaches imports read
        early). The parse stays, only the resolution runs again."""
        while True:
            for rel in rels:
                self.hull(rel)
            named = set()
            for dirs in self._dirs.values():
                named |= dirs & self.pydirs
            if named <= self.bases:
                return
            self.bases |= named
            self._refs, self._dirs, self._hull, self._mcache = {}, {}, {}, {}
            self._unres, self._named = {}, {}


def _reaches(hull, path):
    files, dirs = hull
    return path in files or (not is_doc(path) and any(path.startswith(d + "/") for d in dirs))


def _is_data(hulls, root, path):
    """`path` is a readable data file: no documentation, no Python, no script
    (those have their own fail-safe or nothing below them to read)."""
    return (not is_doc(path) and not path.endswith(".py")
            and os.access(os.path.join(root, path), os.R_OK) and not hulls.is_script(path))


def _nearest_namers(path, named):
    """The units whose hull names the deepest named ancestor directory of
    `path`, Python trees included: a test that names `fixtures/set/` reads
    what lies below it, built from a variable the text does not show (Review
    #1618). Every named ancestor would be too broad; none named, none."""
    d = os.path.dirname(path)
    while d:
        owners = {u for u, dirs in named.items() if d in dirs}
        if owners:
            return owners
        d = os.path.dirname(d)
    return set()


def _may_import(path, names):
    """`path` (a changed Python file) is what one of the unresolved dotted
    `names` may import: its path ends in the name's module or package."""
    if not path.endswith(".py"):
        return False
    for name in names:
        stem = name.replace(".", "/")
        for tail in (stem + ".py", stem + "/__init__.py"):
            if path == tail or path.endswith("/" + tail):
                return True
    return False


def select_units(root, todo, changed, guards=(), unit_files=None):
    """`(picked, reason)`: the units of `todo` (`[(unit, modules)]`) whose
    files' hull reaches a changed path, plus every unit a `guards` glob
    matches. A changed data file no hull reaches selects the units whose
    hull names its deepest named ancestor directory (Review #1618); any
    other changed file no hull reaches adds no unit (#1618,
    OR-w1.reichweite.1). Fail-safe, every unit runs, only where a test may
    reach it unseen: a changed path no hull reaches that cannot be read (gone
    or unreadable), or a Python file an import of the hulls may name that no
    repository file resolved. `unit_files(unit)` lists a unit's files
    (default: the unit itself)."""
    files_of = unit_files or (lambda unit: [unit])
    hulls = Hulls(root, changed)
    hulls.settle([rel for unit, _mods in todo for rel in files_of(unit)])
    reach, named = {}, {}
    for unit, _mods in todo:
        files, dirs, nd = set(), set(), set()
        for rel in files_of(unit):
            f, d = hulls.hull(rel)
            files |= f
            dirs |= d
            nd |= hulls.named(rel)
        reach[unit] = (files, dirs)
        named[unit] = nd
    guarded = {u for u, _m in todo if any(_matches(f, guards) for f in [u] + list(files_of(u)))}
    picked, hit, unknown = set(guarded), set(), []
    for path in sorted(set(changed)):
        owners = {u for u, hull in reach.items() if _reaches(hull, path)}
        if not owners and _is_data(hulls, root, path):
            owners = _nearest_namers(path, named)
        if owners:
            picked |= owners
            hit.add(path)
        elif not is_doc(path):
            unknown.append(path)
    unread = [p for p in unknown if not os.access(os.path.join(root, p), os.R_OK)]
    names = hulls.unresolved()
    unseen = [p for p in unknown if p not in unread and _may_import(p, names)]
    for paths, why in ((unread, "cannot be read"), (unseen, "may be an unresolved import")):
        if paths:
            more = " and %d more" % (len(paths) - 1) if len(paths) > 1 else ""
            return [u for u, _m in todo], "%s%s %s (all run)" % (paths[0], more, why)
    n_guard = len(guarded)
    reason = "imports reach %d of %d changed files, %d %s" % (
        len(hit), len(set(changed)), n_guard, "guard" if n_guard == 1 else "guards")
    return [u for u, _m in todo if u in picked], reason


def select_files(root, files, changed, guards=()):
    """`select_units` over plain test files: `(picked files, reason)`."""
    return select_units(root, [(f, []) for f in files], changed, guards)


def _dir_files(root, unit, modules):
    if modules:
        return [m.replace(".", "/") + ".py" for m in modules]
    if unit.endswith(".py"):
        # a module of a top=unit directory run by module: itself and the
        # directory's files that are no test module of their own (`_setup.py`),
        # what reached the directory reaches its modules
        d = os.path.dirname(unit)
        others = set(_dir_modules(root, d)) - {unit}
        return [unit] + [f for f in _dir_files(root, d, []) if f not in others]
    out = []
    for cur, dirs, files in os.walk(os.path.join(root, unit)):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        out += [os.path.relpath(os.path.join(cur, f), root).replace(os.sep, "/")
                for f in sorted(files) if f.endswith(".py")]
    return out


# --- one unit -------------------------------------------------------------------

def counts(text):
    """`(tests, fail)` from unittest's closing lines, else from pytest's;
    `tests` is None when the output carries neither (GH #1313: soul2me's case
    scripts ran 85-870 s and reported `tests=0` -- `0` claimed that nothing
    ran, the runner only could not read a count). `tests == 0` is only ever
    a summary that says so."""
    ran = _RAN.findall(text)
    if ran:
        fail = 0
        failed = _FAILED.findall(text)
        if failed:
            for item in failed[-1].split(","):
                key, _, value = item.strip().partition("=")
                if key in ("failures", "errors", "unexpected successes") and value.isdigit():
                    fail += int(value)
        return int(ran[-1]), fail
    pytest = _PYTEST.findall(text)
    if pytest:
        tests = fail = 0
        seen = False  # review KX I1: `12 cases in 85.1s` has the form, not the keys
        for item in pytest[-1].split(","):
            value, _, key = item.strip().partition(" ")
            if key in _PYTEST_RAN:
                tests += int(value)
                seen = True
            if key in _PYTEST_FAIL:
                fail += int(value)
        if seen:
            return tests, fail
    return None, 0


def _last_line(text):
    lines = [l for l in text.strip().splitlines() if l.strip()]
    return lines[-1].strip() if lines else ""


def unit_argv(unit, modules, root, python, run="unittest", top="root"):
    """The command of one unit (run from `root`)."""
    if run == "script":
        return [python, unit]
    if top == "unit" and not modules:
        where, pattern = os.path.join(root, unit), []
        if unit.endswith(".py"):
            # a module of a directory run by module (#1695): from its directory
            where, pattern = os.path.dirname(where), ["-p", os.path.basename(unit)]
        return hang_dump.argv(python, "unittest") + ["discover", "-s", where, "-t", where] + pattern
    # Through the hang dump: a unit stuck past the cap shows its stacks (TV-Z5).
    return hang_dump.argv(python, "unittest") + list(modules)


def run_unit(unit, modules, root, python, env, timeout_s, run="unittest", top="root"):
    """Run one unit; `{unit, verdict, secs, tests, fail, reason, output}`."""
    argv = unit_argv(unit, modules, root, python, run, top)
    t0 = time.monotonic()
    try:
        proc = subprocess.Popen(argv, cwd=root, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, start_new_session=True)
    except OSError as e:
        reason = "cannot start %s: %s" % (argv[0], e.strerror or e)
        return {"unit": unit, "verdict": "RED", "secs": round(time.monotonic() - t0, 3),
                "tests": 0, "fail": 1, "reason": reason, "output": reason}
    timed_out = False
    try:
        output, _ = proc.communicate(timeout=timeout_s)
    except subprocess.TimeoutExpired:
        timed_out = True
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            proc.kill()
        output, _ = proc.communicate()
    secs = round(time.monotonic() - t0, 3)
    output = output or ""
    tests, fail = counts(output)
    if timed_out:
        verdict, reason = "RED", "timeout after %ds" % timeout_s
    elif proc.returncode == 0:
        verdict, reason = "GREEN", ""
    elif run == "unittest" and proc.returncode == 5 and tests == 0 and fail == 0:
        # Python 3.12: a module without tests exits 5 ("NO TESTS RAN"). Only
        # without failures and errors: a failed setUpClass exits 5 as well,
        # with `FAILED (errors=1)` -- that unit was GREEN (GH #1313). And only
        # beside a summary that says 0: exit 5 without one is no statement.
        verdict, reason = "GREEN", ""
    elif run == "unittest" and tests == 0 and fail:
        # A failed setUpClass: no test ran, the summary counts the error.
        # Python 3.12 exits 5 here, 3.14 exits 1 (#1571); the summary names
        # it, not the exit code.
        verdict, reason = "RED", "set-up failed, no test ran"
    elif run == "unittest" and proc.returncode == 5:
        verdict, reason, fail = "RED", "exit 5 without a readable test summary", 1
    else:
        verdict = "RED"
        reason = _last_line(output) or "exit %d" % proc.returncode
        if fail == 0:
            fail = 1
    return {"unit": unit, "verdict": verdict, "secs": secs, "tests": tests, "fail": fail,
            "reason": reason, "output": output}


# --- the pool -------------------------------------------------------------------

def unit_env(root, base_env=None):
    """`base_env` (default: ours) with `root` at the head of PYTHONPATH and
    `MECLAW_UNIT_RUNNER` naming this runner: a satellite's negative test asks
    it for its own unit list (`--list`, GH #1147), and on a lane the runner
    lives in the kit, not in a meclaw tree the test could find."""
    env = dict(base_env if base_env is not None else os.environ)
    rest = [p for p in (env.get("PYTHONPATH") or "").split(os.pathsep) if p and p != root]
    env["PYTHONPATH"] = os.pathsep.join([root] + rest)
    env["MECLAW_UNIT_RUNNER"] = os.path.realpath(os.path.abspath(__file__))
    return env


def run_pool(todo, root, python, workers, slots, slot_env=None, timeout_s=DEFAULT_TIMEOUT_S,
             base_env=None, run="unittest", top="root"):
    """Run `todo` = `[(unit, modules)]` on `workers` threads; results sorted by unit.

    Each pool thread takes one `(index, slot)` when it starts and keeps it:
    worker i always runs with `slots[i]`."""
    free = queue.Queue()
    for i in range(workers):
        free.put((i, slots[i]))
    local = threading.local()

    def claim():
        local.worker, local.slot = free.get_nowait()

    def job(unit, modules):
        env = unit_env(root, base_env)
        env["MECLAW_SLOT"] = str(local.slot)
        env["MECLAW_WORKER"] = str(local.worker)
        if slot_env:
            env[slot_env] = str(local.slot)
        res = run_unit(unit, modules, root, python, env, timeout_s, run, top)
        res["worker"], res["slot"] = local.worker, local.slot
        return res

    with concurrent.futures.ThreadPoolExecutor(max_workers=workers, initializer=claim) as pool:
        futures = [pool.submit(job, unit, modules) for unit, modules in todo]
        results = [f.result() for f in futures]
    return sorted(results, key=lambda r: r["unit"])


def line(res):
    tests = "n/a" if res["tests"] is None else "%d" % res["tests"]
    text = "UNIT %s %.1fs %s tests=%s fail=%d" % (res["unit"], res["secs"], res["verdict"],
                                                 tests, res["fail"])
    if res["verdict"] == "CACHED":
        return "%s -- %.1fs saved, %s" % (text, res["saved_s"], res["reason"])
    return "%s -- %s" % (text, res["reason"]) if res["verdict"] == "RED" and res["reason"] else text


def summary(results, secs, run="unittest"):
    """The closing line and the verdict. A unittest run where no test ran at all
    is RED (GH #997, re-check W10 I2): a station glob that only hits test-less
    modules would otherwise report a GREEN gate without one test. A single
    test-less unit stays GREEN. Only counted units decide it: a unit without a
    readable count (`tests=n/a`, mostly script mode) is not "no test ran", and
    its exit code rules (GH #1313)."""
    green = sum(1 for r in results if r["verdict"] in ("GREEN", "CACHED"))
    verdict = "GREEN" if results and green == len(results) else "RED"
    text = "UNIT-SUMMARY %d/%d %.1fs %s" % (green, len(results), secs, verdict)
    counted = [r["tests"] for r in results]
    if verdict == "GREEN" and None not in counted and sum(counted) == 0:
        verdict = "RED"
        text = "UNIT-SUMMARY %d/%d %.1fs RED -- no test ran in %d units" % (
            green, len(results), secs, len(results))
    return text, verdict


def _now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(
        timespec="milliseconds").replace("+00:00", "Z")


def test_result_rows(results, run, station):
    """One `test_result` stream line per unit, validated against events.py."""
    rows = []
    for res in results:
        data = {"run": run, "station": station, "part": res["unit"], "verdict": res["verdict"],
                "secs": float(res["secs"]), "tests": res["tests"], "fail": res["fail"]}
        if res["reason"]:
            data["reason"] = res["reason"]
        if res["verdict"] == "CACHED":
            data["saved_s"] = float(res["saved_s"])
        _events.validate("test_result", "note", data)
        rows.append({"at": _now(), "run": run, "kind": "note", "event": "test_result",
                     "text": _events.summary_text("test_result", data), "data": data})
    return rows


# --- the reuse per unit (#1695) ---------------------------------------------------

REUSE_TABLE = "unit_reuse"
REUSE_MAX_AGE = datetime.timedelta(days=7)
REUSE_VERDICTS = ("GREEN",)  # a RED, a timeout, a FLAKY is never served again
REUSE_KEY_TIMEOUT_S = 600
_REUSE_LINE = re.compile(r"^UNIT-REUSE ran=(\d+) cached=(\d+) saved=([\d.]+)s\b", re.M)
# the store's own section of the runner: created here, beside the kit's tables,
# never through the store's numbered migrations (additive, `IF NOT EXISTS`).
# The store is the machine's, shared by every repository: a row belongs to its
# repository (the register word, `schedule.repo_of`) as the kit's cache keeps
# `meta.repo` -- a GREEN unit never serves another repository.
_REUSE_DDL = ("CREATE TABLE IF NOT EXISTS %s (repo TEXT NOT NULL, station TEXT NOT NULL, "
              "unit TEXT NOT NULL, key TEXT NOT NULL, verdict TEXT NOT NULL, secs REAL, "
              "tests INTEGER, run TEXT, at TEXT NOT NULL, "
              "PRIMARY KEY (repo, station, unit, key))" % REUSE_TABLE)


def reuse_open(path=None):
    """The kit's store (`store.default_path()` unless `path`) with the runner's
    table `unit_reuse`. A table of the first form (no `repo`) is dropped: its
    rows name no repository, and a reuse store only saves time."""
    db = _store.open(path)
    with _store.tx(db):
        cols = [r[1] for r in db.execute("PRAGMA table_info(%s)" % REUSE_TABLE)]
        if cols and "repo" not in cols:
            db.execute("DROP TABLE %s" % REUSE_TABLE)
        db.execute(_REUSE_DDL)
    return db


def _repo_word(repo):
    if not isinstance(repo, str) or not repo.strip():
        raise ValueError("the reuse store needs the repo of its rows, not %r" % (repo,))
    return repo.strip()


def unit_repo(root):
    """The repository of the tree `root` as the kit names it (`schedule.repo_of`:
    a satellite's register word, else the core's); None when it cannot be told."""
    try:
        try:
            from . import schedule
        except ImportError:
            from pipeline import schedule  # noqa: E402
        return schedule.repo_of(root)
    except Exception:  # noqa: BLE001 -- no repository: the store is not used
        return None


def unit_keys(root, argv, names, timeout_s=REUSE_KEY_TIMEOUT_S):
    """`(keys, error)`: the repository's key per unit -- `argv` run from the
    root with the units appended, one line `<unit> <key>` each. A unit the
    command names no key for runs; a command that fails serves nothing."""
    if not names:
        return {}, None
    try:
        proc = subprocess.run(list(argv) + list(names), cwd=root, capture_output=True,
                              text=True, timeout=timeout_s)
    except (OSError, subprocess.TimeoutExpired) as exc:
        return {}, "key command failed (%s)" % (getattr(exc, "strerror", None) or exc)
    if proc.returncode != 0:
        tail = (proc.stderr or proc.stdout or "").strip().splitlines()[-1:] or [""]
        return {}, "key command failed (exit %d%s)" % (proc.returncode,
                                                       ": " + tail[0] if tail[0] else "")
    want, keys = set(names), {}
    for text in proc.stdout.splitlines():
        parts = text.strip().rsplit(" ", 1)
        if len(parts) == 2 and parts[0] in want and parts[1]:
            keys[parts[0]] = parts[1]
    return keys, None


def reuse_lookup(db, repo, station, keys, now=None):
    """`{unit: row}` of the units of `keys` (`{unit: key}`) the store holds
    GREEN under the same repository, station and key, at most `REUSE_MAX_AGE`
    before `now` (default `store.now()`) and not after it."""
    repo = _repo_word(repo)
    now_dt = _store.parse_at(now or _store.now())
    out = {}
    for unit, key in sorted(keys.items()):
        row = db.execute("SELECT * FROM %s WHERE repo=? AND station=? AND unit=? AND key=?"
                         % REUSE_TABLE, (repo, station, unit, key)).fetchone()
        if row is None or row["verdict"] not in REUSE_VERDICTS:
            continue
        try:
            age = now_dt - _store.parse_at(row["at"])
        except (TypeError, ValueError):
            continue
        if datetime.timedelta(0) <= age <= REUSE_MAX_AGE:
            out[unit] = dict(row)
    return out


def reuse_record(db, repo, station, keys, results, run, at=None, verdicts=REUSE_VERDICTS):
    """Store the GREEN results of `results` under their repository and key --
    never another verdict, never a unit without a key, never a CACHED one."""
    repo = _repo_word(repo)
    if any(v not in REUSE_VERDICTS for v in verdicts):
        raise ValueError("only %s are stored, not %s" % (REUSE_VERDICTS, list(verdicts)))
    at = at or _store.now()
    with _store.tx(db):
        for res in results:
            key = keys.get(res["unit"])
            if res["verdict"] not in verdicts or not key:
                continue
            db.execute("INSERT OR REPLACE INTO %s VALUES (?,?,?,?,?,?,?,?,?)" % REUSE_TABLE,
                       (repo, station, res["unit"], key, res["verdict"], float(res["secs"]),
                        res.get("tests"), run, at))


def cached_result(unit, row):
    """The result of a unit served from the store: it did not run, its stored
    seconds are saved."""
    return {"unit": unit, "verdict": "CACHED", "secs": 0.0, "tests": row.get("tests"), "fail": 0,
            "reason": "key %s from run %s at %s" % (row["key"][:12], row.get("run"), row.get("at")),
            "output": "", "saved_s": float(row.get("secs") or 0.0), "worker": None, "slot": None}


def reuse_line(results, full=False, error=None, why="full"):
    """`UNIT-REUSE ran=<n> cached=<c> saved=<s>s[ -- <why>]`: the station's numbers
    for the receipt (`reuse_counts` reads them back from the log)."""
    cached = [r for r in results if r["verdict"] == "CACHED"]
    text = "UNIT-REUSE ran=%d cached=%d saved=%.1fs" % (
        len(results) - len(cached), len(cached), sum(r["saved_s"] for r in cached))
    if full:
        text += " -- %s: the store is not asked" % (why or "full")
    elif error:
        text += " -- reuse: %s" % error
    return text


def reuse_counts(text):
    """`{ran, cached, saved_s}` of a station's `UNIT-REUSE` line, None without one."""
    found = _REUSE_LINE.findall(text or "")
    if not found:
        return None
    ran, cached, saved = found[-1]
    return {"ran": int(ran), "cached": int(cached), "saved_s": float(saved)}


# --- command line ---------------------------------------------------------------

def _parser():
    ap = argparse.ArgumentParser(prog="unit_runner", description=__doc__.splitlines()[0])
    ap.add_argument("--root", required=True)
    ap.add_argument("--by", choices=BY, default="file")
    ap.add_argument("--run", choices=RUN, default="unittest",
                    help="script: each file as `<python> <file>`, its exit code the verdict")
    ap.add_argument("--top", choices=TOP, default="root",
                    help="unit (by=dir): discover each matching dir with itself as top level")
    ap.add_argument("--by-module-in", action="append", default=[], metavar="DIR",
                    help="by=dir: this directory runs one unit per module (repeats)")
    ap.add_argument("--workers", type=int, default=1)
    ap.add_argument("--include", action="append", default=[])
    ap.add_argument("--exclude", action="append", default=[])
    ap.add_argument("--slots", default="", help="comma-separated, one per worker")
    ap.add_argument("--slot-env", default=None, help="also pass the slot as this variable")
    ap.add_argument("--python", default=sys.executable)
    ap.add_argument("--timeout-s", type=int, default=DEFAULT_TIMEOUT_S)
    ap.add_argument("--jsonl", default=None, help="write one test_result line per unit")
    ap.add_argument("--run-id", default="local", help="the run id of the jsonl lines")
    ap.add_argument("--station", default="unit", help="the station of the jsonl lines")
    ap.add_argument("--list", action="store_true", help="print the units, run nothing")
    ap.add_argument("--select", choices=("imports",), default=None,
                    help="run only the units whose hull reaches a --changed path")
    ap.add_argument("--changed", action="append", default=[],
                    help="a changed path of the diff (repeats)")
    ap.add_argument("--guard", action="append", default=[],
                    help="a glob of units that always run under --select")
    ap.add_argument("--select-all", default=None, metavar="REASON",
                    help="under --select: run every unit, for this reason (release, ci)")
    ap.add_argument("--reuse-key", default=None, metavar="JSON_ARGV",
                    help="the repository's command that prints '<unit> <key>' per unit")
    ap.add_argument("--reuse-repo", default=None, metavar="WORD",
                    help="the repository of the store's rows (default: the register word "
                         "of --root, else the core's)")
    ap.add_argument("--reuse-hits", default=None, metavar="JSON",
                    help="the coordinator's hits {unit: {key, secs, tests, run, at}}: "
                         "no store of the lane is asked or written")
    ap.add_argument("--full", action="store_true",
                    help="with --reuse-key: ask no store, every unit runs (its GREEN is stored)")
    ap.add_argument("--full-why", default="full",
                    help="with --full: why no store is asked (release, ci, cache off), "
                         "named in the UNIT-REUSE line")
    return ap


def reuse_key_argv(value):
    """The key command of `--reuse-key`: a non-empty JSON list of strings, else None."""
    try:
        argv = json.loads(value)
    except ValueError:
        return None
    if not isinstance(argv, list) or not argv or not all(isinstance(a, str) and a for a in argv):
        return None
    return argv


def reuse_hits(value):
    """The hits of `--reuse-hits`: `{unit: row}` with a string `key`, else None."""
    try:
        hits = json.loads(value)
    except ValueError:
        return None
    if not isinstance(hits, dict) or not all(
            isinstance(u, str) and isinstance(r, dict) and isinstance(r.get("key"), str)
            for u, r in hits.items()):
        return None
    return hits


def planned_units(root, argv):
    """For the coordinator (#1695): the units a station's runner argv (the
    words after `unit_runner.py`) would run over the tree at `root` after
    its selection; None when the argv cannot be read."""
    try:
        args = _parser().parse_args(list(argv))
    except SystemExit:
        return None
    if not args.include:
        return None
    try:
        todo = units(root, args.by, args.include, args.exclude, args.top, args.by_module_in)
    except ValueError:  # the runner refuses it on the lane: the station runs and says why
        return None
    return [u for u, _m in _narrow(root, todo, args)[0]]


def reach(root, argv):
    """For the planner (#1695): `(picked, found, note)` of a station's runner
    argv (the words after `unit_runner.py`) over the tree at `root` -- the
    units its `--select` keeps, the units it finds and the summary's
    ` -- selected k of n ...`; None when the argv does not select or cannot be
    read (the station then runs, fail-safe)."""
    try:
        args = _parser().parse_args(list(argv))
    except SystemExit:
        return None
    if not args.select or not args.include:
        return None
    try:
        todo = units(root, args.by, args.include, args.exclude, args.top, args.by_module_in)
    except ValueError:  # the runner refuses it on the lane: the station runs and says why
        return None
    picked, note = _narrow(root, todo, args)
    return len(picked), len(todo), note


def _narrow(root, todo, args):
    """`(todo, note)`: under `--select imports` the units the diff reaches and
    the summary's ` -- selected k of n <files|dirs>: <reason>`; else unchanged."""
    if not args.select:
        return todo, ""
    word = "units" if args.by_module_in else "dirs" if args.by == "dir" else "files"
    if args.select_all is not None:
        return todo, " -- selected %d of %d %s: %s" % (len(todo), len(todo), word,
                                                          args.select_all or "every file")
    picked, reason = select_units(root, todo, args.changed, args.guard,
                                  lambda u: _dir_files(root, u, dict(todo)[u])
                                  if args.by == "dir" else [u])
    keep = set(picked)
    return [t for t in todo if t[0] in keep], " -- selected %d of %d %s: %s" % (
        len(keep), len(todo), word, reason)


def _serve(keys, todo, repo, station):
    """`(served, rest)`: the units the store holds under their key, and the rest.
    A store that cannot be read serves nothing (every unit runs)."""
    try:
        db = reuse_open()
        try:
            hits = reuse_lookup(db, repo, station, keys)
        finally:
            db.close()
    except Exception as exc:  # noqa: BLE001 -- a broken store never fails the station
        print("unit_runner: reuse store not read (%s)" % exc, file=sys.stderr)
        return [], todo
    return ([cached_result(u, hits[u]) for u, _m in todo if u in hits],
            [t for t in todo if t[0] not in hits])


def _store_green(keys, results, repo, station, run):
    try:
        db = reuse_open()
        try:
            reuse_record(db, repo, station, keys, results, run)
        finally:
            db.close()
    except Exception as exc:  # noqa: BLE001 -- the verdict stands without the store
        print("unit_runner: reuse store not written (%s)" % exc, file=sys.stderr)


def main(argv=None):
    args = _parser().parse_args(argv)
    root = os.path.abspath(args.root)
    if args.workers < 1:
        print("unit_runner: --workers must be >= 1", file=sys.stderr)
        return 2
    if not args.include:
        print("unit_runner: at least one --include", file=sys.stderr)
        return 2
    if args.run == "script" and args.by == "dir":
        print("unit_runner: --run script runs files (--by file|module), not dirs", file=sys.stderr)
        return 2
    if args.top == "unit" and args.by != "dir":
        print("unit_runner: --top unit is a form of --by dir", file=sys.stderr)
        return 2
    if args.by_module_in and args.by != "dir":
        print("unit_runner: --by-module-in splits the dirs of --by dir", file=sys.stderr)
        return 2
    if args.reuse_key is not None and reuse_key_argv(args.reuse_key) is None:
        print("unit_runner: --reuse-key must be a JSON list of strings", file=sys.stderr)
        return 2
    handed = None
    if args.reuse_hits is not None:
        handed = reuse_hits(args.reuse_hits)
        if handed is None or args.reuse_key is None:
            print("unit_runner: --reuse-hits must be a JSON object of {unit: {key, ...}} "
                  "beside --reuse-key", file=sys.stderr)
            return 2
    try:
        found_units = units(root, args.by, args.include, args.exclude, args.top,
                            args.by_module_in)
    except ValueError as exc:
        print("unit_runner: %s" % exc, file=sys.stderr)
        return 2
    if args.list:
        todo = found_units
        todo, note = _narrow(root, todo, args)
        for unit, _mods in todo:
            print("UNIT %s" % unit)
        print("UNIT-LIST %d%s" % (len(todo), note), flush=True)
        return 0 if todo or note else 1
    slots = [s.strip() for s in args.slots.split(",") if s.strip()] if args.slots else \
        [str(i) for i in range(args.workers)]
    if len(slots) < args.workers:
        print("unit_runner: %d slots for %d workers -- every worker needs its own slot"
              % (len(slots), args.workers), file=sys.stderr)
        return 2
    if len(set(slots[:args.workers])) < args.workers:
        print("unit_runner: the slots of the workers must be distinct", file=sys.stderr)
        return 2
    t0 = time.monotonic()
    todo = found_units
    found = len(todo)
    todo, note = _narrow(root, todo, args)
    keys, served, key_error = {}, [], None
    repo = args.reuse_repo or (unit_repo(root) if args.reuse_key is not None else None)
    if args.reuse_key is not None and todo and not repo:
        key_error = "no repository for the store"
    elif args.reuse_key is not None and todo:
        keys, key_error = unit_keys(root, reuse_key_argv(args.reuse_key), [u for u, _m in todo],
                                    min(args.timeout_s, REUSE_KEY_TIMEOUT_S))
        if handed is not None:
            # the coordinator asked the kit's store; the lane checks the key itself
            if not args.full:
                hit = {u: r for u, r in handed.items() if keys.get(u) == r["key"]}
                served = [cached_result(u, dict(hit[u], key=keys[u]))
                          for u, _m in todo if u in hit]
                todo = [t for t in todo if t[0] not in hit]
        elif keys and not args.full:
            served, todo = _serve(keys, todo, repo, args.station)
    results = run_pool(todo, root, args.python, min(args.workers, max(1, len(todo))),
                       slots, args.slot_env, args.timeout_s, run=args.run,
                       top=args.top) if todo else []
    if keys and handed is None:
        _store_green(keys, results, repo, args.station, args.run_id)
    ran_keys = [(r["unit"], keys[r["unit"]]) for r in results if keys.get(r["unit"])]
    results = sorted(results + served, key=lambda r: r["unit"])
    secs = time.monotonic() - t0
    for res in results:
        print(line(res))
    text, verdict = summary(results, secs, args.run)
    if note and not results and found:
        # the diff reaches no test: nothing to run is the verdict, not a fault
        text, verdict = "UNIT-SUMMARY 0/0 %.1fs GREEN" % secs, "GREEN"
    elif not results:
        text += " -- no unit matched %s" % " ".join(args.include)
    text += note
    if args.reuse_key is not None:
        for unit, key in sorted(ran_keys):
            print("UNIT-KEY %s %s" % (unit, key))
        print(reuse_line(results, args.full, key_error, args.full_why))
    print(text, flush=True)
    for res in results:
        if res["verdict"] == "RED":
            tail = keep_failures(res["output"].rstrip().splitlines(), TAIL_LINES)
            print("--- %s (worker %s, slot %s)\n%s" % (res["unit"], res["worker"], res["slot"],
                                                      "\n".join(tail)), file=sys.stderr)
    if args.jsonl:
        # K2: the full output of every unit stays on the lane next to the
        # jsonl (`<jsonl>.d/<unit>.log`) -- the cut above is for the stream.
        _write_unit_logs(args.jsonl + ".d", results)
    if args.jsonl:
        with open(args.jsonl, "w", encoding="utf-8") as fh:
            for row in test_result_rows(results, args.run_id, args.station):
                fh.write(json.dumps(row, sort_keys=True) + "\n")
    return 0 if verdict == "GREEN" else 1


if __name__ == "__main__":
    sys.exit(main())
