"""The strands of a wave and the findings of their reviews.

A strand is a report in `plans/<wave>/berichte/`. Two shapes are accepted,
because the head block (ruling OR-P5) is younger than the waves the retro has
to be able to read:

* `<name>-report.md`, the older shape, or
* `<name>.md` with a `<name>-review.md` next to it.

Anything else in the folder -- a plan, a hand-over, a preparation note -- is
not a strand and is left alone.

The form/substance split of the findings is the reviewer's own mark, set per
finding as `[Form]` or `[Inhalt]` (d82 R-82-2). Only the first review round
counts: every section whose heading names a review before the first fix
round (a review in two parts counts whole); a fix round after it is no
review. A finding is every bullet, numbered item or table row under a
severity heading (Critical, Important, Minor, ...) of that round, with or
without an id; "checked and ok", the verdict and the outsourced line are no
findings. A review without severity headings (the older id shape) counts its
id'd findings. A finding without a mark, or with both, is counted apart and
never classified from its words: a word list measured noise
(plans/d82-2026-11-27/anker/leser-form.md section 1).
"""

from __future__ import annotations

import re
from pathlib import Path

#: The head block of a report (OR-P5), if it carries one.
HEAD = re.compile(r"\A---\n(.*?)\n---\n", re.DOTALL)

#: A key of the head block. Anything else is the continuation of the key
#: before it: `strand.sh report` wraps a long `commits:` list over several
#: lines, and a parser that reads line by line then sees a third of it. That
#: is not cosmetic -- the commit list is what says which gate run belongs to
#: the strand, and wave P's `gate` strand lost six of its thirteen commits
#: to the wrap alone.
HEAD_KEY = re.compile(r"([A-Za-z_][\w-]*):\s?(.*)$")

#: A single review finding. Four scales are in use across the waves, and two
#: shapes: a bullet or a table row, and -- the H2/H3 house style -- a heading
#: `### C1 — <sentence>`. A finder that only reads bullets misses most of a
#: review and reports a form share over the handful it did see.
FINDING = re.compile(
    r"^\s*(?:[#>\-*|]+\s*)?(?:\*\*)?"
    r"(C|M|N|F|I|R\d-[CMNF]|Critical|Blocker|Major|Minor|Nit|Fund|Befund)"
    r"\s?(\d+)\b", re.IGNORECASE)

#: The reviewer's mark on a finding: `[Form]` or `[Inhalt]`, anywhere in the
#: finding's block (heading, table row or the sentences under it).
MARK = re.compile(r"\[(form|inhalt)\]", re.IGNORECASE)

#: A markdown heading and its level.
HEADING = re.compile(r"^(#+)\s")

#: The heading that opens the review section.
REVIEW_HEADING = re.compile(r"^(#+)\s.*\bReview\b", re.IGNORECASE)

#: The heading of a later round: from here on nothing is the first review.
FIX_ROUND = re.compile(r"^#+\s.*\b(?:Fix-Runde|Fix round|Re-Review|Delta-Review)\b",
                       re.IGNORECASE)

#: A severity heading: the findings of the review stand under it. This names
#: the structure of the review form, not the meaning of a finding.
SEVERITY = re.compile(r"^(#+)\s*(?:\d+[.)]\s*)?(?:\*\*)?"
                      r"(?:Critical|Important|Minor|Blocker|Major|Nits?)\b", re.IGNORECASE)

#: A top-level list item (bullet or numbered) or a table row.
ITEM = re.compile(r"^ ?(?:[-*+]|\d+[.)])\s+\S")
ROW = re.compile(r"^\s*\|")
SEPARATOR = re.compile(r"^\s*\|[\s:|-]+\|?\s*$")

#: An item that says there is nothing: `(keine)`, `- none`, `- —`.
EMPTY_ITEM = re.compile(r"^\s*(?:[-*+]|\d+[.)])?\s*\(?\s*(?:keine|none|—|-)?\s*\)?\s*$",
                        re.IGNORECASE)

#: The verdict and the outsourced line end a finding; they are none.
CLOSING = re.compile(r"^\s*(?:[-*]\s*)?(?:\*\*)?(?:Verdikt|Verdict|Outsourced findings)\b",
                     re.IGNORECASE)


def head_block(text: str) -> dict:
    """The machine-readable head of a report, as a flat mapping.

    Wrapped values are joined: a line that does not open a key belongs to
    the key above it.
    """
    hit = HEAD.match(text)
    if not hit:
        return {}
    out: dict[str, str] = {}
    key = None
    for line in hit.group(1).splitlines():
        found = HEAD_KEY.match(line)
        if found:
            key = found.group(1)
            out[key] = found.group(2).strip()
        elif key and line.strip():
            out[key] = (out[key] + " " + line.strip()).strip()
    return {k: v.strip().strip('"') for k, v in out.items()}


def plan_parts(wave_dir: Path) -> list[str] | None:
    """The strand of every plan part: `plan-parts/<S>-<topic>.md` -> `<S>`.

    One entry per file, so two parts of one strand count as two planned
    parts. None when the wave has no `plan-parts/` at all -- the waves before
    `plans/PLANUNG.md` planned in one file, and there Q13 cannot count.
    """
    folder = wave_dir / "plan-parts"
    if not folder.is_dir():
        return None
    return [p.stem.split("-")[0] for p in sorted(folder.glob("*.md"))]


def reported(wave_dir: Path) -> list[str]:
    """The strands that wrote a report WITH a head block (OR-P5), by the
    name in its `strang:` key. A file without one -- `minors.md`, a
    hand-over, a measurement note -- is no strand (Q13)."""
    folder = wave_dir / "berichte"
    if not folder.is_dir():
        return []
    names = set()
    for path in sorted(folder.glob("*.md")):
        strand = head_block(path.read_text(encoding="utf-8", errors="replace")).get("strang")
        if strand:
            names.add(strand)
    return sorted(names)


