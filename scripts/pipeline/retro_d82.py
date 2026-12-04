"""`pipeline retro d82 --welle <w>`: the D82 table of one wave (R-82-3, R-82-2).

One row per measuring point of ruling R-82-3: the wave's actual value next to
the targets of both stages, with the number of runs and the receipt of the
median. Every value comes from a source the row names; a row without runs says
so with its reason ("keine Läufe: ...") and never shows a guessed number or a 0.

Sources (all read-only):

* gate passes of the three repos from the pipeline journal (`pass_planned`
  `archive` names the wave folder: `plans/<wave>/receipts/<strand>` in core
  and orga, `docs/plans/<date>-<name>/receipts/<strand>` in soul2me); core
  split by the lane's width (runner `capacity.cpu`: 12 vCPU "kleine", 24
  "große" as R-82-3 names them, any other width a row of its own), soul2me by
  "mit Lab" (a `lab` station planned) and "ohne"; durations count GREEN
  strand passes only;
* the merge queue and journal (`merge_queued` .. `merge_done` of the
  `merges` row), only merges of a strand of the wave inside the wave's
  window (begin to end, below); a merge without `merge_queued` (waves before
  the queue) takes the time of its request from the wave ledger line that
  names the strand and "Antrag", and says so in the row;
* the cut and rollout runs (`<rollout dir>/<run>/schritte.log`, the folder
  from `--rollout-dir` or `MECLAW_ROLLOUT_DIR`, no default): begin = first
  line, end = the `lauf-ende` line, halts = `klasse` other than "-"; a run
  belongs to the wave whose ledger names it most often. The runs of one
  wave are restarts of ONE chain (ONE rollout): the row is the span from the
  first begin to the last end, idle time included, and names its runs;
* the wave's span: begin = the kit's `wave_started`; end = for a closed wave
  the commit time of the master commit that adds `plans/<wave>/retro.md`
  (the close; a later commit in the folder moves nothing), for an open wave
  (no such commit) the last write of its ledger in the main tree -- never of
  a worktree copy, whose files a checkout writes anew. Without an end the
  merge row has no number either.

"Fix fertig bis Egon neu" exists only for a wave with a rollout: from the
request of its last core merge to the end of its rollout.
"""

import json
import os
import pathlib
import re
import statistics
import subprocess
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

from scripts.pipeline import retro as _retro
from scripts.pipeline import store as _store

LOCAL = ZoneInfo("Europe/Berlin")
NONE = "keine Läufe: "

# (measuring point, stage 1, stage 2) -- as ruled (R-82-3, 27.11.)
RULING = (
    ("Kern-Gate je Lauf", None, "Erwartung ≤ 15 min, fest erst nach einem Messlauf"),
    ("Gate-Läufe je Strang", "≤ 1,5", "wie Stufe 1"),
    ("Kern-Merge, Antrag bis master", "≤ 30 min, alle wartenden Anträge in einem Gate",
     "≤ 20 min"),
    ("soul2me-Gate", None, "≈ 20 min mit Lab"),
    ("orga-Gate", "≤ 12 min", "wie Stufe 1"),
    ("Release-Kette", "≤ 60 min, kein Halt, der vorab prüfbar war", "wie Stufe 1"),
    ("Rollout, Wanduhr", "≤ 20 min, eine Geburt", "wie Stufe 1"),
    ("Fix fertig bis Egon neu", "≤ 3,5 h", "≤ 2,5 h"),
    ("Welle in W3-Größe", "22–28 h, davon Schnitt, Rollout und Close ≤ 2 h", "20–25 h"),
)
STAGE1_SPLIT = {
    "Kern-Gate je Lauf (kleine Lane)": "27 min (kleine Lane)",
    "Kern-Gate je Lauf (große Lane)": "18 min (große Lane)",
    "soul2me-Gate (ohne Lab)": "≈ 10 min ohne Lab-Bezug",
    "soul2me-Gate (mit Lab)": "26–38 min mit Lab",
}
WAVE_NAME = re.compile(r"^(?P<name>.+)-(?P<date>\d{4}-\d{2}-\d{2})$")
HHMM = re.compile(r"\((\d{1,2}):(\d{2})\b")
OTHER_REPO = re.compile(r"\((?:orga-hive|orga|soul2me)\b")
RUN_NAME = re.compile(r"\br\d{3}[a-z]*(?:-schnitt\d*)?\b")
# The lane widths R-82-3 gives a target (vCPU -> row word); see the plan's
# situation: 12 vCPU small, 24 vCPU large.
LANE_ROWS = {12: "kleine", 24: "große"}
NO_ROLLOUT_DIR = "keine Quelle: --rollout-dir fehlt (oder MECLAW_ROLLOUT_DIR)"
GIT_TIMEOUT_S = 60


