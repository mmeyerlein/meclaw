"""The night report as a watchdog (W11, R-AG-1): no poll, no cron.

Arming. After every `pass_ended` the events hook asks
`systemctl --user is-active pipe-night.timer`. A pending timer is kept (a
second run moves nothing); else a one-shot timer is armed::

    systemd-run --user --collect --unit pipe-night
        --on-calendar=<YYYY-MM-DD> 02:00:00        (02:00 after the run's local day)
        --timer-property=RemainAfterElapse=no      (unloaded once it fired)
        --setenv=MECLAW_PIPELINE_DB=<store>
        <python> <scripts/pipeline.py> night

A day without runs arms nothing. The calendar names one date, so the timer
fires once and is gone (`RemainAfterElapse=no`; with the default an elapsed
timer stays "active" and would block every later arming). The hook arms only
for the coordinator's store -- `~/.local/state/meclaw/pipeline/pipeline.db` of
the login user, whatever `$MECLAW_PIPELINE_DB` says, because tests point that
variable at temp stores -- unless `MECLAW_PIPELINE_NIGHT=1`;
`MECLAW_PIPELINE_NIGHT=0` disables it. The timer command is `pipeline night`
of the main tree when this core runs in a linked worktree that may be gone by
02:00 (`timer_script`). The timer starts cargo only through the local map
build below (`coverage build` on the lane of transport `local`), which runs
under the machine's cargo lock, niced, in a scope with memory and runtime caps.

Report. `pipeline night [--date D] [--out-root DIR]` covers the runs whose
local day lies after the day of the newest `night_report` and up to D (default:
yesterday, local). No `pass_ended` in that window -> no file, no journal row,
not even a rule pass. Else it runs `retro.evaluate`, writes `<date>.md` (at
most 60 lines, English) to `plans/<wave>/nacht/` of this repo (wave = `wave` of
the newest workpackage doc), without a wave next to the store (`nacht/`), and
journals `night_report {date, path, runs, findings}`. Contents: one row per
day (runs, lane minutes, red reasons classified by `RED_REASONS`), open
findings (`retro.open_findings`), top 5 stations by lane seconds, cache quota
per mode, and `retro.proposal_lines` -- rule output, never model text, sorted.
The report is a file and a journal row plus one stdout line for the systemd
journal; it sends nothing to anybody. A Grafana annotation follows when
`MECLAW_GRAFANA_URL` and `GRAFANA_ADMIN_PASS` are in the environment (as for
`grafana_push.py`); any failure there is ignored.

Coverage, on demand (OR-W1-P-22, owner ruling R-W1-5). A map is due only
when a Rust path (`*.rs`, `Cargo.toml`, `Cargo.lock`) moved on master since the
rev of the newest `coverage_built` -- the last GREEN map (`coverage_due`); with
none journaled it is due. Then the night first tries `coverage.carry` (GH #1461): when the diff from the newest clean
GREEN map to master selects no test, that map is carried to master without a
run, lane or no lane, and the report says so. Nothing is due while master's
tip already has a GREEN map (`green_on_master`, GH #1554), whatever merged
since the newest `coverage_built`; and a build never replaces a GREEN map of
the same rev with a red one (`coverage.keeps_green`). Not carried, the report names
why, and if W6 (`scripts/pipeline/coverage.py`) exists, the night runs
`pipeline coverage build --lane <lane> --rev master` before the report and
writes its outcome (built, skipped, failed with exit and reason, review Z-I gap
I2). The lane (d59-2 V6, #1487): a build lane that is on (a `runners` row whose
state is set and not `off`, not the owner's machine) first -- the owner's
machine stays free at night while lanes run --, else the lane of transport
`local` in the host file (`local_lane`; the machine the night runs on is always
on). A build lane the store calls on that ends in exit 3 (not up) hands over to
the local lane in the same night, and the line names both. The lane is free
(`lane_name`: no live lease, no live pass) and the build takes it by lease. A
local build reports
place and minutes from its map (`built on lane L (local, n min, lock-wait m
min)`); its exit 3 is the cargo lock still held after the wait cap, reported
`skipped, cargo lock busy`, and the report follows -- the unit `pipe-night` has
no runtime end, and while it runs every new `arm` fails. With no free lane it
says so in one line (`skipped, no free lane ...`) -- no finding; the
narrowing plans wider without a map. It never powers a lane. A build with red
tests (exit `coverage.RED_EXIT`, welle-tb S1 C-Beleg) is reported `RED on lane X` with the
names and is a `process_finding rule=coverage_red` -- the build journals it; when the
night's store has none open, the night journals it itself. Red is never swallowed.
The outcome also names how many browser locks the installed map measured
(`browser_cover.night_line`, S1b point 4); an unmeasured lock is no red -- the
integration rule runs it (`browser_plan`).

The rules `coverage_stale` and `coverage_skipped_no_lane` are retired
(OR-W1-P-22): an open finding of either is resolved by the night with that
note; a `coverage_red` names red tests and stays open.
"""

import argparse
import json
import os
import pathlib
import pwd
import re
import subprocess
import sys
from datetime import date as _date
from datetime import datetime, timedelta, timezone

from . import events as _events
from . import retro
from . import browser_cover
from .coverage import RED_EXIT as COVERAGE_RED_EXIT
from . import store as _store

REPO = pathlib.Path(__file__).resolve().parents[2]
UNIT = "pipe-night"
TIMER = UNIT + ".timer"
ENV_NIGHT = "MECLAW_PIPELINE_NIGHT"
MAX_LINES = 60
DAY_ROWS = 7          # newest days shown one per row; older ones fold into one row
FINDING_ROWS = 10
PROPOSAL_ROWS = 10
TOP_STATIONS = 5
LOST_AFTER_H = 6      # a planned run without `pass_ended` older than this is lost
RED_VERDICTS = ("RED", "ABORTED")
WAVE_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
COVERAGE_RED_RULE = "coverage_red"

# The hook's runner; tests replace it with a fake.
RUNNER = subprocess.run

# Red reasons, first match wins. A red run is a `pass_ended` with verdict RED
# or ABORTED; a lost run (planned, never ended) is always `foreign`.
#
#   class    rule
#   hygiene  the pass or a station is ABORTED (or carries an abort reason), a
#            `watchdog_fired` belongs to the run, or a `hygiene_checked` of the
#            run has verdict ABORTED -- the lane, not the code, stopped it
#   foreign  a red station exited 255 (ssh) or names a lane/ssh/lost reason,
#            or the run is lost -- the code was never judged
#   flake    every red station is either isolated as FLAKY (`flake_isolated`)
#            or all its failed test names stand in `flakes`
#   defect   everything else: the code is red
RED_REASONS = (
    ("hygiene", "aborted, watchdog_fired or hygiene_checked verdict ABORTED"),
    ("foreign", "red station exit 255 / lane, ssh or lost reason, lost run or store record"),
    ("flake", "every red station isolated FLAKY or its failed tests in flakes"),
    ("defect", "otherwise"),
)
CLASSES = tuple(c for c, _ in RED_REASONS)
FOREIGN_REASON = re.compile(r"^(lane|ssh|lost)")


