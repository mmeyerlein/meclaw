# ---- repl block (GH #1668) ----------------------------------------------
# The REPL core the curator's window builder takes in takt 2 (R-78-5, R-W3-2):
# one Monty session per conversation session, fed source runs to its end or to
# its first call out, and goes on with the host's answer. Every answer is one
# of three forms, each naming its feed by number:
#   {"state": "done",   "feed": n, "value": v, "output": text}
#   {"state": "waits",  "feed": n, "calls": [{"name", "args", "kwargs", "call_id"}, ...]}
#   {"state": "failed", "feed": n, "kind": k, "line": n | None, "text": t}
# A feed queued behind a held one answers "waits" with "behind": the held
# feed's number and the calls that feed waits on. Feeds that settle during
# another feed's op ride along under "then", in the order they ran.
# Caps are params (memory per session, compute per piece, calls out per feed,
# output size, concurrent workers, the age of a stale wait); the clock comes
# only from the inserter. Standard library and pydantic_monty only, and the
# one top-level name ReplBlock, because the block lands in ./policy, which
# runs as one file with -I.
#
# Persistence (order 2): after every op the session's file under dump_dir
# holds the dump of the last feed end ("base"), the dump of a held wait
# ("halt"), the queue and the record of every feed with its host answers
# (clock readings and call answers). A new child loads the file at first
# access; a dump of another runtime version is rebuilt by replaying the record,
# answers from the record, so no tool is called again. Only files this block
# wrote load (HMAC with a key the block keeps beside the dumps). A worker is
# held only by a running or waiting feed; a resting session is its file.
#
# Names (order 3): after every feed's end the block knows the session's name
# table, table(sid): name, kind, size (length of the repr), a one-line
# preview, the signature of a function, and what changed against the table
# before (bound, changed, released). A name on None is released (Monty has no
# del). A name the script does not bind is asked of the inserter's lookup
# callback: {"call": True} makes it a host function (its calls go out),
# {"value": v} binds it, None leaves it undefined (NameError in the script);
# the answers are recorded, so a rebuild asks no one.
#
# Error shapes ("failed" kind): the script's exception type (NameError,
# TypeError, SyntaxError, ...; line from the last traceback frame, text the
# message), a cap (memory_cap, time_cap, call_cap, output_cap), worker_crashed,
# lookup_failed (the callback raised), no_such_call (resume of an id that is
# not open), unknown_snapshot. worker_crashed, time_cap and lookup_failed lose
# the feed: the session stands on the dump of its last end.
#
# How takt 2 sets it in: this section, marker to marker, goes verbatim in
# front of the rest of ./policy's script (it binds no other top-level name and
# imports inside its methods). The inserter builds one ReplBlock per curator
# with caps, dump_dir (a write path of the sandbox), owner, version, clock,
# is_async and lookup, then drives it per message: feed(sid, source),
# resume(sid, call_id, value=... | error={"type", "message"}), table(sid),
# close(sid), workers(). No timer, no polling: only these calls move it.