def _row(ruling, row, value, unit, runs, receipt, source, reason=None, stage1=None):
    stages = {r[0]: r for r in RULING}[ruling]
    return {"ruling": ruling, "row": row, "value": value, "unit": unit, "runs": runs,
            "receipt": receipt, "source": source,
            "reason": None if value is not None else NONE + (reason or "ohne Grund"),
            "stage1": stage1 or STAGE1_SPLIT.get(row, stages[1]), "stage2": stages[2]}


def _mins(secs):
    return round(secs / 60.0, 2)


def _median_row(items):
    """(median, the item at the median): the lower middle item names the receipt."""
    ordered = sorted(items, key=lambda i: i[0])
    return statistics.median(v for v, _ in ordered), ordered[(len(ordered) - 1) // 2][1]


# --- the wave's passes ---------------------------------------------------------

def _folders(wave):
    m = WAVE_NAME.match(wave)
    if not m:
        return {wave}
    return {wave, f"{m['date']}-{m['name']}"}


def _wave_passes(db, wave):
    """Strand passes whose archive lies in the wave's receipts folder (any repo)."""
    folders = _folders(wave)
    out = []
    for r in _retro._rows(db, "SELECT run, at, data FROM journal WHERE event='pass_planned'"
                              " AND json_extract(data, '$.archive') LIKE '%/receipts/%'"):
        archive = r["data"].get("archive") or ""
        parts = archive.rstrip("/").split("/")
        if len(parts) < 3 or parts[-2] != "receipts" or parts[-3] not in folders:
            continue
        out.append({"run": r["run"], "start": r["at"], "plan": r["data"],
                    "repo": r["data"].get("repo") or "unknown", "strand": parts[-1],
                    "archive": archive, "kind": _retro.pass_kind(r["data"])})
    runs = [p["run"] for p in out]
    ended, runner = {}, _retro._dispatched(db, runs)
    for i in range(0, len(runs), 500):
        chunk = runs[i:i + 500]
        for e in _retro._rows(db, "SELECT run, at, data FROM journal WHERE event='pass_ended'"
                                  f" AND run IN ({','.join('?' * len(chunk))}) ORDER BY seq",
                              chunk):
            ended[e["run"]] = e
    for p in out:
        e = ended.get(p["run"])
        p["verdict"] = e["data"].get("verdict") if e else None
        p["secs"] = float(e["data"].get("secs") or 0) if e else None
        p["runner"] = runner.get(p["run"])
    return [p for p in out if p["verdict"] is not None]


def _widths(db):
    """{runner: vCPU} from `runners.capacity.cpu`."""
    cpus = {}
    for r in db.execute("SELECT name, capacity FROM runners"):
        try:
            cpus[r[0]] = int(json.loads(r[1] or "{}").get("cpu") or 0)
        except (ValueError, TypeError, AttributeError):
            continue
    return cpus


def _receipt(p):
    return f"{p['archive']} ({p['run']})"


def _gate_row(ruling, row, ps, what, stage1=None):
    green = [p for p in ps if p["verdict"] == "GREEN"]
    if not green:
        reason = (f"{len(ps)} {what}, keiner GREEN" if ps else f"kein {what} im Speicher")
        return _row(ruling, row, None, "min", 0, None, "Pipeline-Speicher pass_ended", reason,
                    stage1=stage1)
    med, p = _median_row([(p["secs"], p) for p in green])
    return _row(ruling, row, _mins(med), "min", len(green), _receipt(p),
                f"Pipeline-Speicher pass_ended.secs, GREEN ({len(ps)} Läufe gesamt)",
                stage1=stage1)


def gate_rows(db, wave, ps):
    strand = [p for p in ps if p["kind"] == "strand"]
    core = [p for p in strand if p["repo"] == "meclaw"]
    cpus = _widths(db)
    rows = []
    for cpu, width in LANE_ROWS.items():
        sub = [p for p in core if cpus.get(p["runner"]) == cpu]
        rows.append(_gate_row("Kern-Gate je Lauf", f"Kern-Gate je Lauf ({width} Lane)", sub,
                              f"Kern-Strang-Gate auf {width}r Lane"))
    others = sorted({cpus.get(p["runner"]) for p in core} - set(LANE_ROWS),
                    key=lambda c: (c is None, c or 0))
    for cpu in others:
        sub = [p for p in core if cpus.get(p["runner"]) == cpu]
        label = f"Lane mit {cpu} vCPU" if cpu else "Lane ohne bekannte Breite"
        rows.append(_gate_row("Kern-Gate je Lauf", f"Kern-Gate je Lauf ({label})", sub,
                              f"Kern-Strang-Gate auf {label}",
                              stage1="kein Ziel (R-82-3 nennt 12 und 24 vCPU)"))
    per = {}
    for p in core:
        per[p["strand"]] = per.get(p["strand"], 0) + 1
    if per:
        rows.append(_row("Gate-Läufe je Strang", "Gate-Läufe je Strang",
                         round(sum(per.values()) / len(per), 2), "Läufe je Strang",
                         sum(per.values()), None,
                         f"Pipeline-Speicher: {sum(per.values())} Kern-Strang-Gates (jedes Verdikt,"
                         f" ohne Merge-Gate) über {len(per)} Stränge, Mittel"))
    else:
        rows.append(_row("Gate-Läufe je Strang", "Gate-Läufe je Strang", None, "Läufe", 0,
                         None, "Pipeline-Speicher", "kein Kern-Strang-Gate im Wellen-Ordner"))
    s2m = [p for p in strand if p["repo"] == "soul2me"]
    lab = [p for p in s2m if "lab" in (p["plan"].get("stations") or [])]
    nolab = [p for p in s2m if p not in lab]
    rows.append(_gate_row("soul2me-Gate", "soul2me-Gate (ohne Lab)", nolab,
                          "soul2me-Gate ohne Lab"))
    rows.append(_gate_row("soul2me-Gate", "soul2me-Gate (mit Lab)", lab, "soul2me-Gate mit Lab"))
    rows.append(_gate_row("orga-Gate", "orga-Gate",
                          [p for p in strand if p["repo"] == "orga"], "orga-Gate"))
    return rows


# --- the ledger --------------------------------------------------------------------

def _ledger(root, wave):
    path = pathlib.Path(root) / "plans" / wave / "ledger.md"
    try:
        return path, path.read_text(encoding="utf-8").splitlines()
    except OSError:
        return path, None


def _wave_date(wave):
    m = WAVE_NAME.match(wave)
    return datetime.strptime(m["date"], "%Y-%m-%d").date() if m else None


def main_tree(path):
    """The main worktree of the repository `path` lies in (its common git dir's
    parent), or None outside git."""
    try:
        out = subprocess.run(["git", "-C", str(path), "rev-parse", "--path-format=absolute",
                              "--git-common-dir"], capture_output=True, text=True,
                             timeout=GIT_TIMEOUT_S, check=False)
    except (OSError, subprocess.TimeoutExpired):
        return None
    if out.returncode != 0 or not out.stdout.strip():
        return None
    return pathlib.Path(out.stdout.strip()).parent


def _git(root, *args):
    try:
        out = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True,
                             timeout=GIT_TIMEOUT_S, check=False)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return out.stdout.strip() if out.returncode == 0 else None


