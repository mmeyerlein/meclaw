"""The page-side settle of the hand-made CDP drivers (GH #1698).

Every CDP call of `display-scene-browser.mjs` is bounded by CALL_MS (10 s x the
lane factor), the marker of ONE round trip. The probes k7 and k8 used to wait on the
page itself, inside one `awaitPromise` evaluate, for up to HANG_MS (30 s) -- so under
load the shorter round-trip marker judged a probe that was still legitimately running
(`Runtime.evaluate did not answer within 10000 ms`, all ten Chromium cases of 744 in
gate 0f2ff67). `workshop/tools/lib/page-settle.mjs` starts such a wait on the page, keeps
its result in `window`, and collects it with short round trips under the HANG marker.

Pinned here, on node's virtual clock (`node:test` mock timers, never the wall clock):

  * a page whose result comes after CALL_MS but before HANG_MS is collected green,
  * one whose result never comes ends with a `HANG:` line naming the wait, at HANG_MS,
  * a HANG line says where the page stood (`settled` and the caller's state), never `null`,
  * a stage of a probe that hangs on the page (k8's shape) reaches its own named line:
    the outer marker is STAGED_MS (2 x HANG_MS), not HANG_MS (review cdpwait I1),
  * a page-side error is that error, never a HANG,
  * the same late page, awaited in ONE bounded call, is the old red (the finding itself),
  * k7 and k8 of the scene driver go through the settle, not through one long call.
"""

import json
import pathlib
import re
import shutil
import subprocess
import unittest

from scripts.tests import kit_time, private_tree, store_isolation

REPO = pathlib.Path(__file__).resolve().parents[2]
LIB = REPO / "workshop" / "tools" / "lib" / "page-settle.mjs"
SCENE = REPO / "workshop" / "tools" / "display-scene-browser.mjs"

# The drivers' markers, unscaled: one round trip, and a page that never gets there.
CALL_MS = 10_000
HANG_MS = 30_000

# A fake page in a `vm` context, and `evaluate` the way the drivers' `Cdp.send` bounds
# it: the page's answer raced against CALL_MS. Time is node's mock clock; the loop
# advances it in steps and lets the promise chains run between them.
HARNESS = r"""
import { mock } from "node:test";
import vm from "node:vm";
import { settle, STAGED_MS } from %(lib)s;
mock.timers.enable({ apis: ["setTimeout", "Date"], now: 0 });
const CALL_MS = %(call)d, HANG_MS = %(hang)d;
const page = vm.createContext({ setTimeout, clearTimeout, Date, JSON, Promise, String, Error });
page.window = page;
const evaluate = (expression) => new Promise((resolve, reject) => {
  const t = setTimeout(() => reject(new Error("Runtime.evaluate did not answer within " + CALL_MS + " ms")), CALL_MS);
  let r;
  try { r = vm.runInContext(expression, page); } catch (e) { clearTimeout(t); reject(e); return; }
  Promise.resolve(r).then((v) => { clearTimeout(t); resolve(v); }, (e) => { clearTimeout(t); reject(e); });
});
const PAGE = {
  late: "new Promise(function (done) { setTimeout(function () { done(JSON.stringify({k: 7})); }, 15000); })",
  never: "new Promise(function () {})",
  // k8's shape: stage 1 ends at 20 s, stage 2 never -- the page's own wait names it
  // after HANG from its own start (50 s), past HANG_MS from the probe's start.
  staged: "new Promise(function (done) { setTimeout(function () { var t0 = Date.now();"
    + " (function wait() { if (Date.now() - t0 > " + HANG_MS + ") {"
    + " done(JSON.stringify({hang: 'HANG: stage 2'})); return; } setTimeout(wait, 20); })(); }, 20000); })",
  throws: "new Promise(function (_, no) { setTimeout(function () { no(new Error('the probe broke')); }, 50); })",
};
const mode = process.argv[1];
page.ticks = 3;
const run = mode === "direct"
  ? evaluate(PAGE.late)
  : mode === "staged"
    ? settle(evaluate, PAGE.staged, { deadline: STAGED_MS, what: "the probe never settled" })
    : settle(evaluate, PAGE[mode], { deadline: HANG_MS, what: "the probe never settled",
                                     state: "({ticks: window.ticks})" });
let out;
run.then((v) => { out = { ok: v }; }, (e) => { out = { err: e.message, hang: !!e && e.name === "Hang" }; });
while (!out) {
  mock.timers.tick(50);
  await new Promise((r) => setImmediate(r));
}
console.log(JSON.stringify({ ...out, at: Date.now() }));
"""


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


