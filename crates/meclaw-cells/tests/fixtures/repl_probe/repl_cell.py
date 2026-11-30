# The test cell around the repl block (GH #1668): it plays the inserter that
# ./policy is in takt 2. One message = one op in body["op"] (feed, resume);
# caps, the gathered names, the dump directory (default: the first write path
# of the sandbox), the owner, the runtime version and the names the host
# answers for (params["repl"]["names"]: name -> {"call": true} | {"value": v};
# absent = no lookup callback) come from params["repl"],
# the clock from
# body["now"] (the host's clock, never the worker's). The block lives in the
# resident globals; the answer is the block's result under "result".
import json
import os
import sys

repl_cell_in = json.load(sys.stdin)
repl_cell_body = repl_cell_in.get("body", {})
repl_cell_params = repl_cell_in.get("params", {}).get("repl", {})
if "REPL_CELL_BLOCK" not in globals():
    repl_cell_write = (
        repl_cell_in.get("params", {})
        .get("sandbox", {})
        .get("filesystem", {})
        .get("write", [None])
    )
    REPL_CELL_BLOCK = ReplBlock(
        caps=repl_cell_params.get("caps"),
        dump_dir=repl_cell_params.get("dump_dir", repl_cell_write[0]),
        owner=repl_cell_params.get("owner", "repl"),
        version=repl_cell_params.get("version"),
        is_async=lambda name, names=frozenset(repl_cell_params.get("async_names", [])): (
            name in names
        ),
        lookup=(
            None
            if repl_cell_params.get("names") is None
            else lambda name, names=repl_cell_params["names"]: names.get(name)
        ),
    )
if "now" in repl_cell_body:
    REPL_CELL_BLOCK.clock = lambda now=repl_cell_body["now"]: now
else:
    REPL_CELL_BLOCK.clock = None

repl_cell_op = repl_cell_body.get("op")
repl_cell_sid = repl_cell_body.get("session", "s1")
if repl_cell_op == "feed":
    repl_cell_result = REPL_CELL_BLOCK.feed(repl_cell_sid, repl_cell_body["source"])
elif repl_cell_op == "resume":
    repl_cell_result = REPL_CELL_BLOCK.resume(
        repl_cell_sid,
        repl_cell_body["call_id"],
        value=repl_cell_body.get("value"),
        error=repl_cell_body.get("error"),
    )
elif repl_cell_op == "names":
    repl_cell_result = REPL_CELL_BLOCK.table(repl_cell_sid)
elif repl_cell_op == "ping":
    repl_cell_result = {"state": "done", "value": None, "output": ""}
elif repl_cell_op == "workers":
    repl_cell_result = {
        "held": REPL_CELL_BLOCK.workers(),
        "rebuilt": REPL_CELL_BLOCK.rebuilt,
    }
else:
    repl_cell_result = {
        "state": "failed",
        "kind": "unknown_op",
        "line": None,
        "text": repr(repl_cell_op),
    }

sys.stdout.write(
    json.dumps(
        {
            "op": repl_cell_op,
            "harness_pid": os.getpid(),
            "result": repl_cell_result,
            "messages": [],
        },
        default=repr,
    )
)