def wave_end(root, wave, path, ref="master"):
    """(end, how, reason): the end of the wave as an aware datetime, the words
    that say where it comes from, or None and the reason.

    Closed: the commit time of the oldest commit on `ref` that adds
    `plans/<wave>/retro.md` -- `wave close` writes it, later housekeeping in
    the folder does not add it again and so moves no end. No such commit:
    the wave is open, and its end is the last write of the ledger in the main tree (`root`); a worktree
    copy is refused -- a checkout writes its files anew."""
    root = pathlib.Path(root)
    dot = root / ".git"
    if dot.is_file():
        return None, None, (f"{root} ist eine Worktree-Kopie (ihre Dateien schreibt ein"
                            " Checkout neu); --root muss der Hauptbaum sein")
    if not dot.exists():
        return None, None, f"{root} ist kein git-Baum"
    retro = f"plans/{wave}/retro.md"
    added = _git(root, "log", "--diff-filter=A", "--format=%H %cI", ref, "--", retro)
    if added:
        sha, at = added.splitlines()[-1].split(" ", 1)
        end = datetime.fromisoformat(at).astimezone(timezone.utc)
        return end, (f"geschlossen: Commit-Zeit des {ref}-Commits, der {retro} anlegt"
                     f" (der Close) {sha[:10]} {_utc(end)}"), None
    if not path.is_file():
        return None, None, f"Welle offen und kein Ledger {path}"
    end = datetime.fromtimestamp(path.stat().st_mtime, tz=timezone.utc)
    return end, f"offen, bis letzte Schreibung des Ledgers {_utc(end)} (Hauptbaum)", None