class ReplBlock:
    """The REPL core: sessions, feed, resume, the three answer forms, caps,
    dump, load, rebuild, queue and workers."""

    # Defaults of the caps; the inserter's params override each key.
    # max_memory 16 MiB: montyprobe Q9 (about 0.17 s dump plus load at 16 MiB
    # against the 10 s A-timeout of ./policy). stale_secs: a wait the host
    # has not answered for this long (host clock) ends with an exception in
    # the script when the next feed of the session arrives.
    CAPS = {
        "max_memory": 16 * 1024 * 1024,
        "max_turn_secs": 2.0,
        "max_calls": 64,
        "max_output_bytes": 64 * 1024,
        "workers": 4,
        "stale_secs": 600.0,
    }

    # The fields of a session that its file carries.
    KEEP = (
        "sid",
        "monty",
        "base",
        "halt",
        "next",
        "feed",
        "open",
        "answers",
        "calls",
        "over",
        "out",
        "since",
        "queue",
        "record",
        "names",
        "digests",
        "changes",
        "sigs",
        "tabled",
        # The source of the feed in hand: the signatures of its functions
        # come from it at its end, also after a new child loaded a held wait
        # (review I1: without it, f lost its signature and stood as changed).
        "source",
        # The session's random seed: every worker of the session starts
        # random from it, so a rebuild draws what the first run drew (review
        # I2: worker entropy gave 0.0311, then 0.6963; the dump carries the
        # state past the first draw, measured).
        "seed",
    )

    def __init__(
        self,
        caps=None,
        clock=None,
        is_async=None,
        lookup=None,
        dump_dir=None,
        owner="repl",
        version=None,
    ):
        self.caps = dict(self.CAPS)
        self.caps.update(caps or {})
        # The host's clock: a callable giving epoch seconds. The worker's
        # clock never reaches a script (montyprobe Q10: os_policy call_host).
        self.clock = clock
        # Which called names answer later (gathered calls); the inserter knows.
        self.is_async = is_async or (lambda name: False)
        self.lookup = lookup
        # One file per owner (curator) and session under the sandbox's write
        # path; montyprobe Q11: the directory exists before the child spawns.
        self.dump_dir = dump_dir
        self.owner = owner
        # The runtime version a dump must match to load (default: the
        # installed pydantic_monty); another version is rebuilt by replay.
        self.version = version
        self.rebuilt = 0
        self.pool = None
        self.key = None
        # Live sessions only: those whose feed runs or waits on a worker.
        self.sessions = {}

    # -- files ---------------------------------------------------------------

    def _version(self):
        import pydantic_monty as pm

        return self.version or pm.__version__

    def _path(self, sid):
        import hashlib
        import os

        h = hashlib.sha256(str(sid).encode()).hexdigest()[:32]
        return os.path.join(self.dump_dir, "%s.%s.repl" % (self.owner, h))

    def _mac(self, data):
        import hashlib
        import hmac
        import os

        if self.key is None:
            path = os.path.join(self.dump_dir, ".%s.key" % self.owner)
            try:
                fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
                with os.fdopen(fd, "wb") as f:
                    f.write(os.urandom(32))
            except FileExistsError:
                pass
            with open(path, "rb") as f:
                self.key = f.read()
        return hmac.new(self.key, data, hashlib.sha256).hexdigest()

    def _write(self, st):
        import json
        import os

        if self.dump_dir is None:
            return
        body = json.dumps({k: st[k] for k in self.KEEP}, default=repr)
        path = self._path(st["sid"])
        with open(path + ".tmp", "w") as f:
            json.dump({"mac": self._mac(body.encode()), "body": body}, f)
        os.replace(path + ".tmp", path)

    def _read(self, sid):
        import hmac
        import json

        if self.dump_dir is None:
            return None
        try:
            with open(self._path(sid)) as f:
                env = json.load(f)
            body = env["body"]
            if not hmac.compare_digest(env["mac"], self._mac(body.encode())):
                return None
            saved = json.loads(body)
        except (OSError, ValueError, KeyError, TypeError):
            return None
        return saved if saved.get("sid") == sid else None

    # -- sessions and workers ------------------------------------------------

    def _pool(self):
        import pydantic_monty as pm

        if self.pool is None:
            self.pool = pm.Monty(min_processes=0, max_processes=self.caps["workers"])
            self.pool.__enter__()
        return self.pool

    def _checkout(self, st):
        # The workers cap: a session that needs a worker while all are held
        # sends the oldest waiting session to rest; its file holds its wait.
        live = [s for s in self.sessions.values() if s is not st and s["session"]]
        while live and len(live) >= self.caps["workers"]:
            self._rest(live.pop(0)["sid"])
        limits = {
            "max_memory": self.caps["max_memory"],
            "max_turn_duration_secs": self.caps["max_turn_secs"],
        }
        policy = {"datetime": "call_host", "random_start": {"seed": st["seed"]}}
        s = self._pool().checkout(limits=limits, os_policy=policy)
        s.__enter__()
        st["session"] = s

    def _drop_worker(self, st):
        s, st["session"], st["snap"] = st["session"], None, None
        if s is not None:
            try:
                s.__exit__(None, None, None)
            except Exception:
                pass

    def _rest(self, sid):
        st = self.sessions.pop(sid, None)
        if st is not None:
            self._drop_worker(st)

    def _blank(self, sid):
        import os

        return {
            "sid": sid,
            "monty": self._version(),
            "base": None,
            "halt": None,
            "next": 1,
            "feed": None,
            "open": {},
            "answers": {},
            "calls": 0,
            "over": False,
            "out": None,
            "since": None,
            "queue": [],
            "record": [],
            "names": [],
            "digests": {},
            "changes": {"bound": [], "changed": [], "released": []},
            "sigs": {},
            "tabled": None,
            "source": None,
            "seed": int.from_bytes(os.urandom(8), "big"),
            "session": None,
            "snap": None,
            "clocks": None,
            "lookups": None,
            "replay": False,
        }

    def _session(self, sid):
        st = self.sessions.get(sid)
        if st is not None:
            return st
        st = self._blank(sid)
        saved = self._read(sid)
        if saved is not None:
            st.update({k: saved[k] for k in self.KEEP if k in saved})
        self.sessions[sid] = st
        self._checkout(st)
        if saved is not None:
            self._load(st, saved)
        return st

    def _load(self, st, saved):
        import base64

        import pydantic_monty as pm

        if saved.get("monty") == self._version():
            try:
                if saved["halt"]:
                    snap = st["session"].load_snapshot(
                        base64.b64decode(saved["halt"]),
                        print_callback=self._printer(st),
                    )
                    mids = {o["mid"] for o in st["open"].values()}
                    if self._held(snap) <= mids:
                        st["snap"] = snap
                        return
                elif saved["base"]:
                    st["session"].load_session(base64.b64decode(saved["base"]))
                    return
                else:
                    return
            except (pm.MontyError, RuntimeError, ValueError):
                pass
        self._rebuild(st)

    def _held(self, snap):
        import pydantic_monty as pm

        if isinstance(snap, pm.FunctionSnapshot):
            return {snap.call_id}
        if isinstance(snap, pm.FutureSnapshot):
            return set(snap.pending_call_ids)
        return {None}

    def _rebuild(self, st):
        # Replay every recorded feed on a fresh worker with the recorded host
        # answers: same ids, same clock readings, no wait leaves the block.
        keep = {k: st[k] for k in ("queue", "next", "since")}
        record = st["record"]
        self._drop_worker(st)
        self._checkout(st)
        st.update(base=None, halt=None, feed=None, record=[], replay=True)
        try:
            for rec in record:
                self._start(
                    st,
                    rec["n"],
                    rec["feed"],
                    clocks=list(rec["clocks"]),
                    lookups=rec.get("lookups"),
                )
                for call_id, answer in rec["answers"]:
                    self._resume_now(st, call_id, answer)
        finally:
            st["replay"] = False
            st["clocks"] = None
            st["lookups"] = None
        st.update(keep)
        st["monty"] = self._version()
        self.rebuilt += 1

    def workers(self):
        """The worker pid each live session holds (resting ones hold none)."""
        return {
            sid: st["session"].worker_pid
            for sid, st in self.sessions.items()
            if st["session"] is not None
        }

    def close(self, sid):
        """Send a session to rest and give its worker back to the pool."""
        self._rest(sid)

    # -- feed and resume ----------------------------------------------------

    def feed(self, sid, source):
        """Run source in the session of sid to its end or its first call out;
        behind a held feed it waits in the session's queue."""
        st = self._session(sid)
        n = st["next"]
        st["next"] += 1
        st["queue"].append({"n": n, "feed": source})
        ran = []
        if st["snap"] is not None and self._stale(st):
            ran.append(self._end_stale(st))
        ran += self._pump(st)
        return self._settle(st, n, ran)

    def resume(self, sid, call_id, value=None, error=None):
        """Answer the open call call_id with a value or, given error
        ({"type", "message"}), with an exception in the script."""
        st = self._session(sid)
        if error is not None:
            answer = {
                "exc_type": error.get("type", "RuntimeError"),
                "message": error.get("message", ""),
            }
        else:
            answer = {"return_value": value}
        first = self._resume_now(st, call_id, answer)
        return self._settle(st, first.get("feed"), [first] + self._pump(st))

    def _settle(self, st, n, ran):
        mine = [r for r in ran if r.get("feed") == n]
        if mine:
            res = dict(mine[-1])
        else:
            held = self._waits(st)
            res = {
                "state": "waits",
                "feed": n,
                "behind": st["feed"],
                "calls": held["calls"],
            }
        then = [r for r in ran if r.get("feed") != n]
        if then:
            res["then"] = then
        self._persist(st)
        if st["snap"] is None:
            self._rest(st["sid"])
        return res

    def _persist(self, st):
        import base64

        if st["snap"] is not None:
            st["halt"] = base64.b64encode(st["snap"].dump()).decode()
        else:
            st["halt"] = None
        if st["record"] or st["queue"]:
            self._write(st)

    def _pump(self, st):
        ran = []
        while st["snap"] is None and st["queue"]:
            q = st["queue"].pop(0)
            ran.append(self._start(st, q["n"], q["feed"]))
        return ran

    def _stale(self, st):
        if self.clock is None or st["since"] is None:
            return False
        return float(self.clock()) - st["since"] >= self.caps["stale_secs"]

    def _end_stale(self, st):
        # A new feed never meets a hanging wait: every open call of the held
        # feed is answered with TimeoutError, the script may catch it; a call
        # it makes after that gets the same answer, until the feed ends.
        stale = {"exc_type": "TimeoutError", "message": "stale wait"}
        res = self._waits(st)
        while st["snap"] is not None and res["calls"]:
            res = self._resume_now(st, res["calls"][0]["call_id"], stale)
        return res

    def _start(self, st, n, source, clocks=None, lookups=None):
        import pydantic_monty as pm

        if st["replay"]:
            # The record decides: a feed recorded without the callback replays
            # without it, one recorded with it reads its recorded answers.
            lookups = list(lookups) if lookups is not None else None
        elif self.lookup is not None:
            lookups = None
        st.update(
            feed=n,
            calls=0,
            over=False,
            open={},
            answers={},
            since=None,
            out={"text": [], "bytes": 0, "cut": False},
            clocks=clocks,
            lookups=lookups,
            source=source,
        )
        asks = [] if (lookups is not None or self.lookup is not None) else None
        self._record(
            st,
            {"n": n, "feed": source, "clocks": [], "answers": [], "lookups": asks},
        )
        try:
            snap = st["session"].feed_start(source, print_callback=self._printer(st))
        except pm.MontyError as e:
            return self._step(st, self._failed(st, e))
        return self._step(st, self._drive(st, snap))

    def _resume_now(self, st, call_id, answer):
        import pydantic_monty as pm

        if st["snap"] is None or call_id not in st["open"]:
            return {
                "state": "failed",
                "feed": None,
                "kind": "no_such_call",
                "line": None,
                "text": "no open call %r in session %r" % (call_id, st["sid"]),
            }
        st["record"][-1]["answers"].append([call_id, answer])
        snap = st["snap"]
        mid = st["open"][call_id]["mid"]
        try:
            if isinstance(snap, pm.FunctionSnapshot) and snap.call_id != mid:
                # A gathered call answered while a plain call holds the feed:
                # kept until the futures are asked for.
                st["answers"][call_id] = answer
                return self._waits(st)
            st["snap"] = None
            st["open"].pop(call_id)
            if isinstance(snap, pm.FutureSnapshot):
                nxt = snap.resume({mid: answer})
            else:
                nxt = snap.resume(answer)
        except pm.MontyError as e:
            return self._step(st, self._failed(st, e))
        return self._step(st, self._drive(st, nxt))

    def _step(self, st, res):
        # The end of a feed: a lost one (worker gone, or a turn over its time,
        # after which Monty gives no heap guarantee) puts the session back on
        # the dump of the last end; any other end becomes the new base.
        import base64

        lost = res.pop("lost", False)
        if res["state"] == "waits":
            return res
        if lost:
            self._fall_back(st)
        else:
            st["base"] = base64.b64encode(st["session"].dump()).decode()
            # The table after the dump: whatever the probe leaves in the
            # worker is gone when the session next loads its base.
            self._tabulate(st)
        return res

    def _fall_back(self, st):
        import base64

        import pydantic_monty as pm

        n = st["feed"]
        st["record"] = [r for r in st["record"] if r["n"] != n]
        st.update(open={}, answers={}, halt=None, since=None)
        self._drop_worker(st)
        self._checkout(st)
        if st["base"]:
            try:
                st["session"].load_session(base64.b64decode(st["base"]))
                return
            except (pm.MontyError, RuntimeError, ValueError):
                pass
            self._rebuild(st)

    def _drive(self, st, snap):
        """Answer what the block answers itself; stop at the first call out."""
        import pydantic_monty as pm

        n = st["feed"]
        try:
            while True:
                if isinstance(snap, pm.MontyComplete):
                    st["snap"] = None
                    if st["over"]:
                        return self._cap(
                            st,
                            "call_cap",
                            "call cap %d exceeded" % self.caps["max_calls"],
                        )
                    return {
                        "state": "done",
                        "feed": n,
                        "value": snap.output,
                        "output": "".join(st["out"]["text"]),
                    }
                if isinstance(snap, pm.FunctionSnapshot) and snap.is_os_function:
                    snap = self._os_call(st, snap)
                    continue
                if isinstance(snap, pm.NameLookupSnapshot):
                    snap = self._lookup(st, snap)
                    if isinstance(snap, dict):
                        return snap
                    continue
                if isinstance(snap, pm.FunctionSnapshot) and self._asking(st):
                    unknown = self._unknown_call(st, snap)
                    if isinstance(unknown, dict):
                        return unknown
                    if unknown is not None:
                        snap = unknown
                        continue
                if isinstance(snap, pm.FunctionSnapshot):
                    st["calls"] += 1
                    if st["over"] or st["calls"] > self.caps["max_calls"]:
                        # Over the cap: every further call raises in the
                        # script until the feed ends; the feed then fails.
                        st["over"] = True
                        snap = snap.resume(
                            {
                                "exc_type": "RuntimeError",
                                "message": "call cap %d exceeded"
                                % self.caps["max_calls"],
                            }
                        )
                        continue
                    # The block's own call ids (feed.call): the same in a
                    # replay and after a load, whatever ids the worker uses.
                    cid = "%d.%d" % (n, st["calls"])
                    st["open"][cid] = {
                        "name": str(snap.function_name),
                        "args": list(snap.args),
                        "kwargs": dict(snap.kwargs),
                        "call_id": cid,
                        "mid": snap.call_id,
                    }
                    if self.is_async(str(snap.function_name)):
                        snap = snap.resume({"future": ...})
                        continue
                    return self._halt(st, snap)
                if isinstance(snap, pm.FutureSnapshot):
                    by_mid = {o["mid"]: c for c, o in st["open"].items()}
                    ready = {}
                    for mid in snap.pending_call_ids:
                        cid = by_mid.get(mid)
                        if cid in st["answers"]:
                            ready[mid] = st["answers"].pop(cid)
                            st["open"].pop(cid, None)
                    if ready:
                        snap = snap.resume(ready)
                        continue
                    return self._halt(st, snap)
                return self._cap(st, "unknown_snapshot", type(snap).__name__)
        except pm.MontyError as e:
            return self._failed(st, e)

    def _halt(self, st, snap):
        st["snap"] = snap
        if not st["replay"]:
            st["since"] = float(self.clock()) if self.clock is not None else None
        return self._waits(st)

    def _waits(self, st):
        import pydantic_monty as pm

        snap = st["snap"]
        if isinstance(snap, pm.FutureSnapshot):
            by_mid = {o["mid"]: c for c, o in st["open"].items()}
            ids = [by_mid[m] for m in snap.pending_call_ids if m in by_mid]
        else:
            ids = list(st["open"])
        # In call order, so a loaded wait reads as the one that was dumped.
        ids.sort(key=lambda i: int(i.split(".")[1]))
        calls = [
            {k: v for k, v in st["open"][i].items() if k != "mid"}
            for i in ids
            if i not in st["answers"]
        ]
        return {"state": "waits", "feed": st["feed"], "calls": calls}

    def _os_call(self, st, snap):
        # Under os_policy datetime call_host every clock of the sandbox asks
        # here: the time module as 'time.time' (epoch seconds, pydantic_monty
        # TimeCaller), datetime.now and date.today on their own names. Only
        # the inserter's clock answers them; a replay reads the recorded value.
        import datetime

        name = str(snap.function_name)
        if name not in ("time.time", "datetime.now", "date.today"):
            return snap.resume_not_handled()
        if st["clocks"] is not None:
            now = st["clocks"].pop(0) if st["clocks"] else None
        else:
            now = float(self.clock()) if self.clock is not None else None
        st["record"][-1]["clocks"].append(now)
        if now is None:
            return snap.resume({"exc_type": "RuntimeError", "message": "no host clock"})
        if name == "time.time":
            return snap.resume({"return_value": now})
        tz = snap.args[0] if snap.args else None
        at = datetime.datetime.fromtimestamp(now, tz or datetime.timezone.utc)
        if tz is None:
            at = at.replace(tzinfo=None)
        if name == "date.today":
            return snap.resume({"return_value": at.date()})
        return snap.resume({"return_value": at})

    # -- hooks ----------------------------------------------------------------

    def _record(self, st, entry):
        # The replay record: one entry per feed with its host answers; it
        # travels in the session's file and rebuilds a session by replay.
        st["record"].append(entry)

    # -- names the script does not bind ---------------------------------------

    def _asking(self, st):
        return st["lookups"] is not None if st["replay"] else self.lookup is not None

    def _ask(self, st, name):
        """The inserter's answer for a name the script does not bind:
        {"call": True} (a host function: calls go out), {"value": v} (bound
        to v, JSON) or None (unknown). Recorded, so a rebuild asks no one."""
        if st["replay"]:
            ans = st["lookups"].pop(0)[1] if st["lookups"] else None
        else:
            ans = self.lookup(name)
            ans = dict(ans) if isinstance(ans, dict) else None
        st["record"][-1]["lookups"].append([name, ans])
        return ans

    def _lookup(self, st, snap):
        # A name used as a value (a call to an unbound name arrives as a
        # FunctionSnapshot, see _unknown_call). Without a callback every such
        # name is undefined (NameError in the script).
        name = str(snap.variable_name)
        if snap.object_id is not None or not self._asking(st):
            return snap.resume()
        try:
            ans = self._ask(st, name)
        except Exception as e:
            return self._lookup_failed(st, snap, name, e)
        if ans is None:
            return snap.resume()
        if ans.get("call"):
            return snap.resume(value=self._host_function(name))
        return snap.resume(value=ans.get("value"))

    def _unknown_call(self, st, snap):
        # A call the block would send out: only names the inserter calls
        # host functions go; any other raises in the script (Monty sends a
        # call to an unbound name out as a FunctionSnapshot, measured).
        name = str(snap.function_name)
        try:
            ans = self._ask(st, name)
        except Exception as e:
            return self._lookup_failed(st, snap, name, e)
        if ans is not None and ans.get("call"):
            return None
        if ans is None:
            exc = {"exc_type": "NameError", "message": "name %r is not defined" % name}
        else:
            exc = {"exc_type": "TypeError", "message": "%r is not a function" % name}
        return snap.resume(exc)

    def _host_function(self, name):
        # Bound for a name used as a value: a call to it leaves the sandbox
        # under its own name (Monty names the call after __name__, measured).
        def host(*args, **kwargs):
            raise RuntimeError("a host function runs on the host")

        host.__name__ = host.__qualname__ = name
        return host

    def _lookup_failed(self, st, snap, name, e):
        # The callback broke: the feed fails and is lost (the worker holds a
        # question no one answers); the session goes back on its base.
        st["snap"] = None
        pos = getattr(snap, "position", None)
        line = None
        if pos is not None and st.get("source") is not None:
            line = st["source"][: pos.start].count("\n") + 1
        return {
            "state": "failed",
            "feed": st["feed"],
            "kind": "lookup_failed",
            "line": line,
            "text": "%s for %r: %s" % (type(e).__name__, name, e),
            "lost": True,
        }

    # -- the name table ------------------------------------------------------

    # One line per top-level name; Monty has no getsizeof, the size is the
    # length of the repr (OR-w3.montyprobe.1), and no globals(): locals() at
    # the top level lists them (montyprobe Q7). hash(repr) tells a changed
    # value; it is the same across workers (measured).
    PROBE = (
        "[(k, type(v).__name__, len(repr(v)), repr(v)[:%d], hash(repr(v)))"
        " for k, v in locals().items()]"
    )
    PREVIEW = 80

    def _signatures(self, source):
        # Monty functions carry no __code__ or __defaults__ (measured), so the
        # signature comes from the fed source: top-level def and name = lambda.
        import ast
        import hashlib

        try:
            tree = ast.parse(source)
        except (SyntaxError, ValueError):
            return {}
        sigs = {}
        for node in tree.body:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                name, args, ret = node.name, node.args, node.returns
            elif (
                isinstance(node, ast.Assign)
                and len(node.targets) == 1
                and isinstance(node.targets[0], ast.Name)
                and isinstance(node.value, ast.Lambda)
            ):
                name, args, ret = node.targets[0].id, node.value.args, None
            else:
                continue
            sig = "%s(%s)" % (name, ast.unparse(args))
            if ret is not None:
                sig += " -> " + ast.unparse(ret)
            if isinstance(node, ast.AsyncFunctionDef):
                sig = "async " + sig
            src = ast.get_source_segment(source, node) or sig
            sigs[name] = [sig, hashlib.sha256(src.encode()).hexdigest()[:16]]
        return sigs

    def _probe(self, st):
        import pydantic_monty as pm

        no = {"exc_type": "RuntimeError", "message": "no calls in the name table"}
        snap = st["session"].feed_start(
            self.PROBE % (self.PREVIEW * 2), print_callback=lambda stream, text: None
        )
        # A repr that calls out or looks up gets an exception, never the host.
        while not isinstance(snap, pm.MontyComplete):
            if isinstance(snap, pm.NameLookupSnapshot):
                snap = snap.resume()
            elif isinstance(snap, pm.FutureSnapshot):
                snap = snap.resume({m: no for m in snap.pending_call_ids})
            else:
                snap = snap.resume(no)
        return snap.output

    def _tabulate(self, st):
        """The names after a feed's end and what changed against the table
        before. A name on None is released (Monty has no del)."""
        import pydantic_monty as pm

        st["sigs"].update(self._signatures(st.get("source") or ""))
        try:
            rows = self._probe(st)
        except pm.MontyError:
            # A repr over a cap or broken: the table stays the one before.
            return
        names, digests = [], {}
        for name, kind, size, preview, h in rows:
            if kind == "NoneType":
                continue
            sig = st["sigs"].get(name) if kind == "function" else None
            row = {
                "name": name,
                "kind": kind,
                "size": size,
                "preview": (preview.splitlines() or [""])[0][: self.PREVIEW],
            }
            if sig:
                row["signature"] = sig[0]
            names.append(row)
            digests[name] = [kind, h, sig[1] if sig else None]
        before = st["digests"]
        st["changes"] = {
            "bound": sorted(k for k in digests if k not in before),
            "changed": sorted(
                k for k in digests if k in before and list(before[k]) != digests[k]
            ),
            "released": sorted(k for k in before if k not in digests),
        }
        st["names"] = sorted(names, key=lambda r: r["name"])
        st["digests"] = digests
        st["tabled"] = st["feed"]

    def table(self, sid):
        """The name table of a session after its last ended feed: {"feed",
        "names": [{name, kind, size, preview, signature?}], "changes":
        {bound, changed, released}}. A resting session answers from its
        file; no worker is taken."""
        st = self.sessions.get(sid) or self._read(sid) or self._blank(sid)
        return {
            "feed": st.get("tabled"),
            "names": st.get("names", []),
            "changes": st.get("changes", {}),
        }

    def _cap(self, st, kind, text):
        st["snap"] = None
        st["open"] = {}
        return {
            "state": "failed",
            "feed": st["feed"],
            "kind": kind,
            "line": None,
            "text": text,
        }

    def _failed(self, st, e):
        import pydantic_monty as pm

        st["snap"] = None
        st["open"] = {}
        st["answers"] = {}
        if isinstance(e, pm.MontyCrashedError):
            return {
                "state": "failed",
                "feed": st["feed"],
                "kind": "worker_crashed",
                "line": None,
                "text": str(e),
                "lost": True,
            }
        line = None
        text = str(e)
        kind = type(e).__name__
        if isinstance(e, (pm.MontyRuntimeError, pm.MontySyntaxError)):
            tb = e.traceback()
            if tb:
                line = tb[-1].line
            text = e.display("msg")
            kind = type(e.exception()).__name__
        lost = False
        # Caps fail as Monty errors the script never sees (montyprobe Q8);
        # the block names them as caps.
        if st["out"] is not None and st["out"]["cut"]:
            kind = "output_cap"
            text = "output cap %d bytes exceeded" % self.caps["max_output_bytes"]
        elif kind == "MemoryError" and "memory limit" in text:
            kind = "memory_cap"
        elif kind == "TimeoutError" and "time limit" in text:
            kind = "time_cap"
            lost = True
        res = {
            "state": "failed",
            "feed": st["feed"],
            "kind": kind,
            "line": line,
            "text": text,
        }
        if lost:
            res["lost"] = True
        return res

    def _printer(self, st):
        # An exception raised here ends the feed as a Monty error (measured:
        # MontyRuntimeError "Exception: ..."); the flag names it output_cap.
        cap = self.caps["max_output_bytes"]

        def printer(stream, text):
            out = st["out"]
            size = len(text.encode())
            if out["bytes"] + size > cap:
                out["cut"] = True
                raise RuntimeError("output cap")
            out["bytes"] += size
            out["text"].append(text)

        return printer


# ---- end repl block --------------------------------------------------------