# --- arming -----------------------------------------------------------------

def home_store():
    """The coordinator's store of the login user (not `$HOME`, not the env)."""
    home = pathlib.Path(pwd.getpwuid(os.getuid()).pw_dir)
    return home / ".local/state/meclaw/pipeline/pipeline.db"


def db_path(db):
    """The file behind a connection, or None (in-memory)."""
    for row in db.execute("PRAGMA database_list"):
        if row[1] == "main" and row[2]:
            return pathlib.Path(row[2])
    return None


def _same(a, b):
    try:
        return pathlib.Path(a).resolve() == pathlib.Path(b).resolve()
    except OSError:
        return False


def next_0200(now_local):
    """02:00 on the local day after `now_local` (a run at 01:00 still waits a day)."""
    day = now_local.date() + timedelta(days=1)
    return f"{day.isoformat()} 02:00:00"


def timer_script(repo=REPO):
    """`scripts/pipeline.py` of the main tree when `repo` is a linked worktree whose
    main tree has the night command; else the one of `repo`."""
    own = repo / "scripts" / "pipeline.py"
    git = repo / ".git"
    try:
        if git.is_file():
            text = git.read_text().strip()
            if text.startswith("gitdir:"):
                gitdir = pathlib.Path(text.split(":", 1)[1].strip())
                if not gitdir.is_absolute():
                    gitdir = (repo / gitdir).resolve()
                if gitdir.parent.name == "worktrees":
                    main = gitdir.parent.parent.parent
                    if (main / "scripts" / "pipeline" / "night.py").is_file():
                        return main / "scripts" / "pipeline.py"
    except OSError:
        pass
    return own


def _python(*args):
    """The kit's one Python (`lane.PYTHON`, re-check tv-bn M7m M2): the timer
    unit and the coverage build reach the narrow point."""
    from . import lane
    return lane.python_argv(*args)


def timer_argv(when, path, script=None):
    return ["systemd-run", "--user", "--collect", "--unit", UNIT,
            f"--on-calendar={when}", "--timer-property=RemainAfterElapse=no",
            f"--setenv=MECLAW_PIPELINE_DB={path}",
            "--description=meclaw pipeline night report",
            *_python(script or timer_script(), "night")]


def _now(now):
    if now is None:
        return datetime.now(timezone.utc)
    if isinstance(now, str):
        return _store.parse_at(now)
    return now if now.tzinfo else now.astimezone()


def arm(db, now=None, runner=subprocess.run, store_path=None):
    """Arm the one-shot night timer; `armed|kept|skipped|disabled|failed`."""
    mode = os.environ.get(ENV_NIGHT, "").strip()
    if mode == "0":
        return "disabled"
    path = pathlib.Path(store_path) if store_path else db_path(db)
    if path is None or (mode != "1" and not _same(path, home_store())):
        return "skipped"
    try:
        res = runner(["systemctl", "--user", "is-active", TIMER],
                     capture_output=True, text=True, check=False, timeout=10)
        if res.returncode == 0 and (res.stdout or "").strip() == "active":
            return "kept"
        when = next_0200(_now(now).astimezone())
        res = runner(timer_argv(when, path), capture_output=True, text=True,
                     check=False, timeout=30)
        return "armed" if res.returncode == 0 else "failed"
    except Exception:  # noqa: BLE001 -- arming never fails a run
        return "failed"


def hook(db, row):
    """events.HOOKS entry: a `pass_ended` arms the night timer; never raises.

    The time is the wall clock, not the row's `at`: a backfilled run of last
    month must not name a calendar day that has passed (it would never fire)."""
    if row.get("event") != "pass_ended":
        return
    try:
        arm(db, runner=RUNNER)
    except Exception:  # noqa: BLE001
        pass


def install():
    if hook not in _events.HOOKS:
        _events.HOOKS.append(hook)


# --- journal reads ------------------------------------------------------------

def _rows(db, sql, args=()):
    out = []
    for r in db.execute(sql, args):
        row = dict(r)
        row["data"] = json.loads(row["data"]) if row.get("data") else {}
        out.append(row)
    return out


def _local_day(at):
    return _store.parse_at(at).astimezone().date()


def last_report_day(db):
    row = db.execute("SELECT data FROM journal WHERE event='night_report'"
                     " ORDER BY seq DESC LIMIT 1").fetchone()
    if not row or not row[0]:
        return None
    try:
        return _date.fromisoformat(json.loads(row[0])["date"])
    except (KeyError, ValueError):
        return None


def window(db, day, now):
    """`(ended, lost)`: `pass_ended` rows and lost runs `{run, at}` with a local day
    after the last report's day and up to `day`. A pass the store lost a record
    of reads ABORTED whatever its stream said (re-check tb-s3-store2 m-n2)."""
    since = last_report_day(db)

    def inside(at):
        d = _local_day(at)
        return d <= day and (since is None or d > since)

    ended = [r for r in _rows(db, "SELECT seq, at, run, data FROM journal"
                                  " WHERE event='pass_ended' ORDER BY seq") if inside(r["at"])]
    gone = _events.store_lost_runs(db, [r["run"] for r in ended])
    ended = [dict(r, data=dict(r["data"], verdict="ABORTED")) if r["run"] in gone else r
             for r in ended]
    done = {r[0] for r in db.execute("SELECT DISTINCT run FROM journal WHERE event='pass_ended'")}
    cutoff = now - timedelta(hours=LOST_AFTER_H)
    lost = [{"run": r["run"], "at": r["at"]} for r in _rows(
        db, "SELECT seq, at, run, data FROM journal WHERE event='pass_planned' ORDER BY seq")
        if r["run"] not in done and inside(r["at"]) and _store.parse_at(r["at"]) < cutoff]
    return ended, lost


def _flake_tests(db):
    """The register keys the flakes table counts as flaky -- Q15's set
    (`retro.flake_share`). Rows exist for every test ever red, so a row alone
    is no flake (re-check tb-s3-store2 m-3, night side)."""
    return {r[0] for r in db.execute("SELECT test FROM flakes WHERE flaky > 0")}