def span_row(db, wave, path, lines, end):
    """Begin: the kit's `wave_started` row. End: `wave_end`."""
    span = "Welle in W3-Größe"
    row = db.execute("SELECT at FROM journal WHERE event='wave_started' AND"
                     " json_extract(data, '$.wave') = ? ORDER BY seq LIMIT 1", (wave,)).fetchone()
    if not row:
        return _row(span, span, None, "h", 0, None, "Pipeline-Speicher",
                    "kein wave_started der Welle im Speicher")
    at, how, reason = end
    if at is None:
        return _row(span, span, None, "h", 0, None, str(path), reason)
    begin = _store.parse_at(row[0])
    hours = (at - begin).total_seconds() / 3600.0
    return _row(span, span, round(hours, 2), "h", 1, str(path),
                f"Beginn wave_started {row[0]}; Ende {how}")


def _utc(dt):
    return dt.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _ledger_request(lines, strand, done):
    """The local time of the first ledger line naming the strand and "Antrag",
    on the latest day at or before `done` (UTC text)."""
    name = re.escape(strand)
    word = re.compile(rf"Antrag\s+{name}\b|\b{name}(?:-|\s+)Antrag\b")
    done_local = _store.parse_at(done).astimezone(LOCAL)
    for line in lines or ():
        if not word.search(line) or OTHER_REPO.search(line):
            continue
        m = HHMM.search(line)
        if not m or int(m[1]) > 23:
            continue
        cand = done_local.replace(hour=int(m[1]), minute=int(m[2]), second=0, microsecond=0)
        if cand > done_local:
            cand -= timedelta(days=1)
        return _utc(cand), line.strip()[:60]
    return None, None


def _wave_start(db, wave):
    row = db.execute("SELECT at FROM journal WHERE event='wave_started' AND"
                     " json_extract(data, '$.wave') = ? ORDER BY seq LIMIT 1", (wave,)).fetchone()
    if row:
        return row[0]
    d = _wave_date(wave)
    return f"{d.isoformat()}T00:00:00Z" if d else None


def merge_requests(db, wave, ps, lines, end=None):
    """[(request at, done at, merge id, source)] of the wave's core merges: a
    strand of the wave, merged inside the wave's window (start .. `end`). A
    strand name repeats across waves (`close` in every one), the window keeps
    the other waves' merges out."""
    strands = {p["strand"] for p in ps if p["repo"] == "meclaw"}
    start = _wave_start(db, wave) or ""
    until = _utc(end) if end is not None else None
    queued, done = {}, {}
    for r in _retro._rows(db, "SELECT event, at, data FROM journal"
                              " WHERE event IN ('merge_queued', 'merge_done') ORDER BY seq"):
        mid = r["data"].get("merge")
        target = queued if r["event"] == "merge_queued" else done
        target.setdefault(mid, r["at"])
    out = []
    for m in db.execute("SELECT id, strand FROM merges WHERE repo='meclaw' AND state='merged'"):
        mid, strand = m[0], m[1]
        if strand not in strands or mid not in done or done[mid] < start:
            continue
        if until is not None and done[mid] > until:
            continue
        if mid in queued:
            out.append((queued[mid], done[mid], mid, "Schlange merge_queued"))
            continue
        at, line = _ledger_request(lines, strand, done[mid])
        out.append((at, done[mid], mid, f"Ledger-Zeile „{line}“" if at else None))
    return out