def commits(strand: dict) -> list[str]:
    """The commits a strand declares in its head block, as short shas.

    Empty for every wave older than the head block (OR-P5) -- and an empty
    list means "cannot say", never "no commits": `gates` then counts every
    run the report quotes, as it did before.
    """
    raw = (strand.get("head") or {}).get("commits") or ""
    return [c.strip() for c in raw.strip("[]").split(",") if c.strip()]


def strands(wave_dir: Path) -> list[dict]:
    """Every strand of the wave, with its report and its review."""
    folder = wave_dir / "berichte"
    if not folder.is_dir():
        return []
    files = {p.name: p for p in sorted(folder.glob("*.md"))}
    found = []
    for name, path in files.items():
        stem = path.stem
        if stem.endswith("-review"):
            continue
        base = stem[:-7] if stem.endswith("-report") else stem
        review = files.get(base + "-review.md")
        text = path.read_text(encoding="utf-8", errors="replace")
        head = head_block(text)
        if review is None and not stem.endswith("-report") and not head:
            continue
        found.append({
            "name": head.get("strang") or base,
            "report": path,
            "review": review,
            "head": head,
        })
    return found


def _first_section(text: str) -> str | None:
    """The first review round: every section whose heading names a review,
    up to the next heading of the same or a higher level, before the first
    fix round; joined. None when no heading names a review."""
    lines = text.splitlines()
    stop = next((i for i, line in enumerate(lines) if FIX_ROUND.match(line)), len(lines))
    lines = lines[:stop]
    parts = []
    i = 0
    while i < len(lines):
        hit = REVIEW_HEADING.match(lines[i])
        if not hit:
            i += 1
            continue
        level = len(hit.group(1))
        end = len(lines)
        for j in range(i + 1, len(lines)):
            head = HEADING.match(lines[j])
            if head and len(head.group(1)) <= level:
                end = j
                break
        parts.append("\n".join(lines[i + 1:end]))
        i = end
    return "\n".join(parts) if parts else None


def _review_text(strand: dict) -> str:
    """The first review round of a strand: in its own review document (the
    whole document up to a fix round when no heading names the review), else
    in its report."""
    if strand["review"] is not None:
        text = strand["review"].read_text(encoding="utf-8", errors="replace")
        section = _first_section(text)
        if section is not None:
            return section
        lines = text.splitlines()
        stop = next((i for i, line in enumerate(lines) if FIX_ROUND.match(line)), len(lines))
        return "\n".join(lines[:stop])
    text = strand["report"].read_text(encoding="utf-8", errors="replace")
    return _first_section(text) or ""


def _id(hit) -> str:
    return hit.group(1).upper()[:1] + hit.group(2)


def _blocks(text: str) -> dict:
    """The findings of one review round, each with the lines that belong to it.

    Under a severity heading every top-level bullet, numbered item, table
    row (not its header or separator) and sub-heading opens a finding; the
    lines after it until the next one belong to it. A heading of the same or
    a higher level ends the severity zone ("checked and ok" is no finding).
    A finding with an id (`C1`, `M2`, `Critical 1` ...) is keyed by it: a
    review that names it in a summary table, a heading and a closing list
    names ONE finding. A review without any severity heading counts its id'd
    findings only.
    """
    lines = text.splitlines()
    zoned = any(SEVERITY.match(line) for line in lines)
    out: dict = {}
    zone = None
    current = None
    for i, line in enumerate(lines):
        head = HEADING.match(line)
        if head:
            level = len(head.group(1))
            current = None
            if SEVERITY.match(line):
                zone = level
                continue
            if zone is not None and level <= zone:
                zone = None
            if zone is None and zoned:
                continue
            hit = FINDING.match(line)
            if hit:
                current = _id(hit)
            elif zone is not None:
                current = ("heading", i)
            if current is not None:
                out.setdefault(current, []).append(line)
            continue
        if CLOSING.match(line):
            current = None
            continue
        if zone is None and zoned:
            continue
        hit = FINDING.match(line)
        if hit:
            current = _id(hit)
            out.setdefault(current, []).append(line)
            continue
        if zone is not None:
            if ROW.match(line):
                header = i + 1 < len(lines) and SEPARATOR.match(lines[i + 1])
                current = None
                if not header and not SEPARATOR.match(line):
                    current = ("row", i)
                    out[current] = [line]
                continue
            if ITEM.match(line):
                current = None
                if not EMPTY_ITEM.match(line):
                    current = ("item", i)
                    out[current] = [line]
                continue
        if current is not None:
            out[current].append(line)
    return out


def findings(wave_dir: Path) -> dict[str, int]:
    """The findings of every review of the wave by the reviewer's mark:
    {"form", "content", "unmarked"}. The mark comes from the line that
    opens the finding: one kind of mark there counts, both kinds there make
    the finding unmarked; a mark quoted below it changes nothing. Only an
    opening line without a mark lets the first mark of the body count (an id
    heading with the mark in the sentence below it). A block without any
    mark is unmarked."""
    out = {"form": 0, "content": 0, "unmarked": 0}
    for strand in strands(wave_dir):
        for lines in _blocks(_review_text(strand)).values():
            kinds = {m[1].lower() for m in MARK.finditer(lines[0])} if lines else set()
            if not kinds:
                first = MARK.search("\n".join(lines[1:]))
                kinds = {first[1].lower()} if first else set()
            if len(kinds) != 1:
                out["unmarked"] += 1
            elif kinds == {"form"}:
                out["form"] += 1
            else:
                out["content"] += 1
    return out