def classify(db, runs):
    """`{run: class}` for red runs by `RED_REASONS` (journal and `flakes` only)."""
    known = _flake_tests(db)
    gone = _events.store_lost_runs(db, runs)
    out = {}
    for run in runs:
        if run in gone:  # the store, not the code (re-check tb-s3-store2 m-n2)
            out[run] = "foreign"
            continue
        rows = _events.read_run(db, run)
        ended = [r for r in rows if r["event"] == "pass_ended"]
        verdict = ended[-1]["data"].get("verdict") if ended else None
        last = {}
        for r in rows:
            if r["event"] == "station_ended":
                last[r["data"].get("station")] = r["data"]
        reds = [d for d in last.values() if d.get("verdict") in RED_VERDICTS]
        aborted = verdict == "ABORTED" or any(
            d.get("verdict") == "ABORTED" or d.get("reason") in _store.ABORT_REASONS
            for d in last.values())
        hygiene = aborted or any(
            r["event"] == "watchdog_fired"
            or (r["event"] == "hygiene_checked" and r["data"].get("verdict") == "ABORTED")
            for r in rows)
        if hygiene:
            out[run] = "hygiene"
            continue
        if not ended or any(d.get("exit") == 255 or FOREIGN_REASON.match(str(d.get("reason") or ""))
                            for d in reds):
            out[run] = "foreign"
            continue
        isolated = {(r["data"].get("station")) for r in rows
                    if r["event"] == "flake_isolated" and r["data"].get("verdict") == "FLAKY"}
        # Each failed test as the register keys it may stand under, by Q15's
        # rule (`retro._flake_keys` over `flakes.test_key`): raw names missed
        # every nextest flake (`d` against `c::d`) and every legacy scenario
        # line (re-check tb-s3-store2 m-3, night side).
        failed = {}
        for r in rows:
            if r["event"] == "test_result" and r["data"].get("verdict") == "RED":
                failed.setdefault(r["data"].get("station"), []).extend(
                    retro._flake_keys(r["data"]))

        def flaky(d):
            name = d.get("station")
            if name in isolated:
                return True
            keys = [(n,) for n in d.get("failed_names") or []] + failed.get(name, [])
            return bool(keys) and all(known.intersection(k) for k in keys)

        out[run] = "flake" if reds and all(flaky(d) for d in reds) else "defect"
    return out


def _station_stats(db, runs):
    """`(lane seconds by station, cache counts by mode)` over the runs."""
    lane, cache = {}, {}
    for run in runs:
        mode = "unknown"
        for r in _events.read_run(db, run):
            if r["event"] == "pass_planned":
                mode = r["data"].get("mode") or "unknown"
            elif r["event"] == "station_ended":
                d = r["data"]
                name = d.get("station") or "?"
                n, secs = lane.get(name, (0, 0.0))
                lane[name] = (n + 1, secs + float(d.get("secs") or 0))
                if d.get("verdict") in ("GREEN", "RED", "CACHED", "FLAKY", "ABORTED"):
                    hit, total = cache.get(mode, (0, 0))
                    cache[mode] = (hit + (d.get("verdict") == "CACHED"), total + 1)
    return lane, cache


# --- coverage -----------------------------------------------------------------

def coverage_cli():
    """`scripts/pipeline.py` when W6's `coverage.py` exists next to this module."""
    if (pathlib.Path(__file__).resolve().parent / "coverage.py").is_file():
        return REPO / "scripts" / "pipeline.py"
    return None


def lane_name(db, now=None):
    """The build lane the night's coverage build goes to first.

    With an armed pool (`token init --lanes`, d82 vollauf #1688, OR-W3-46) only
    a pool lane, and only while no wave runs or waits (`pool_lane`): 26.11.
    the map built on build03, idle but outside the pool, beside a measurement.
    Unarmed, the first runner that is on (state set and not `off`) and free,
    by name -- never the owner's machine (transport `local`, class `egon`):
    that one is `local_lane`, where `coverage build` runs under the machine's
    cargo lock only when no build lane is on or the one that is on is not up
    (exit 3, `build_on_a_lane`; R-59-2, d59-2 V6). Free (d54s lanekit, Nr. 59):
    no unexpired `lane:<x>` lease and no live pass there -- 21.11. the night
    built on build01 beside a soul2me gate and both went red. The build itself
    then takes the lane by lease."""
    from . import schedule as _schedule
    at = _now(now)
    pool = _pool(db)
    if pool is not None:
        lane, _why = pool_lane(db, COVERAGE_HOLDER, at, take=False)
        return lane
    stamp = at.strftime("%Y-%m-%dT%H:%M:%SZ")
    busy = {r["lane"] for r in _schedule._live_runs(db, at.timestamp())}
    for (name,) in db.execute("SELECT name FROM runners WHERE state IS NOT NULL AND state != ''"
                              " AND state != 'off' AND transport IS NOT 'local'"
                              " AND class IS NOT 'egon' ORDER BY name").fetchall():
        lease = _store.lease_who(db, "lane:%s" % name)
        if name in busy or (lease and not _store._expired(lease, stamp)):
            continue
        return name
    return None


# --- the pool and the night's full pass (d82 vollauf, #1688) ----------------------

# The night's lease holders: `<wave>/<strand>` of the program class (no merge, no
# release path -- `schedule._release_class`), so a wave's waiter is ahead of it.
NIGHT_WAVE = "nacht"
# The coverage build's POOL holder. Its lane lease outside the pool is
# `schedule.COVERAGE_HOLDER` ("night/coverage"), on purpose another name: the
# pool's reconcile keeps every live row of that holder (w3 labcpu fix 2), so one
# name kept the released pool lease until its TTL (D82 close #1712, tried).
COVERAGE_HOLDER = NIGHT_WAVE + "/coverage"
FULL_STRAND = "vollauf-%s"
# The repositories of the full pass: the core here, the satellites below `~`
# (the paths `candidate.SET_REPOS` names); `(word, path)`, path None = REPO.
FULL_REPOS = (("meclaw", None), ("soul2me", "projeks/soul2me"), ("orga", "projeks/orga-hive"))
TIP_BRANCHES = ("master", "main")
# The satellites' full switch (d82 satkit #1695, `register.FULL_ENV`): every lab
# directory, no selection, no store.
SATELLITE_FULL_ENV = "MECLAW_SATELLITE_FULL"
CACHE_ENV = "MECLAW_GATE_CACHE"
# d82 L4 (delta-w3 § 5): the core's night pass runs the release gate's station set,
# export tree included, so no station runs for the first time in a cut. It is a
# gate pass only: no release.py, no tag, no push; its holder `nacht/vollauf-*` is
# no release class (`schedule._release_class`), so it still yields to every wave.
NIGHT_CORE_MODE = "release"
# The lease of one night pass: the full suite's hours plus room (a held lease is
# never reclaimed idle; its TTL frees it when the night dies).
FULL_LEASE_MIN = 240
# the outer deadline of one full pass: past its lease the gate gets SIGTERM (its
# #1710 way stops the scope on the lane and frees the lease), SIGKILL only after
# the grace; the night says so (D82 close #1712; before, a hung pass held the night)
FULL_PASS_TIMEOUT_S = (FULL_LEASE_MIN + 30) * 60
FULL_PASS_GRACE_S = 300
# coreutils timeout: its exit when the deadline struck
TIMEOUT_EXIT = 124


def _pool(db):
    """The armed pool with lanes (`schedule._load`), else None."""
    from . import schedule as _schedule
    try:
        st = _schedule._load(db)
    except Exception:  # noqa: BLE001 -- an unreadable pool is no pool; the old way stays
        return None
    return st if st and st.get("lanes") else None