def merge_row(reqs):
    ruling = "Kern-Merge, Antrag bis master"
    timed = [r for r in reqs if r[0]]
    if not timed:
        reason = (f"{len(reqs)} Kern-Merges, keiner mit Antrag in Schlange oder Ledger"
                  if reqs else "kein Kern-Merge eines Strangs der Welle (merge_done)")
        return _row(ruling, ruling, None, "min", 0, None, "Schlange, Journal, Ledger", reason)
    med, r = _median_row([(_retro._secs(a, b), (a, b, mid, src)) for a, b, mid, src in timed])
    queue = sum(1 for t in timed if t[3].startswith("Schlange"))
    src = (f"Antrag: {queue}× Schlange merge_queued, {len(timed) - queue}× Ledger-Zeile"
           f" (Uhrzeit des Antrags); master: merge_done")
    if len(timed) < len(reqs):
        src += f"; {len(reqs) - len(timed)} Merge(s) ohne Antrags-Zeit nicht gezählt"
    return _row(ruling, ruling, _mins(med), "min", len(timed),
                f"{r[2]} ({r[3]})", src)


# --- cut and rollout -----------------------------------------------------------------

def _mentions(root, name):
    out = {}
    for ledger in sorted((pathlib.Path(root) / "plans").glob("*/ledger.md")):
        try:
            text = ledger.read_text(encoding="utf-8")
        except OSError:
            continue
        n = len([m for m in RUN_NAME.findall(text) if m == name])
        if n:
            out[ledger.parent.name] = n
    return out


def wave_runs(root, wave, lines, rollout_dir):
    """The cut and rollout runs whose folder exists and whose name the wave's
    ledger mentions more often than any other wave ledger."""
    out = []
    for name in sorted(set(RUN_NAME.findall("\n".join(lines or ())))):
        if not (pathlib.Path(rollout_dir) / name / "schritte.log").is_file():
            continue
        counts = _mentions(root, name)
        best = max(counts.values(), default=0)
        if counts.get(wave) == best and list(counts.values()).count(best) == 1:
            out.append(name)
    return out


def read_steps(rollout_dir, name):
    """{name, begin, end, halts} of one run; end None while no `lauf-ende` line."""
    path = pathlib.Path(rollout_dir) / name / "schritte.log"
    begin = end = None
    halts = []
    for line in path.read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if len(parts) < 2:
            continue
        try:
            at = datetime.fromisoformat(parts[0])
        except ValueError:
            continue
        begin = begin or at
        if parts[1] == "lauf-ende":
            end = at
        if parts[1] == "ende" and "klasse" in parts and parts[-1] != "-":
            halts.append(f"{name} {parts[2]} {parts[-1]}")
    return {"name": name, "begin": begin, "end": end, "halts": halts, "path": path}


def chain_row(ruling, runs, rollout_dir, what):
    done = [r for r in runs if r["begin"] and r["end"]]
    if not done:
        reason = (f"{len(runs)} {what}-Läufe ohne lauf-ende" if runs
                  else f"kein {what}-Lauf, den das Wellen-Ledger nennt")
        return _row(ruling, ruling, None, "min", 0, None, "schritte.log", reason), None
    begin, end = min(r["begin"] for r in done), max(r["end"] for r in done)
    halts = [h for r in done for h in r["halts"]]
    receipts = ", ".join(r["name"] for r in done)
    n = len(done)
    one = "eine Kette" if what == "Schnitt" else "ein Rollout"
    src = (f"{one} aus {n} {'Lauf' if n == 1 else 'Läufen'}, erster Beginn bis letztes Ende"
           f" (Wanduhr mit Liegezeit; die Läufe sind Wiederanläufe): schritte.log {receipts}"
           f" unter {rollout_dir}; Halte: {', '.join(halts) or 'keine'}")
    if len(done) < len(runs):
        src += f"; ohne lauf-ende: {', '.join(r['name'] for r in runs if r not in done)}"
    return (_row(ruling, ruling, _mins((end - begin).total_seconds()), "min", len(done),
                 receipts, src), end)


# --- the table -----------------------------------------------------------------------