def drive(mode):
    script = HARNESS % {"lib": json.dumps(LIB.as_uri()), "call": CALL_MS, "hang": HANG_MS}
    done = subprocess.run(["node", "--input-type=module", "-e", script, mode],
                          capture_output=True, text=True, timeout=2 * kit_time.HANG)
    if done.returncode != 0:
        raise AssertionError("node exit %d: %s" % (done.returncode, done.stderr[-800:]))
    return json.loads(done.stdout.strip().splitlines()[-1])


def needs_the_driver(case):
    """workshop/ never travels with the export: the one mechanism names what is read."""
    private_tree.require("workshop/tools/lib/page-settle.mjs",
                         "workshop/tools/display-scene-browser.mjs")
    if shutil.which("node") is None:
        case.skipTest("no node on this host")


class PageSettleTest(unittest.TestCase):

    def setUp(self):
        needs_the_driver(self)

    def test_a_result_after_call_ms_is_collected_green(self):
        got = drive("late")
        self.assertEqual({"k": 7}, json.loads(got.get("ok") or "null"), got)
        # Collected once the page had it, long before the HANG marker.
        self.assertGreaterEqual(got["at"], 15_000, got)
        self.assertLess(got["at"], HANG_MS, got)

    def test_a_result_that_never_comes_is_a_named_hang_at_hang_ms(self):
        got = drive("never")
        self.assertTrue(got.get("hang"), got)
        self.assertTrue(got["err"].startswith("HANG: the probe never settled"), got)
        self.assertGreaterEqual(got["at"], HANG_MS, got)

    def test_the_hang_line_says_where_the_page_stood(self):
        got = drive("never")
        self.assertIn('last state: {"settled":false,"page":{"ticks":3}}', got["err"], got)

    def test_a_stage_that_hangs_reaches_its_own_named_line(self):
        # k8 under STAGED_MS: the stage's HANG (50 s after the probe began) is the
        # verdict, not the outer marker (review cdpwait I1).
        got = drive("staged")
        self.assertFalse(got.get("hang"), got)
        self.assertEqual({"hang": "HANG: stage 2"}, json.loads(got.get("ok") or "null"), got)
        self.assertGreater(got["at"], HANG_MS, got)

    def test_a_page_error_is_that_error_not_a_hang(self):
        got = drive("throws")
        self.assertFalse(got.get("hang"), got)
        self.assertIn("the probe broke", got["err"], got)

    def test_one_bounded_call_on_the_same_page_is_the_old_red(self):
        got = drive("direct")
        self.assertIn("did not answer within %d ms" % CALL_MS, got.get("err", ""), got)
        self.assertEqual(CALL_MS, got["at"], got)


class SceneDriverUsesTheSettleTest(unittest.TestCase):
    """k7 and k8 wait on the page up to HANG_MS; neither may be one CDP call."""

    def setUp(self):
        needs_the_driver(self)

    def test_k7_and_k8_go_through_the_settle(self):
        src = SCENE.read_text(encoding="utf-8")
        self.assertIn('from "./lib/page-settle.mjs"', src)
        for probe in ("k7", "k8"):
            m = re.search(r"const %s(?:raw)? = (.{0,40})" % probe, src)
            self.assertIsNotNone(m, probe)
            self.assertIn("settled(", m.group(1), "%s is awaited in one CDP call: %s" % (probe, m.group(0)))

    def test_the_settle_marker_sits_over_the_page_stages(self):
        src = SCENE.read_text(encoding="utf-8")
        m = re.search(r"const settled = async[^;]*?settle\(evaluate, expression, \{([^}]*)\}", src, re.S)
        self.assertIsNotNone(m, "the settle wrapper of the scene driver")
        self.assertIn("deadline: STAGED_MS", m.group(1), m.group(0))
        self.assertIn("state: STATE", m.group(1), m.group(0))


if __name__ == "__main__":
    unittest.main()
