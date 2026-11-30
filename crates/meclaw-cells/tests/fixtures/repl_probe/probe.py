# The repl probe (GH #1667): a resident code cell that drives pydantic-monty
# under the sandbox the curator's window builder gets, and answers what the
# probe asks. It measures the means; it builds nothing of the REPL.
#
# One message = one op in body["op"]; the answer is the JSON object the script
# writes, with an empty "messages" list. Globals survive between messages
# (runner_mode resident): the pool, the sessions and the held snapshots.
import json
import os
import sys
import time

body = json.load(sys.stdin).get("body", {})
G = globals()
if "SESSIONS" not in G:
    POOL = None
    SESSIONS = {}
    SNAPS = {}


def describe(snap):
    import pydantic_monty as pm

    if isinstance(snap, pm.MontyComplete):
        return {"kind": "complete", "output": snap.output}
    if isinstance(snap, pm.NameLookupSnapshot):
        return {"kind": "name_lookup", "name": snap.variable_name}
    if isinstance(snap, pm.FunctionSnapshot):
        return {
            "kind": "os_call" if snap.is_os_function else "call",
            "name": str(snap.function_name),
            "args": list(snap.args),
        }
    return {"kind": type(snap).__name__}


def monty_error(e):
    return {"error": type(e).__name__, "message": str(e)}


def pool():
    global POOL
    import pydantic_monty as pm

    if POOL is None:
        POOL = pm.Monty(min_processes=1, max_processes=4)
        POOL.__enter__()
    return POOL


def open_session(name, limits=None, os_policy=None):
    s = pool().checkout(limits=limits, os_policy=os_policy)
    s.__enter__()
    SESSIONS[name] = s
    SNAPS.pop(name, None)
    return s


def children(pid):
    out = []
    for tid in os.listdir("/proc/%d/task" % pid):
        with open("/proc/%d/task/%s/children" % (pid, tid)) as f:
            out += [int(p) for p in f.read().split()]
    return out


def try_net():
    import socket

    try:
        socket.create_connection(("1.1.1.1", 53), timeout=2).close()
        return "connected"
    except OSError as e:
        return type(e).__name__


def try_write(path):
    try:
        with open(path, "w") as f:
            f.write("x")
        return "written"
    except OSError as e:
        return type(e).__name__


def run(code, name="main"):
    try:
        return {"value": SESSIONS[name].feed_run(code)}
    except Exception as e:  # a Monty error is an answer, never a crash
        return monty_error(e)


op = body.get("op")
wdir = body.get("dir", "")
out = {"op": op, "harness_pid": os.getpid()}

if op == "boot":
    import pydantic_monty as pm

    s = open_session("main")
    out["monty"] = pm.__version__
    out["worker_pid"] = s.worker_pid
    out["value"] = s.feed_run("1 + 1")
    out["net"] = try_net()
    out["write_inside"] = try_write(os.path.join(wdir, "probe-inside"))
    out["write_outside"] = try_write(
        os.path.join(os.path.dirname(wdir), "probe-outside")
    )
elif op == "open":
    s = open_session(
        body.get("name", "main"), body.get("limits"), body.get("os_policy")
    )
    out["worker_pid"] = s.worker_pid
elif op == "run":
    out.update(run(body["code"], body.get("name", "main")))
elif op == "start":
    name = body.get("name", "main")
    try:
        snap = SESSIONS[name].feed_start(body["code"])
        SNAPS[name] = snap
        out.update(describe(snap))
    except Exception as e:
        out.update(monty_error(e))
elif op == "resume":
    import pydantic_monty as pm

    name = body.get("name", "main")
    snap = SNAPS.pop(name)
    try:
        if isinstance(snap, pm.NameLookupSnapshot):
            nxt = snap.resume(value=body.get("value"))
        else:
            nxt = snap.resume({"return_value": body.get("value")})
        if not isinstance(nxt, pm.MontyComplete):
            SNAPS[name] = nxt
        out.update(describe(nxt))
    except Exception as e:
        out.update(monty_error(e))
elif op == "dump":
    name = body.get("name", "main")
    held = SNAPS.get(name)
    data = held.dump() if held is not None else SESSIONS[name].dump()
    with open(os.path.join(wdir, body["file"]), "wb") as f:
        f.write(data)
    out["bytes"] = len(data)
    out["mid_feed"] = held is not None
elif op == "load":
    name = body.get("name", "main")
    with open(os.path.join(wdir, body["file"]), "rb") as f:
        data = f.read()
    s = open_session(name)
    try:
        if body.get("mid_feed"):
            snap = s.load_snapshot(data)
            SNAPS[name] = snap
            out.update(describe(snap))
        else:
            s.load_session(data)
            out["kind"] = "idle"
    except Exception as e:
        out.update(monty_error(e))
elif op == "workers":
    out["workers"] = children(os.getpid())
elif op == "names":
    out.update(
        run(
            "[(k, type(v).__name__, len(repr(v))) for k, v in locals().items()]",
            body.get("name", "main"),
        )
    )
elif op == "timing":
    rows = []
    s = open_session("timing")
    for mib in body["mib"]:
        s.feed_run("blob = 'a' * (%d * 1024 * 1024)" % mib)
        t0 = time.perf_counter()
        data = s.dump()
        dump_ms = (time.perf_counter() - t0) * 1000
        fresh = open_session("timing_load")
        t0 = time.perf_counter()
        fresh.load_session(data)
        load_ms = (time.perf_counter() - t0) * 1000
        rows.append(
            {
                "mib": mib,
                "bytes": len(data),
                "dump_ms": round(dump_ms, 1),
                "load_ms": round(load_ms, 1),
                "len_after_load": fresh.feed_run("len(blob)"),
            }
        )
    out["rows"] = rows
else:
    out["error"] = "unknown op %r" % (op,)

out["messages"] = []
sys.stdout.write(json.dumps(out, default=repr))