def pool_lane(db, holder, now=None, take=True, ttl=None):
    """`(lane, why)`: the pool lane the night's `holder` gets -- by lease when
    `take`, never with a queue place (`queue=False`) -- or `(None, why)`.
    The night yields to every run of a wave: a waiter in the queue or a live
    pass on any lane, and it takes no lane another holder has. Unarmed:
    `(None, "no armed pool")`."""
    from . import schedule as _schedule
    st = _pool(db)
    if st is None:
        return None, "no armed pool"
    at = _now(now)
    waiting = [w["strand"] for w in st.get("waiting") or [] if w.get("strand") != holder]
    if waiting:
        return None, "yields to the wave: %s waits for a lane" % ", ".join(waiting)
    live = _schedule._live_runs(db, at.timestamp())
    if live:
        return None, "yields to the wave: run %s of %s on lane %s" % (
            live[0]["run"], live[0]["key"], live[0]["lane"])
    mine = [h for h in st.get("holders") or [] if h.get("strand") == holder and h.get("lane")]
    if mine:
        return mine[0]["lane"], ""
    held = {h.get("lane") for h in st.get("holders") or []}
    if not any(n not in held for n in st["lanes"]):
        return None, "no free pool lane (%s held)" % " ".join(st["lanes"])
    if not take:
        return next(n for n in st["lanes"] if n not in held), ""
    res = _schedule.lease_take(db, holder, ttl=ttl, queue=False, now=at.timestamp())
    if res.code != 0 or not res.lane:
        return None, "no pool lane by lease (exit %s): %s" % (
            res.code, ((res.err or res.out or "").strip().splitlines() or [""])[-1])
    return res.lane, ""


def pool_release(db, holder):
    """Give the night's lease back; a refusal is a line, the TTL frees it."""
    from . import schedule as _schedule
    try:
        res = _schedule.lease_release(db, holder)
    except Exception as exc:  # noqa: BLE001 -- the lease's TTL frees it
        return "lease of %s not released: %s" % (holder, exc)
    return "" if res.code == 0 else "lease of %s not released (exit %s), its TTL frees it" % (
        holder, res.code)


def full_repos(home=None):
    """`[(word, path)]` of `FULL_REPOS`: the core's tree, the satellites below home."""
    base = pathlib.Path(home or pwd.getpwuid(os.getuid()).pw_dir)
    return [(w, str(REPO) if p is None else str(base / p)) for w, p in FULL_REPOS]


def _git_out(runner, path, *args):
    try:
        res = runner(["git", "-C", path, *args], capture_output=True, text=True,
                     check=False, timeout=30)
    except Exception:  # noqa: BLE001 -- an unreadable tree plans nothing
        return None
    out = (res.stdout or "").strip()
    return out if res.returncode == 0 and out else None


def repo_tip(runner, path):
    """`(branch, sha, head)`: master, else main, of the tree `path` and its HEAD."""
    for branch in TIP_BRANCHES:
        sha = _git_out(runner, path, "rev-parse", "--verify", "-q", "refs/heads/%s" % branch)
        if sha:
            return branch, sha, _git_out(runner, path, "rev-parse", "HEAD")
    return None, None, None


def last_green_full(db, repo):
    """The rev of the newest GREEN full pass of `repo`: a `pass_planned` in
    mode release or integration with the cache off and `full_pass` set
    (`gate --full --cache off`) whose `pass_ended` is GREEN; else None."""
    green = {r[0] for r in db.execute(
        "SELECT run FROM journal WHERE event='pass_ended'"
        " AND json_extract(data, '$.verdict') = 'GREEN'")}
    for run, data in db.execute("SELECT run, data FROM journal WHERE event='pass_planned'"
                                " ORDER BY seq DESC"):
        d = json.loads(data or "{}")
        if (d.get("repo") or "meclaw") != repo or run not in green:
            continue
        # D82 close (#1712): a `strand.sh gate --full` (strand mode) plans the
        # strand's selection -- only the night's own modes run the full suite
        if d.get("cache") == "off" and d.get("full_pass") \
                and d.get("mode") in (NIGHT_CORE_MODE, "integration"):
            return d.get("rev")
    return None


def full_pass_argv(word, path, lane=None):
    """`(argv, env)` of the night's full pass of `word` at `path`: `--full` (no
    narrowing, no equality rule), `--cache off` (nothing from the stations cache).
    The core plans the release gate's stations (`NIGHT_CORE_MODE`), a satellite an
    integration with its full switch (every lab directory)."""
    mode = NIGHT_CORE_MODE if word == "meclaw" else "integration"
    argv = _python(REPO / "scripts" / "pipeline.py", "gate", mode, "--full",
                   "--cache", "off", "--repo", path, "--wave", NIGHT_WAVE,
                   "--strand", FULL_STRAND % word, "--any-lane")
    if lane:
        argv += ["--host", lane]
    env = {CACHE_ENV: "off"}
    if word != "meclaw":
        env[SATELLITE_FULL_ENV] = "1"
    return argv, env


def plan_full_passes(db, runner, repos=None):
    """`(plans, lines)`: one full pass per repository whose master or main moved
    since its last GREEN full pass (`last_green_full`); a tree not checked out
    on that tip is not planned from (the gate plans the tree). `plans` rows:
    `{repo, path, branch, rev, since, argv, env, holder}`."""
    from . import schedule as _schedule
    plans, lines = [], []
    for word, path in (full_repos() if repos is None else repos):
        branch, sha, head = repo_tip(runner, path)
        if not sha:
            lines.append("full pass %s: no master or main at %s" % (word, path))
            continue
        since = last_green_full(db, word)
        if since == sha:
            lines.append("full pass %s: not moved since GREEN full pass %s" % (word, sha[:9]))
            continue
        if head != sha:
            lines.append("full pass %s: tree %s not on %s %s" % (word, path, branch, sha[:9]))
            continue
        argv, env = full_pass_argv(word, path)
        holder = _schedule.repo_key(word, "%s/%s" % (NIGHT_WAVE, FULL_STRAND % word))
        plans.append({"repo": word, "path": path, "branch": branch, "rev": sha,
                      "since": since, "argv": argv, "env": env, "holder": holder})
    return plans, lines