def _fix_row(reqs, roll, roll_end):
    """From the request of the last core merge (by `merge_done`) to the end of
    the rollout; no number when that merge has no request time or lies after
    the rollout's end -- an earlier request would be a guess."""
    fix = "Fix fertig bis Egon neu"
    if roll_end is None:
        return _row(fix, fix, None, "h", 0, None, "Rollout", "kein Rollout in der Welle")
    if reqs is None:
        return _row(fix, fix, None, "h", 0, None, "Schlange, Ledger",
                    "Wellen-Ende unbekannt, keine Kern-Merges zuordenbar")
    if not reqs:
        return _row(fix, fix, None, "h", 0, None, "Schlange, Ledger",
                    "Rollout da, aber kein Kern-Merge der Welle")
    last = max(reqs, key=lambda r: r[1])
    if not last[0]:
        return _row(fix, fix, None, "h", 0, None, "Schlange, Ledger",
                    f"letzter Kern-Merge {last[2]} ({last[1]}) ohne Antrags-Zeit")
    if _store.parse_at(last[1]) > roll_end:
        return _row(fix, fix, None, "h", 0, None, "Schlange, Rollout",
                    f"letzter Kern-Merge {last[2]} ({last[1]}) nach dem Rollout-Ende")
    hours = (roll_end - _store.parse_at(last[0])).total_seconds() / 3600.0
    return _row(fix, fix, round(hours, 2), "h", 1, roll["receipt"],
                f"Antrag des letzten Kern-Merge {last[0]} ({last[2]}, {last[3]}) bis Rollout-Ende")


def table(db, wave, root, rollout_dir=None, ref="master"):
    """The rows of R-82-3 for one wave, in the order of the ruling.

    `root` is the main tree; the rollout folder comes from `rollout_dir` or
    `MECLAW_ROLLOUT_DIR` -- without either the rollout rows name the missing
    source."""
    rollout_dir = rollout_dir or os.environ.get("MECLAW_ROLLOUT_DIR")
    ps = _wave_passes(db, wave)
    path, lines = _ledger(root, wave)
    end = wave_end(root, wave, path, ref)
    rows = gate_rows(db, wave, ps)
    if end[0] is None:
        # without an upper bound the strand names of later waves would count
        reqs = None
        ruling = "Kern-Merge, Antrag bis master"
        rows.append(_row(ruling, ruling, None, "min", 0, None, "Schlange, Journal, Ledger",
                         f"Wellen-Ende unbekannt ({end[2]})"))
    else:
        reqs = merge_requests(db, wave, ps, lines, end[0])
        rows.append(merge_row(reqs))
    if not rollout_dir:
        for name in ("Release-Kette", "Rollout, Wanduhr", "Fix fertig bis Egon neu"):
            rows.append(_row(name, name, None, "h" if name.startswith("Fix") else "min", 0,
                             None, "schritte.log", NO_ROLLOUT_DIR))
    else:
        rollout_dir = pathlib.Path(rollout_dir)
        names = wave_runs(root, wave, lines, rollout_dir)
        steps = [read_steps(rollout_dir, n) for n in names]
        cut, _ = chain_row("Release-Kette", [s for s in steps if "-schnitt" in s["name"]],
                           rollout_dir, "Schnitt")
        roll, roll_end = chain_row("Rollout, Wanduhr",
                                   [s for s in steps if "-schnitt" not in s["name"]],
                                   rollout_dir, "Rollout")
        rows += [cut, roll, _fix_row(reqs, roll, roll_end)]
    rows.append(span_row(db, wave, path, lines, end))
    order = [r[0] for r in RULING]
    return sorted(rows, key=lambda r: order.index(r["ruling"]))


def _num(v):
    text = f"{v:.2f}".rstrip("0").rstrip(".")
    return text.replace(".", ",")


def markdown(wave, rows):
    out = [f"# D82-Tabelle — {wave}", "",
           "| Messpunkt | Ist | Läufe | Receipt des Medians | Quelle | Stufe 1 | Stufe 2 |",
           "|---|---|---|---|---|---|---|"]
    for r in rows:
        ist = r["reason"] if r["value"] is None else f"{_num(r['value'])} {r['unit']}"
        out.append(f"| {r['row']} | {ist} | {r['runs']} | {r['receipt'] or '—'} |"
                   f" {r['source']} | {r['stage1']} | {r['stage2']} |")
    return "\n".join(out) + "\n"
