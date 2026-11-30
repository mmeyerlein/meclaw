#!/usr/bin/env python3
"""Records what recall answered WITHOUT recall_held_since before #1662.

The golden of the pin 'without_the_key_the_recall_is_as_before'
(crates/meclaw-cells/tests/memory/w3_fenster_a_held_turn_is_not_recalled.rs):
four asks without the key -- the tier-0 bundle, the tier-1 fan, the tier-0
and the tier-1 request -- run through recall's shipped script at a git
revision, the output in normal form ('normal', the same rules as the test's
'normal'). Run it with the revision of the recall before #1662:

    python3 -I <tree>/crates/meclaw-cells/tests/fixtures/w3_fenster/make_without_key.py <rev>

and the file beside it, without_key.json, is written anew. Never edit it by hand.
"""
import json, os, re, subprocess, sys

CONFIG = "templates/memory-hive/recall/config.json"
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", "..", ".."))
UUID = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
# The strand namen (#1663) changed which anchors the fan parks, on purpose and
# pinned in gh1089; they are no part of what the key may not change.
NOT_COMPARED = ("anchors", "anchor_rank", "anchor_cut", "anchor_keys")
# The strand verweis (#1664) added the column wall_ref to the episode reads on
# purpose (pinned in gh1664); out of a 'columns' list it is no part of it either.
NOT_COMPARED_COLUMNS = ("wall_ref",)
ENVELOPE = ("header", "target", "reply_to", "trace_id", "parent_message_id",
            "correlation_id", "ttl")
OPEN = "$" + "{"


def resolve(s):
    out, rest = [], s
    while OPEN in rest:
        i = rest.index(OPEN)
        out.append(rest[:i])
        tail = rest[i + 2:]
        e = tail.index("}")
        if ":-" in tail[:e]:
            out.append(tail[:e].split(":-", 1)[1])
        rest = tail[e + 1:]
    out.append(rest)
    return "".join(out)


def run(script, flat):
    doc = {"envelope": {k: v for k, v in flat.items() if k in ENVELOPE},
           "body": {k: v for k, v in flat.items() if k not in ENVELOPE and k != "params"},
           "params": flat.get("params", {})}
    src = ("import sys, io\n_script = %s\nsys.stdin = io.StringIO(%s)\n"
           "exec(compile(_script, 'cell', 'exec'), globals())\n"
           % (json.dumps(script), json.dumps(json.dumps(doc))))
    p = subprocess.run(["python3", "-"], input=src.encode(), capture_output=True, check=True)
    v = json.loads(p.stdout)
    return v if isinstance(v, list) else [v]


def normal(v):
    """A fresh uuid is "<uuid>", a created_at is "<now>", a string that holds
    JSON is that JSON, and the anchors are left out (NOT_COMPARED), and so is
    wall_ref out of a 'columns' list (NOT_COMPARED_COLUMNS)."""
    if isinstance(v, dict):
        return {k: ("<now>" if k == "created_at"
                    else [normal(c) for c in x if c not in NOT_COMPARED_COLUMNS]
                    if k == "columns" and isinstance(x, list) else normal(x))
                for k, x in v.items() if k not in NOT_COMPARED}
    if isinstance(v, list):
        return [normal(x) for x in v]
    if isinstance(v, str):
        if UUID.match(v):
            return "<uuid>"
        if v[:1] in ("{", "["):
            try:
                return {"json": normal(json.loads(v))}
            except ValueError:
                pass
    return v


SESSION, OTHER = "s-2", "s-1"
AUD = '["agent:a","member:e"]'
BEFORE = "2026-03-01T09:00:00.000000Z"
HELD_AT = "2026-03-01T10:00:00.000000Z"
LATER = "2026-03-01T10:05:00.000000Z"


def episode(i, session, content, at):
    return {"id": i, "session_id": session, "sender": "user", "speaker": "member:e",
            "content": content, "happened_at": at, "recorded_at": at,
            "channel": "direct:e", "audience_set": AUD}


def fact(i, ep, session, claim):
    return {"id": i, "episode_id": ep, "session_id": session, "subject": "user",
            "canonical_subject": "user", "predicate": "sister_moves_to",
            "canonical_predicate": "sister_moves_to", "claim": claim, "valid_from": BEFORE,
            "valid_until": None, "expired_at": None, "recorded_at": BEFORE,
            "fact_kind": "world", "channel": "direct:e", "audience_set": AUD, "source": ""}


TURNS = [episode("ep-newest", SESSION, "Mara found a flat near the harbour.", LATER),
         episode("ep-held", SESSION, "My sister Mara moves to Hamburg in May.", HELD_AT),
         episode("ep-old", SESSION, "The plum tree in the garden needs pruning.", BEFORE)]


def context(phase, tier):
    c = {"recall_id": "r1", "memory_tier": tier, "recall_query": "What about Mara?",
         "recall_as_of": "2026-03-02T00:00:00Z", "recall_window_from": "",
         "recall_window_to": "", "audience_now": ["agent:a", "member:e"],
         "channel": "direct:e", "session_id": SESSION, "turn_id": "s-2#7"}
    if phase:
        c["mem_phase"] = phase
    return c


def reply(phase, tier, legs):
    return {"header": {"context": context(phase, tier),
                       "hop": {"operation": "bundle", "rows_affected": 2, "bundle_errors": 0}},
            "messages": [{"origin": "tool", "type": "tool_result", "id": i,
                          "text": json.dumps(rows)} for i, rows in legs],
            "results": [{"tool_call_id": i, "operation": "select"} for i, _ in legs]}


def ask(tier):
    return {"header": {"context": context("", tier), "hop": {"route": "in_query"}},
            "messages": [{"origin": "user", "type": "text", "text": "What about Mara?"}]}


def cases():
    soon = dict(fact("f-soon", "ep-held", SESSION, "Mara moves in May"),
                fact_kind="foresight", valid_until="2026-06-01T00:00:00Z")
    old = fact("f-old", "ep-old", SESSION, "the plum tree needs pruning")
    return {
        "tier0": reply("legs", "0", [("r-leg-episodes", TURNS), ("r-leg-beliefs", []),
                                     ("r-leg-foresight", [soon]), ("r-leg-mutes", [])]),
        "fan": reply("t1-fan", "1", [
            ("r-fan-kw-ep", TURNS + [episode("ep-elsewhere", OTHER,
                                             "Mara called me last week about the move.", LATER)]),
            ("r-fan-kw-fact", [fact("f-held", "ep-held", SESSION, "sister Mara moves to Hamburg"),
                               old]),
            ("r-fan-temporal", [old]), ("r-fan-mutes", []), ("r-fan-session", TURNS),
            ("r-fan-model", [])]),
        "ask0": ask("0"),
        "ask1": ask("1"),
    }


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: make_without_key.py <git rev of the recall before #1662>")
    rev = sys.argv[1]
    sha = subprocess.run(["git", "-C", ROOT, "rev-parse", rev], capture_output=True, check=True,
                         text=True).stdout.strip()
    cfg = json.loads(subprocess.run(["git", "-C", ROOT, "show", "%s:%s" % (sha, CONFIG)],
                                    capture_output=True, check=True, text=True).stdout)
    script = resolve(cfg["params"]["script_inline"])
    out = {"made_from": "%s:%s" % (sha, CONFIG), "cases": []}
    for name, doc in cases().items():
        got = run(script, dict(doc, params=cfg["params"]))
        out["cases"].append({"name": name, "input": doc, "output": normal(got)})
    with open(os.path.join(HERE, "without_key.json"), "w", encoding="utf-8") as fh:
        json.dump(out, fh, indent=1, sort_keys=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