def run_full_passes(db, runner, repos=None):
    """Run the planned full passes, each on a pool lane the night takes by lease
    (`pool_lane`) and gives back after; a night that has to yield runs none.
    Unarmed, the gate's own admission books the lane. The report lines."""
    plans, lines = plan_full_passes(db, runner, repos)
    armed = _pool(db) is not None
    for p in plans:
        argv = list(p["argv"])
        if armed:
            lane, why = pool_lane(db, p["holder"], ttl=FULL_LEASE_MIN)
            if lane is None:
                lines.append("full pass %s %s: skipped, %s" % (p["repo"], p["rev"][:9], why))
                continue
            argv += ["--host", lane]
        env = dict(os.environ, **p["env"])
        seq = _journal_seq(db)
        # D82 close review (Minor): `run(timeout=)` alone sent SIGKILL -- the
        # driver's SIGTERM way never ran, the pass on the lane went on
        argv = ["timeout", "--signal=TERM", "--kill-after=%d" % FULL_PASS_GRACE_S,
                str(FULL_PASS_TIMEOUT_S)] + argv
        try:
            res = runner(argv, capture_output=True, text=True, check=False, env=env,
                         timeout=FULL_PASS_TIMEOUT_S + FULL_PASS_GRACE_S + 60)
            rc = res.returncode
            if rc == TIMEOUT_EXIT:
                rc = "timed out after %d min" % (FULL_PASS_TIMEOUT_S // 60)
        except subprocess.TimeoutExpired:
            rc = "timed out after %d min" % (FULL_PASS_TIMEOUT_S // 60)
        except Exception as exc:  # noqa: BLE001 -- a broken start is said, never swallowed
            rc = "not started: %s" % exc
        verdict = {0: "GREEN", 1: "RED", 2: "ABORTED", 3: "queued"}.get(
            rc, rc if isinstance(rc, str) and rc.startswith("timed out") else "exit %s" % rc)
        run = _full_pass_run(db, seq, p["repo"])
        line = "full pass %s %s (%s): %s" % (p["repo"], p["rev"][:9], p["branch"], verdict)
        line += " (run %s)" % run if run else ""
        if armed:
            line += " on lane %s" % argv[argv.index("--host") + 1]
            note = pool_release(db, p["holder"])
            line += "; %s" % note if note else ""
        note = mark_wave(db, p["repo"], verdict, p["rev"], run=run)
        lines.append(line + ("; %s" % note if note else ""))
    return lines


def _full_pass_run(db, seq, repo):
    """The run id of the full pass of `repo` the gate planned after journal row
    `seq` (D82 close #1712: `capture_output` hid it, the mark said run=None)."""
    for run, data in db.execute("SELECT run, data FROM journal WHERE event='pass_planned'"
                                " AND seq > ? ORDER BY seq DESC", (seq or 0,)):
        if (json.loads(data or "{}").get("repo") or "meclaw") == repo:
            return run
    return None


# The `why` of the mark a red night full pass sets on the open wave (OR-d82.rahmen.3).
NIGHT_MARK = "night full pass"


def _night_marks_only(db, wave):
    """Are the marks of `wave` since its last integration clear all the night's
    (and at least one)? A mark the wave set itself is never the night's to clear."""
    from . import full_pass
    found = False
    for event, data in db.execute(
            "SELECT event, data FROM journal WHERE event IN (?, ?) ORDER BY seq DESC",
            (full_pass.MARKED, full_pass.CLEARED)):
        data = json.loads(data or "{}")
        if full_pass.wave_key(data.get("wave")) != wave:
            continue
        if event == full_pass.CLEARED:
            if data.get("scope") == full_pass.INTEGRATION:
                break
            continue
        if not str(data.get("why") or "").startswith(NIGHT_MARK):
            return False
        found = True
    return found


def mark_wave(db, repo, verdict, rev, run=None):
    """After the night's full pass of `repo`: a RED one marks every open wave
    (`open_waves`, never the night's own) through `full_pass.mark` -- scope
    integration, so every next pass of the wave plans full until a full suite is
    GREEN; a GREEN one clears the night's mark of each (`full_pass.clear`, a new
    journal row). A satellite's night pass sets and clears no mark
    (`gate._full_pass_after`); its next pass reads the mark of its wave
    (`gate._satellite_mark`, d82 vollauf).
    The note for the report line, or ""."""
    from . import full_pass
    if verdict not in ("RED", "GREEN"):
        return ""
    if repo != "meclaw":
        return "no wave mark: a satellite pass sets none" if verdict == "RED" else ""
    waves, why = open_waves()
    if not waves:
        return ("no open wave to mark%s" % (" (%s)" % why if why else "")) if verdict == "RED" else ""
    if verdict == "RED":
        for wave in waves:
            full_pass.mark(db, wave, "%s RED on %s %s" % (NIGHT_MARK, repo, rev[:9]), run,
                           full_pass.INTEGRATION)
        return "marks wave(s) %s: their next pass plans full" % ", ".join(waves)
    cleared = [w for w in waves if _night_marks_only(db, w)]
    for wave in cleared:
        full_pass.clear(db, wave, run, full_pass.INTEGRATION)
    return ("clears the night's full-pass mark of wave(s) %s" % ", ".join(cleared)) if cleared else ""


# The table of the open waves (OR-d82.rahmen.3): section Live of the tree the
# night runs in; `wave.live_running` is its one reader.
LIVE_README = REPO / "plans" / "README.md"


def open_waves():
    """`(waves, why)`: the short names of every wave section Live names as
    running, the night's own never; `why` says why there are none to read."""
    from . import full_pass
    from . import wave as _wave
    try:
        dirs = _wave.live_running(pathlib.Path(LIVE_README).read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        return [], "plans/README.md: %s" % exc
    keys = [full_pass.wave_key(d) for d in dirs]
    return list(dict.fromkeys(k for k in keys if k and k != NIGHT_WAVE)), ""


def local_lane(hosts=None):
    """The lane of the host file whose transport is `local` -- the machine the
    night runs on -- or None (d59-2 V6, #1487). The host file decides, not the
    `runners` table: that one may call the machine idle, yet it is always on."""
    from . import coverage as _coverage
    try:
        with open(hosts or _coverage.lanes_file(), encoding="utf-8") as fh:
            for line in fh:
                cols = line.split("#", 1)[0].split()
                if len(cols) > 1 and cols[1] == "local":
                    return cols[0]
    except OSError:
        pass
    return None


def binaries_changed(cov, metadata):
    """`(changed, gone, new)`: binaries of the map the tree lacks (a fold, a
    rename) and test harnesses of the tree the map lacks. Without a map or
    metadata nothing is claimed (review Z-I1: the W6 map went stale in silence).
    The map's `binaries_without_tests` are never new (d59-2 V8, #1487): the
    `*_measure` binaries run no test, stand in no map and made the night due
    every night; a map without the field claims as before."""
    if not cov or not isinstance(metadata, dict):
        return False, [], []
    from . import plan as _plan
    tree = {b for p in _plan._members(metadata) for b, _n in _plan._binaries(p)}
    mapped = {p.get("binary") for p in cov.get("parts") or []}
    gone = sorted(mapped - tree)
    idle = set(cov.get("binaries_without_tests") or ())
    new = sorted(b for b in tree - mapped - idle if "::" in b and "::bin/" not in b)
    return bool(gone or new), gone, new


def green_on_master():
    """True when master's tip already has a GREEN map (`coverage.verdict_of`, the
    reading of `wave close`). GH #1554: the night rebuilt such a tip because a
    `merge_done` was newer than the newest `coverage_built`; under load the rerun
    came out red and `wave close` refused a commit that was GREEN an hour before.
    master resolves with `coverage.resolve_rev`, the resolver the night's
    `coverage build --rev master` names its map with."""
    from . import coverage as _coverage
    head = _coverage.resolve_rev("master", str(REPO))
    if not head:
        return False
    cov, _why = _coverage.load_map(_coverage.map_path(head))
    return bool(cov) and cov.get("rev") == head and _coverage.verdict_of(cov) == "GREEN"


# what moves a coverage map: Rust sources and the cargo manifests (OR-W1-P-22)
RUST_SUFFIXES = (".rs",)
RUST_NAMES = ("Cargo.toml", "Cargo.lock")


def rust_paths(paths):
    """The paths of `paths` that move a coverage map: `*.rs`, `Cargo.toml`, `Cargo.lock`."""
    return [p for p in paths
            if p.endswith(RUST_SUFFIXES) or p.rsplit("/", 1)[-1] in RUST_NAMES]


def coverage_due(db, runner):
    """`(due, why)` (OR-W1-P-22, owner ruling R-W1-5): due only when a Rust path
    moved on master since the rev of the newest `coverage_built` -- the last
    GREEN map, the only kind that journals one. Without any it is due; a diff
    git cannot read (an unknown rev) is due too, it proves no standstill.
    Never while master's tip already has a GREEN map (GH #1554)."""
    if green_on_master():
        return False, "master has a GREEN map"
    built = db.execute("SELECT data FROM journal WHERE event='coverage_built'"
                       " ORDER BY seq DESC LIMIT 1").fetchone()
    rev = (json.loads(built[0]) if built and built[0] else {}).get("rev")
    if not rev:
        return True, "no GREEN map"
    try:
        res = runner(["git", "-C", str(REPO), "diff", "--name-only", rev, "master", "--"],
                     capture_output=True, text=True, check=False, timeout=30)
    except Exception as exc:  # noqa: BLE001 -- an unreadable diff proves nothing
        return True, "diff since GREEN map %s unreadable: %s" % (rev[:9], exc)
    if res.returncode != 0:
        return True, "diff since GREEN map %s unreadable (git exit %d)" % (rev[:9], res.returncode)
    moved = rust_paths((res.stdout or "").split())
    if not moved:
        return False, "no Rust path moved since GREEN map %s" % rev[:9]
    return True, "%d Rust path(s) moved since GREEN map %s" % (len(moved), rev[:9])


# --- report ---------------------------------------------------------------------

def wave_of(db):
    """`wave` of the newest workpackage doc when it is a plain directory name;
    the night's own passes (`NIGHT_WAVE`, d82 vollauf #1688) are no wave."""
    for (doc,) in db.execute("SELECT doc FROM items WHERE type='workpackage'"
                             " ORDER BY created_at DESC, rowid DESC"):
        try:
            wave = json.loads(doc).get("wave") if doc else None
        except (ValueError, AttributeError):
            wave = None
        if wave == NIGHT_WAVE:
            continue
        if isinstance(wave, str) and WAVE_RE.match(wave) and ".." not in wave:
            return wave
        return None
    return None


def report_dir(db, repo=REPO):
    """`plans/<wave>/nacht/` when that wave directory exists, else the one dated
    `plans/<wave>-*/` of the same wave, else the store's folder (GH #1372).

    The store keys a wave by its short name (`<wave>`), the plan directory is dated
    (`plans/<wave>-<date>`). Writing `plans/<wave>/` made an undated directory that
    the strand kit takes before the dated one (GH #1294) -- every gate receipt and
    report of a `<wave>/<S>` branch went there and the merge refused. A report
    never creates a wave directory."""
    wave = wave_of(db)
    if wave:
        plans = repo / "plans"
        if (plans / wave).is_dir():
            return plans / wave / "nacht"
        dated = sorted(d for d in plans.glob(wave + "-*") if d.is_dir())
        if len(dated) == 1:
            return dated[0] / "nacht"
    path = db_path(db)
    return (path.parent if path else _store.default_path().parent) / "nacht"


def _fmt(value):
    if isinstance(value, float):
        return f"{value:g}"
    return str(value)


def render(day, since, ended, lost, classes, findings, proposals, lane, cache, coverage, wave,
           fulls=()):
    days = {}
    for r in ended:
        d = _local_day(r["at"])
        row = days.setdefault(d, {"runs": 0, "green": 0, "red": 0, "lane_s": 0.0, "lost": 0,
                                  **{c: 0 for c in CLASSES}})
        v = r["data"].get("verdict")
        row["runs"] += 1
        row["green"] += v == "GREEN"
        row["red"] += v in RED_VERDICTS
        row["lane_s"] += float(r["data"].get("lane_seconds") or 0)
        if r["run"] in classes:
            row[classes[r["run"]]] += 1
    for r in lost:
        d = _local_day(r["at"])
        row = days.setdefault(d, {"runs": 0, "green": 0, "red": 0, "lane_s": 0.0, "lost": 0,
                                  **{c: 0 for c in CLASSES}})
        row["lost"] += 1
        row["foreign"] += 1
    order = sorted(days)
    shown, older = order[-DAY_ROWS:], order[:-DAY_ROWS]
    red_total = sum(days[d]["red"] for d in order)
    out = [f"# Night report {day.isoformat()}", "",
           f"window: {order[0].isoformat()} .. {day.isoformat()}"
           f" (after the report of {since.isoformat() if since else 'never'});"
           f" runs {len(ended)}, red {red_total}, lost {len(lost)}; wave {wave or 'none'}",
           "", "## Days", "",
           "| date | runs | green | red | lane min | defect | flake | hygiene | foreign | lost |",
           "|---|---|---|---|---|---|---|---|---|---|"]

    def cells(label, rows):
        tot = {k: sum(r[k] for r in rows) for k in rows[0]}
        return (f"| {label} | {tot['runs']} | {tot['green']} | {tot['red']} |"
                f" {tot['lane_s'] / 60:.1f} | {tot['defect']} | {tot['flake']} |"
                f" {tot['hygiene']} | {tot['foreign']} | {tot['lost']} |")

    if older:
        out.append(cells(f"older ({len(older)} days)", [days[d] for d in older]))
    for d in shown:
        out.append(cells(d.isoformat(), [days[d]]))
    out += ["", f"## Open findings ({len(findings)})", ""]
    for f in findings[:FINDING_ROWS]:
        out.append(f"- #{f.get('seq')} {f.get('rule')} {f.get('subject')}:"
                   f" {_fmt(f.get('value'))} vs {_fmt(f.get('threshold'))} since {f.get('since')}")
    if len(findings) > FINDING_ROWS:
        out.append(f"- ... {len(findings) - FINDING_ROWS} more (pipeline finding list)")
    if not findings:
        out.append("- none")
    out += ["", f"## Top {TOP_STATIONS} stations by lane seconds", "",
            "| station | runs | lane s |", "|---|---|---|"]
    top = sorted(lane.items(), key=lambda kv: (-kv[1][1], kv[0]))[:TOP_STATIONS]
    out += [f"| {name} | {n} | {secs:.0f} |" for name, (n, secs) in top] or ["| none | 0 | 0 |"]
    out += ["", "## Cache quota", ""]
    for mode in sorted(cache):
        hit, total = cache[mode]
        out.append(f"- {mode}: {hit}/{total} ({100.0 * hit / total if total else 0:.1f} %)")
    if not cache:
        out.append("- no stations")
    out += ["", "## Proposals", ""]
    out += ["- " + p for p in proposals[:PROPOSAL_ROWS]]
    if len(proposals) > PROPOSAL_ROWS:
        out.append(f"- ... {len(proposals) - PROPOSAL_ROWS} more proposals")
    if not proposals:
        out.append("- none")
    out += ["", f"coverage: {coverage}"] + list(fulls)
    if len(out) > MAX_LINES:
        out = out[:MAX_LINES - 1] + ["(truncated)"]
    return out


def annotate(day, path, runs, findings):
    """A Grafana annotation of the report; `posted|skipped|failed`, never raises."""
    base = os.environ.get("MECLAW_GRAFANA_URL", "").strip()
    password = os.environ.get("GRAFANA_ADMIN_PASS", "")
    if not base or not password:
        return "skipped"
    try:
        from . import grafana_push
        api = grafana_push.Grafana(base, os.environ.get("GRAFANA_ADMIN_USER") or "admin",
                                   password)
        status, _ = api.call("POST", "/api/annotations", {
            "dashboardUID": "dev-tempo", "tags": ["night_report"],
            "time": int(datetime.now(timezone.utc).timestamp() * 1000),
            "text": f"night report {day}: runs {runs}, open findings {findings} ({path})"})
        return "posted" if 200 <= status < 300 else "failed"
    except Exception:  # noqa: BLE001
        return "failed"


def report(db, now=None, out_root=None, runner=subprocess.run, date=None, repos=None):
    """Write the night report of `date` (default yesterday, local); its path or None.
    After the map, the full passes of the moved repositories (`run_full_passes`,
    `repos` default `full_repos`); each one is a line of the report."""
    now_dt = _now(now)
    day = (_date.fromisoformat(date) if isinstance(date, str)
           else date or (now_dt.astimezone() - timedelta(days=1)).date())
    since = last_report_day(db)
    ended, lost = window(db, day, now_dt)
    if not ended:
        return None
    at = now_dt.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    try:
        retro.evaluate(db, now=now_dt)
    except Exception:  # noqa: BLE001 -- a broken rule never stops the report
        pass
    red = [r["run"] for r in ended if r["data"].get("verdict") in RED_VERDICTS]
    classes = classify(db, red)
    due, why = coverage_due(db, runner)
    # GH #1461: a due map is carried first; only a diff that selects tests books a lane
    coverage, not_carried = carry_coverage(db) if due else ("not due (%s)" % why, None)
    if coverage is None and coverage_cli() and (_pool(db) is not None or lane_name(db)
                                                or local_lane()):
        coverage = build_on_a_lane(db, coverage_cli(), runner)
    elif coverage is None:
        # OR-W1-P-22: no free lane is one line, never a finding
        coverage = "skipped, " + ("no free lane (no build lane free and no local lane in the"
                                  " host file)" if coverage_cli() else "W6 coverage.py missing")
    _resolve_retired(db)
    if not_carried:
        coverage += " (not carried: %s)" % not_carried
    findings = sorted(_safe(retro.open_findings, db), key=lambda f: (f.get("seq") or 0))
    proposals = sorted(_safe(retro.proposal_lines, findings))
    lane, cache = _station_stats(db, [r["run"] for r in ended])
    target = pathlib.Path(out_root) if out_root else report_dir(db)
    wave = wave_of(db)
    target.mkdir(parents=True, exist_ok=True)
    path = target / f"{day.isoformat()}.md"
    # D82 close (#1712): the report stands before the full passes (hours) and
    # is written again with their lines -- a dead unit still leaves one
    path.write_text("\n".join(render(day, since, ended, lost, classes, findings, proposals,
                                     lane, cache, coverage, wave,
                                     ["full passes: running after this report"])) + "\n")
    try:
        fulls = run_full_passes(db, runner, repos)
    except Exception as exc:  # noqa: BLE001 -- a broken full pass never stops the report
        fulls = ["full pass: failed: %s" % exc]
    lines = render(day, since, ended, lost, classes, findings, proposals, lane, cache,
                   coverage, wave, fulls)
    path.write_text("\n".join(lines) + "\n")
    counts = {c: sum(1 for v in classes.values() if v == c) for c in CLASSES}
    counts["foreign"] += len(lost)
    _events.emit(db, "night_report", "status",
                 {"date": day.isoformat(), "path": str(path), "runs": len(ended),
                  "findings": len(findings), "red": counts, "lost": len(lost)}, at=at)
    annotate(day.isoformat(), path, len(ended), len(findings))
    return path


# OR-W1-P-22: the rules no longer evaluated; a coverage_red names red tests and stays open
RETIRED_RULES = ("coverage_stale", "coverage_skipped_no_lane")


def _resolve_retired(db):
    """Resolve the open `coverage_stale`/`coverage_skipped_no_lane` -- both rules
    are retired (OR-W1-P-22): a missing or old map blocks nothing."""
    for f in _safe(retro.open_findings, db):
        if f.get("rule") in RETIRED_RULES:
            try:
                retro.resolve(db, f["seq"], "rule retired (OR-W1-P-22)")
            except (ValueError, KeyError):
                pass


def carry_coverage(db):
    """`(line, None)` when the due map was carried to master without a run
    (`coverage.carry`, GH #1461), else `(None, why)` -- the night then builds as
    before. HEAD of this tree must be master: the resolver judges the diff
    against the checked-out files; a changed binary list refuses inside the
    carry. A broken carry is a reason, never a stop."""
    from . import coverage as _coverage
    try:
        cov, line = _coverage.carry(str(REPO), branch="master", db=db)
    except Exception as exc:  # noqa: BLE001 -- the lane build stays the way back
        return None, "carry failed: %s" % exc
    return (line, None) if cov is not None else (None, line)


def build_on_a_lane(db, cli, runner):
    """The night's build (d59-2 V6, #1487): on a free build lane, else on the
    local lane; a build lane that is not up (exit 3) hands over to the local
    lane in the same night -- the store may still call a lane on after its
    machine was switched off, and then nobody built. One line, both places.
    With an armed pool the build holds its own pool lease (`COVERAGE_HOLDER`)
    for the build and gives it back after; a night that has to yield to a run of
    a wave builds nowhere, not even on the local lane (d82 vollauf #1688), and
    neither does one whose pool lane answers exit 3 under the lease."""
    if _pool(db) is not None:
        lane, why = pool_lane(db, COVERAGE_HOLDER, ttl=FULL_LEASE_MIN)
        if lane is None:
            return "skipped, %s" % why
        try:
            rc, line = _build(db, cli, lane, runner)
        finally:
            note = pool_release(db, COVERAGE_HOLDER)
        line += "; %s" % note if note else ""
        if rc == 3:
            # The pool lane is busy, leased or down: no lane outside the pool,
            # not the local one either -- no map tonight (review A-2 I1).
            line += "; no map tonight (the pool lane is the only one)"
        return line
    lane, local = lane_name(db), local_lane()
    if not lane:
        return build_coverage(db, cli, local, runner, local=True)
    rc, line = _build(db, cli, lane, runner)
    if rc != 3 or not local:
        return line
    _local_rc, local_line = _build(db, cli, local, runner, local=True)
    return "%s; %s" % (line, local_line)


def build_coverage(db, cli, lane, runner, local=False):
    """The report line of `_build`."""
    return _build(db, cli, lane, runner, local)[1]


def _local_minutes(stdout):
    """`, n min, lock-wait m min` of the map a local build installed (`secs`
    and `host.lock_wait_s`, d59-2 `local` V5), read like `browser_cover.night_line`;
    "" without a `coverage_built` line, `?` for a field the map lacks."""
    from . import coverage as _coverage
    for raw in reversed((stdout or "").splitlines()):
        try:
            doc = json.loads(raw)
        except ValueError:
            continue
        if not (isinstance(doc, dict) and "rev" in doc and "edges" in doc):
            continue
        cov, _why = _coverage.load_map(_coverage.map_path(doc["rev"]))
        cov = cov or {}
        secs = cov.get("secs", doc.get("secs"))
        wait = (cov.get("host") or {}).get("lock_wait_s")

        def mins(v):
            return "%d" % round(float(v) / 60) if isinstance(v, (int, float)) else "?"
        return ", %s min, lock-wait %s min" % (mins(secs), mins(wait))
    return ""


def _build(db, cli, lane, runner, local=False):
    """Run `pipeline coverage build --lane <lane> --rev master` and say what
    came of it (review Z-I gap I2): `(exit, line)` with `built on lane X`,
    `skipped on lane X (exit 3): ...` (lane not up), `failed on lane X (exit n): ...`.
    The exit is never swallowed; the report line is the build's own outcome.
    `--rev master` (d59-2 V6): the map measures the commit, never the tree of
    this checkout. `local`: the lane is this machine -- the line names the
    place and minutes, and exit 3 is the cargo lock busy after the wait cap."""
    argv = _python(cli, "coverage", "build", "--lane", lane, "--rev", "master")
    store_file = db_path(db)
    if store_file is not None:
        # The build reports into the night's store, never the default one.
        argv += ["--db", str(store_file)]
    seq = _journal_seq(db)
    try:
        res = runner(argv, capture_output=True, text=True, check=False)
    except Exception as exc:  # noqa: BLE001 -- a broken start is a failed build, said so
        return None, "failed on lane %s (not started): %s" % (lane, exc)
    rc = res.returncode
    place = "local, " if local else ""
    # S1b point 4: what the installed map measured of the browser locks
    locks = browser_cover.night_line(getattr(res, "stdout", None))
    locks = "; %s" % locks if locks else ""
    if rc == 0:
        if local:
            return rc, "built on lane %s (local%s)%s" % (
                lane, _local_minutes(getattr(res, "stdout", None)), locks)
        return rc, "built on lane %s (pipeline coverage build)%s" % (lane, locks)
    lines = [ln for ln in (res.stderr or "").splitlines() if ln.strip()]
    why = lines[-1].strip() if lines else "no message"
    if rc == COVERAGE_RED_EXIT:
        _coverage_red_finding(db, lane, why, seq)
        return rc, "RED on lane %s (%sexit %d): %s%s" % (lane, place, rc, why, locks)
    if rc == 3 and local:
        # `local` V3 a: the lock wait ended at its cap; a skipped night, never a hang
        return rc, "skipped, cargo lock busy on lane %s (local, exit 3): %s%s" % (lane, why, locks)
    word = "skipped" if rc == 3 else "failed"
    return rc, "%s on lane %s (%sexit %d): %s%s" % (word, lane, place, rc, why, locks)


def _journal_seq(db):
    try:
        return db.execute("SELECT COALESCE(MAX(seq), 0) FROM journal").fetchone()[0]
    except Exception:  # noqa: BLE001 -- no journal: every finding counts as new
        return 0


def _coverage_red_finding(db, lane, why, since_seq=0):
    """A RED build is a finding (welle-tb S1 C-Beleg): the build journals
    `coverage_red` into this store; if THIS build journaled none (one that wrote
    elsewhere or not at all), the night journals one itself -- never two, never
    none. An older open coverage_red never stands in (re-check H2 m3)."""
    try:
        rows = db.execute("SELECT data FROM journal WHERE event='process_finding' AND seq > ?",
                          (since_seq,)).fetchall()
    except Exception:  # noqa: BLE001 -- unreadable: journal one, never none
        rows = []
    if any(json.loads(r[0] or "{}").get("rule") == COVERAGE_RED_RULE for r in rows):
        return
    _events.emit(db, "process_finding", "finding",
                 {"rule": COVERAGE_RED_RULE, "subject": "coverage", "value": 1, "threshold": 0,
                  "since": _store.now(), "lane": lane, "why": why})


def _safe(fn, arg):
    try:
        return list(fn(arg) or [])
    except Exception:  # noqa: BLE001
        return []


# --- CLI ------------------------------------------------------------------------

def _cmd_night(args):
    db = _store.open(args.db)
    try:
        path = report(db, out_root=args.out_root, date=args.date)
        row = db.execute("SELECT seq, data FROM journal WHERE event='night_report'"
                         " ORDER BY seq DESC LIMIT 1").fetchone()
    finally:
        db.close()
    if path is None:
        print(f"NIGHT date={args.date or 'yesterday'} report=none (no runs since the last report)")
        return 0
    data = json.loads(row[1])
    print(f"NIGHT date={data['date']} report={path} seq={row[0]} runs={data['runs']}"
          f" findings={data['findings']}")
    return 0


def register(sub):
    p = sub.add_parser("night", help="night report (runs only after a day with runs)")
    p.add_argument("--date", default=None, help="report day YYYY-MM-DD (default: yesterday)")
    p.add_argument("--out-root", default=None, help="directory for <date>.md")
    p.add_argument("--db", default=None, help="store path (default $MECLAW_PIPELINE_DB)")
    p.set_defaults(func=_cmd_night)


def main(argv=None):
    p = argparse.ArgumentParser(prog="pipeline")
    register(p.add_subparsers(dest="cmd", required=True))
    args = p.parse_args(["night"] + list(sys.argv[1:] if argv is None else argv))
    return args.func(args)


install()
