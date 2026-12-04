# `dispatcher@1.7.0`

The fan-**out** half of a tool loop, as one `code` cell -- no new cell type, no Rust.
Its counterpart is the fan-**in**: [`collector`](../collector/), which assembles the
round and re-enters the brain. Splitting the two is the point (`R-OS-2`): routing a call
to a tool and assembling a context window are different jobs, and a cell that did both
would be the monolith the DSL exists to avoid.

A brain answers a turn in one of two ways. It says something final, or it asks for tools
-- possibly several in one answer, in **one bundle**. This cell turns that bundle into
messages a graph can route.

## What it delivers

- **One message per call, addressed by NAME.** A call leaves carrying `hop.tool_name`
  and `hop.tool_call_id`. Which cell answers to `web_search` is a
  question for an edge condition, never for this cell: no tool list, no map of the tree,
  nothing to update when a tool is added.
- **The window the result is read in.** Since `1.2.3` a call also carries the brain's
  `hop.input_soft` when the brain stamped one on the answer that asked for it
  ([#1085](https://github.com/mmeyerlein/meclaw/issues/1085)): the window of the model that
  reads the result, in tokens, from its catalogue row. A tool cuts its result to its share
  of that window and marks the cut. A hop lives for one emission, and this cell emits anew,
  so until `1.2.3` the stamp ended here and every tool behind a dispatcher answered whole.
  Nothing else of the brain's hop rides on.
- **Family calls, unfolded** ([#1245](https://github.com/mmeyerlein/meclaw/issues/1245)).
  A collector that folds its menu shows the model one tool per family, `F` with
  `{op, args}`; every answerer stays flat and keeps its single-op name. A call whose
  arguments are **exactly** `{op, args}` leaves as `F_op` with `args` alone as its
  arguments, so nothing downstream learns that a fold existed -- the rights an answerer
  checks per op and every edge keyed on `hop.tool_name` see what they saw before. A tool
  with an `op` of its own beside other keys (`file{op, path}`) is not a family call and
  leaves as it came. Unfolding runs before the async and handoff classes are read, so both
  are declared for the single op (`web_research`, not `web`). Since
  [#1260](https://github.com/mmeyerlein/meclaw/issues/1260) `{op}` **alone** unfolds as
  `{op, args: {}}`: the hint level of a family shows the model the schema `{op}` and nothing
  else, and until then every call made under it, `help` included, left as tool `F` and
  dead-lettered. Since the same issue `op` beside an `args` object unfolds whatever else
  rides along: the other keys stay behind, named on one stderr line
  (`dispatcher: family call <id> … dropped key(s) beside op and args: <keys>`), and only
  `args` travels. A model logged `web {op, args, id}`, and the stray `id` had kept the call
  folded -- the tools hive answered `unknown_tool`. Since
  [#1341](https://github.com/mmeyerlein/meclaw/issues/1341) the op may stand **inside**
  `args` as well: `F{args: {op, …}}` (no usable `op` beside `args`) leaves as `F_op` with
  the other keys of `args` as its arguments -- a small model wrote `web {args: {op: search,
  query}}`. A call under a folded name that names no op at either level has no answerer
  (the family shadows a single tool of its name) and is answered in place as
  `malformed_tool_call`, the text naming the missing `op`, instead of reaching the tools
  hive as `F` and coming back `unknown_tool`. Since
  [#1360](https://github.com/mmeyerlein/meclaw/issues/1360) `args` given as a JSON
  **string** holding the object (`F{op, args: "{\"question\": …}"}`, a small model's slip
  measured three times in a row) is unpacked once before the rules above, named on one
  stderr line (`dispatcher: family call <id> … args_double_decoded`); a string that
  holds a string again is not unpacked and the call takes the path of every call whose
  `args` are no object.
- **A flat tool's arguments leave a family hull once.** A model shown families that all
  take `{op, args}` may write a flat tool the same way: `weather {args: "{\"place\": …}",
  op: weather}` was measured, the tool refused it `invalid_input` and the curator spent a
  brain round per call. Since [#1416](https://github.com/mmeyerlein/meclaw/issues/1416) a
  call outside the fold and outside the hint level whose arguments are exactly `{args}` or
  `{args, op}` with `op` the tool's own name, `args` an object or the JSON string of one,
  leaves under its name with the inner object as its arguments, named on one stderr line
  (`dispatcher: tool call <id> … args_unwrapped`). Any other key beside the two,
  an `op` naming something else, or a string inside the string leaves as it came; the rule
  reads the shape, never a list of tool names.
- **Only a folded family unfolds.** The shape alone proves nothing: a tool outside the fold
  may take an `op` and an `args` object of its own. The collector names the families of its
  folded menu on every `curate` seam (`hop.tools_folded`), the composite's curate edge lifts
  them into the context (`context.tools_folded`), and a call unfolds only under one of
  those names. Without the key -- a composite that does not fold -- nothing unfolds. A
  composite that turns `fold_tools` on draws the lift on its curate edge
  (`"tools_folded": "has(hop.tools_folded) ? hop.tools_folded : ''"`), as talky and cogny do.
- **help, answered in place.** `F{op: "help", args}` goes to no answerer: it comes back at
  once on the `result` lane, `hop.help_for` naming the family and the request (`args`, e.g.
  `{"op": "read"}`) as the `tool_result` text. It is not an error and carries no
  `error_code`; the collector fills the answer from its menu store. The same holds for a tool
  the collector keeps at hint level for its own `op` (`hint_own_op`, #1272): `T{op: "help"}`
  under a name of `context.tools_hinted` comes back with `hop.help_for` naming the tool and the
  other keys as the request; every other op of it leaves for its answerer as it came.
- **The expectation set first.** The assistant turn goes to the fan-in *before* any tool
  message leaves (PLAIN order). A tool that answers in a millisecond can otherwise report
  a result for a round the collector has not been told about yet.
- **A budget that answers instead of dropping.** A bundle above `max_calls`
  runs no tool at all -- and every expected `tool_call_id` still gets a reply, a synthetic
  error `tool_result`. The round stays fan-in-complete, so the brain sees the refusal and
  has to respond to it. A silently dropped call would stall the fan-in until the TTL runs
  out, and TTL expiry emits **nothing** towards the surface.
- **A final answer, passed through.** `finish_reason == 'stop'` leaves on its own lane,
  unchanged -- and since `1.2.1` so does a completion cut on `length` without a tool call
  ([#842](https://github.com/mmeyerlein/meclaw/issues/842)): its partial text is the answer,
  `hop.finish_reason = 'length'` stays on it, and whoever reads the lane can mark it as cut.
  Until `1.2.1` such a completion left **nothing** -- no answer, no error, no line on stderr --
  which from the outside looks exactly like a hang. Since `1.2.2` a body slot `sidecar_raw`
  the answer arrived with leaves with it, untouched ([#871](https://github.com/mmeyerlein/meclaw/issues/871)):
  the block a sidecar splitter cut out of the answer, which the collector keeps for the window.
  The cell rebuilds the answer's body, and until `1.2.2` that rebuild dropped the slot.
  The sentence next to a bundle carries the slot the same way when the round arrived with
  one (a splitter's block for text said beside a call).
- **A sentence next to the bundle, delivered at once.** One brain response may carry
  `content` **and** `tool_calls`. The text leaves on the `answer` lane while the calls keep
  running: the turn ends with "one moment, I am asking" instead of with silence, and no
  second inference is spent on saying so.

  **Whether it carries `hop.interim = "1"` depends on the bundle beside it**
  ([#378](https://github.com/mmeyerlein/meclaw/issues/378)). `interim` is a promise that a
  final answer follows, so it is set only when one is actually coming: a **non-async** call
  re-enters the brain with its result, and a **handoff** call takes the turn with it. An
  **async non-handoff** call is fire-and-forget and the model still owes this turn an
  answer -- so when every call in the bundle is one of those, the sentence **is** the final
  answer and goes out unmarked. **Correction:** this was marked `interim` unconditionally,
  which left every such turn with an interim answer and no final one, forever -- 10 of 12
  measured rounds under the shipped contract, because that mixed shape is exactly what an
  async tool description asks a model to produce.

  **And whether it leaves at all depends on there being a channel**
  ([#539](https://github.com/mmeyerlein/meclaw/issues/539)). `interim` promises a reader
  that the real answer follows -- so it is only a promise where somebody reads it. An
  **advisor core has no channel**: its answer lane is the *advice* lane of the voice that
  asked, and an interim arriving there is filed as an advice, verbalised to the user, and
  sometimes answered with a fresh consultation -- which the core answers with its next
  interim. Measured on a live colony: 11 of 26 answers one core put on that lane were
  interim, and all 11 came back at the surface as advice; one user turn produced thirteen
  messages. So `interim` is a knob, default **on**, and a brain without a channel turns it
  off. The final sentence is untouched by it: where nothing is waited for, that sentence
  **is** the answer of the turn.
- **An async tool class that opens no expectation.** Names listed in
  `async_tools` are classified here -- this cell is the only one that ever sees
  the whole bundle -- and their `tool_call_id`s ride out on `hop.async_calls`. The fan-in
  reads that and waits for the *other* calls only, so a tool that thinks for minutes never
  races the round's idle window.
- **A handoff class on top of it, which also ends the turn.** Names listed in
  `handoff_tools` are async *and* say that the answer comes from a **later
  turn** -- an advisor's event, an escalation re-entering the seam. Their ids ride out on
  `hop.handoff_calls` beside `hop.async_calls`, and the fan-in files the round they leave
  behind as over even when no sentence stood beside the bundle. An async call that is *not*
  a handoff is fire-and-forget: the model still owes this turn an answer
  ([#372](https://github.com/mmeyerlein/meclaw/issues/372)).

## The cell

| cell | type | what it holds |
|---|---|---|
| the template root | `code` | the whole split: lanes, the budget, the OpenAI-form unwrap. No state, no `cell.db`. |

This is a single-cell template (one cell of one cell type, the smallest `config.json` that starts it, and a README that explains its declarations): instantiate it under any name --
`split` and `dispatch` are the usual ones -- and the instance IS the cell.

```bash
curl -s -X POST http://127.0.0.1:PORT/colony/mutations -H 'Content-Type: application/json' \
  -d '{"scope":"/agent","ctx":{},"diff":{
        "add_nodes":[{"name":"split","template":"dispatcher"}],
        "add_edges":[ ... the routes below, in the SAME mutation ... ]}}'
```

## Ports

Entry is the brain's output; there is one lane in and four out, all on `hop.route`.

| route | to | what travels |
|---|---|---|
| `calls` | the collector's `in_calls` port | the assistant turn **verbatim** (all of it, a text turn next to the calls included) -- the expectation set of the round. `hop.call_count` sizes it (the number of `tool_call` turns in the bundle, as a string), `hop.async_calls` names the ids the fan-in must not wait for |
| `tool` | one tool cell per name | one `tool_call` turn with the **raw arguments** (a family call: `F_op` and its inner `args`); `hop.tool_name` selects the cell, `hop.tool_call_id` correlates the result, `hop.input_soft` (since `1.2.3`, when the brain stamped one) is the window the result is read in |
| `result` | the collector's `in_tool` port | a synthetic error `tool_result` for a call that will never run; `hop.error_code` says which kind -- or a family's `help` call, `hop.help_for` naming the family and the request as its text |
| `answer` | the collector's `in_answer` port, or the reply sink | the brain's final turn, `hop.finish_reason` carried along -- **or**, with `hop.interim = "1"`, the sentence that stood next to a bundle, or a sentence without a bundle whose caller marked it `context.interim = "1"` (GH #1260: the bridge beside a required tool call, whose round goes on with the result; with `interim` off it does not leave, like any interim; with `interim` `stamped` a sentence next to a waited call leaves only in a round with that stamp or a delegated one, GH #1714). A sentence without a bundle whose caller marked it `context.interim = "tool"` -- the required call itself, answered without its call -- does not leave at all: on the fast way such prose made the answer up, and the caller (the curator) gives the round to the conversation model. Since `1.2.2` the body slot `sidecar_raw` travels with a final answer when the answer arrived with one: the block a sidecar splitter cut out of it, passed through untouched so the collector can keep it for the window ([#871](https://github.com/mmeyerlein/meclaw/issues/871)) -- and with the sentence next to a bundle, when the round carried one. This cell reads none of it. **Silence** (GH #1305): an answer to an inner turn (`context.inner_source` set) of nothing but whitespace and no sidecar text carries `hop.silent` -- `"1"` with the knob `conversation_events` on, `"0"` off (then with one stderr line); every other answer carries no `silent`, a person's empty answer included |

The tool lanes guard the key they discriminate on:

```json
{ "from": "./dispatcher", "to": "./collect",
  "condition": "has(hop.route) && hop.route == 'calls'",
  "modifier": {"set_hop": {"route": "'in_calls'"}} },
{ "from": "./dispatcher", "to": "./collect",
  "condition": "has(hop.route) && hop.route == 'result'",
  "modifier": {"set_hop": {"route": "'in_tool'"}} },
{ "from": "./dispatcher", "to": "./search",
  "condition": "has(hop.tool_name) && hop.tool_name == 'web_search'" },
{ "from": "./dispatcher", "to": "./shell",
  "condition": "has(hop.tool_name) && hop.tool_name == 'bash'" }
```

The collector endpoint is the **hive**, never a cell inside it: `collector` is sealed
(`params.ports: []`), so an edge naming `./collect/assemble` in a mutation is refused with
`hive_port_boundary`. Nothing is lost by dropping the segment -- the `set_hop` already names
the lane, and the lane is what the hive dispatches on.

The `has()` is not decoration: `hop` is single-hop, so the `calls`, `result` and `answer`
emissions carry no `tool_name` at all. A bare `hop.tool_name == 'web_search'` does not
evaluate to `false` on those, it **errors** (CEL semantics) and the substrate skips the
edge with a log line per lane per message. Same rule as everywhere else --
[`docs/store-backed-tool-loop.md`](../../docs/store-backed-tool-loop.md).

## Knobs

**Since `1.2.0` all four knobs of this cell are params, not environment
variables** ([#138](https://github.com/mmeyerlein/meclaw/issues/138); the
`collector@1.2.0` migration
([#136](https://github.com/mmeyerlein/meclaw/issues/136)) is the reference
pattern). Each one stands in the `params` block, is declared in
`contract.settings`, and is the same value in both places plus as the fallback
literal inside the script -- a test pins the three against each other. Defaults
are bit-identical to the environment form they replace.

**What this buys, and it is the whole point here.** A substitution token resolved
out of `.env` was colony-GLOBAL, and this template is instantiated MORE THAN ONCE
in a single agent: `talky` has one dispatcher, `cogny` has another, `builder` a
third. Under the old form the asking surface and the answering core shared one
tool class list, which is exactly the thing they must not share -- a
`consult_cogny` handoff belongs on the asking side and nowhere else. An
`override_params` entry can now name the knob per cell, which it could not before
(only a key a cell carries under `params` may be named,
[#294](https://github.com/mmeyerlein/meclaw/issues/294)).

| param | default | meaning |
|---|---|---|
| `max_calls` | `16` | per-answer call budget. **At** the cap the bundle runs; one call over it, the bundle is refused **as a whole** and every id is answered with `call budget exceeded`. |
| `async_tools` | `""` | tool names that answer on a lane of their own instead of inside the round, as a JSON array or as one comma-separated string. Empty = no call is ever async. |
| `handoff_tools` | `""` | tool names whose call ends the **turn**, because the answer comes from a later one. Same two forms. Naming a tool here declares it async as well -- the two lists are unioned. Empty = every async call is fire-and-forget. In both lists an entry ending in `*` names a family by its prefix (`consult_*`, GH #1312: the handoff offer of an app the builder installs after the level was written); a bare `*` names nothing. |
| `interim` | `"1"` | whether a sentence standing next to a bundle leaves as an **interim** answer ([#539](https://github.com/mmeyerlein/meclaw/issues/539)). Off (`""`, `0`, `false`, `no`) the brain behind this cell has no channel, and the sentence does not leave the cell at all -- so it never reaches the window either, because the `calls` lane's text is dropped by the fan-in on the ground that the answer lane wrote it. A sentence nobody could hear was never said. `stamped` ([#1714](https://github.com/mmeyerlein/meclaw/issues/1714)) is on with one exception: next to a **waited** call (non-async or handoff) the sentence leaves only when the round carries the bridge stamp `context.interim = "1"`; without it the sentence is dropped as under off, and one stderr line `dispatcher: interim_dropped turn <turn_id> length <chars>` marks it -- never with the text. A delegated round (`context.delegation_id`, the telephone) behaves as under on. A **final** sentence is unaffected. |
| `conversation_events` | `"0"` | GH #1305: whether an inner turn answered with silence gets a receipt. Nothing is said either way; `"1"` marks the answer `silent: "1"` and the composite lets `inner_silent` out of its rim, the shipped `"0"` marks it `silent: "0"`, the fan-in only ends the round, and a stderr line is all that is said |

```json
"override_params": {
  "talky/dispatcher": {"handoff_tools": ["consult_cogny"]},
  "cogny/dispatcher": {"interim": "", "max_calls": 8}
}
```

A knob set to `null` or to whitespace means "not configured" and falls back to
the shipped default -- except `interim`, where a blank string is the VALUE that
switches the channel promise off. A name list that is neither a string nor an
array is read as EMPTY rather than half-read: a declaration that lost half its
names would leave a fan-in waiting for a call that never answers.

One knob per concern: the first bounds **one brain answer**, the second says
which calls the round is allowed to end without, the third which of those end the
turn with them, and the fourth whether there is anybody to say a half-answer to.
None of them bounds the loop -- see below.

**A standing instance is untouched.** Instantiation is a COPY, so a colony grown
from `1.1.2` keeps its own `templates/` copy and goes on reading its `.env`. What
stops working is the reverse: an old environment line in a colony grown from
`1.2.0` is read by nothing at all, and says so nowhere.

## The async class (GH #28) and the handoff class (GH #372)

An advisor that thinks does not fit inside a round. Waiting for it would mean betting the
round's idle window against thinking time -- and losing that bet means a synthetic "tool
result lost" in the transcript. So the class is declared, once, here:

```json
"override_params": {"talky/dispatcher": {"handoff_tools": ["consult_cogny"],
                                       "async_tools": ["write_journal"]}}
```

**`remember` used to be the example in that second line, and it is not one any more.**
Per-turn memory extraction is no longer a tool call: since `talky@4.1.0` the model writes a
fenced block into its own answer and a splitter cell cuts it out
([#379](https://github.com/mmeyerlein/meclaw/issues/379)). The async class itself is
unchanged and stays documented here -- it is what any fire-and-forget tool an instance
wires needs -- but its one shipped user is gone, and the open substrate bug underneath it
([#378](https://github.com/mmeyerlein/meclaw/issues/378): a completion mixing text with an
asynchronous call strands its round) is now something a NEW async tool would walk into,
not something the shipped tree walks into every turn.

**Two lists, because "does not answer inside the round" and "does not answer this turn at
all" are two facts.** A consult is a **handoff**: the advisor's answer comes back as its
own turn, so the round the call leaves behind is over even when the model sent no sentence
beside it. A memory write is **fire-and-forget**: it answers nothing and never comes back,
so the model still owes this turn a sentence -- and the fan-in leaves that round OPEN for
the iteration it has not spent ([#372](https://github.com/mmeyerlein/meclaw/issues/372)).
Naming a tool in the handoff list declares it async as well, so `consult_cogny` belongs in
exactly one of the two.

What changes for a call whose name is on either list:

| key | value |
|---|---|
| `hop.async_calls` (on the `calls` lane) | the comma-joined `tool_call_id`s of the async calls in this bundle -- the fan-in opens no expectation for them |
| `hop.handoff_calls` (on the `calls` lane) | the subset of those whose tool is named in `handoff_tools`. Always present, empty included: a hop key that is sometimes absent makes a CEL modifier fail, and a failed modifier skips the edge |
| `hop.async` (on the `tool` lane) | `"1"` |
| `hop.consult_id` | `arguments.consult_id` when the model answers a question the advisor asked back, otherwise the `tool_call_id`. One correlation across the whole exchange, in both directions. |
| `hop.consult_eta` | `arguments.eta` -- the model's own coarse duration estimate, produced in the SAME turn (GH #123). **Logged, never consumed.** |

The call itself travels exactly like any other: `hop.tool_name` selects the cell, the raw
arguments are the body. Nothing here knows what an advisor is.

**The duration estimate (GH #123, observe-only).** The estimate is not a component; it is
a habit given to the model in its own context. Put hints like these into the talky's
system prompt and let it fill `arguments.eta` in the same call:

```
consult_cogny: when you ask, add a coarse eta -- "seconds" for a lookup,
"a minute" for a web search, "minutes" for deep reasoning.
```

Nothing in the tree reads the value. It rides on the hop, lands in the message log, and
the first question it answers is how well the model estimates at all.

### A call its caller refused ([#1497](https://github.com/mmeyerlein/meclaw/issues/1497))

`context.tools_refused` (a comma list, optional) names tools the caller refuses on this
call. A curator sets it while a session's errand runs -- the tool that would start a second
one stays on the menu, because the provider sends the menu before the system part and a
`deny` that came with the errand and went with its answer broke the cached prefix twice --
and the composite lifts it from the curator's `hop.tools_refused` on every model call edge,
`''` when the call names none. A call whose name (after unfolding) is on the list is **not
sent**: no `tool` emission, no second errand. It comes back as a tool error under its own
id (`error_code` `tool_refused`), like every call this cell answers in place, so the round
re-enters the model once more and the model speaks to the person -- a talk turn whose only
call was refused would otherwise stay silent until the running errand answers. One model
call more; the refusal stays hard. A sentence beside it leaves as interim. One stderr line
names each refused call. Absent or empty, nothing changes.

## Three things that belong on an edge, not in here

**1. The loop bound and `restore_ttl` (GH #82).** A tool round is a dozen routing hops, so
a loop that runs on the colony default budget of 64 dies in its fifth round -- terminal,
straight to the dead-letter queue, nothing emitted towards the origin. The fix is one
modifier on the **re-entry** edge (collector → brain), never one per tool answer:

```json
{ "from": "./collect", "to": "./brain",
  "condition": "has(hop.route) && hop.route == 'brain' && int(context.iter) < 12",
  "modifier": {"set_context": {"iter": "int(context.iter) + 1"}, "restore_ttl": true} }
```

A restoring edge **must** carry a condition -- the substrate refuses an unconditional one
at config load and at `add_edges`, because the iteration bound is then the only thing left
stopping the loop. Restore once per **round**, not once per tool result: `iter` counts
brain answers, and a bundle of fifteen calls is one answer, one iteration, one restore.
Derivation and hop table: [`docs/store-backed-tool-loop.md`](../../docs/store-backed-tool-loop.md).

**2. A failed inference.** A turn that is neither a bundle nor a final answer is terminal
here (empty multi-send), and since `1.2.1` it says so on stderr. The `llm` cell's error path echoes the **input** conversation back
with `finish_reason: "error"`, and forwarding that onto the answer lane would file the
prompt as the agent's own words. Give the error its own edge off the brain, in front of the
dispatcher edge:

```json
{ "from": "./brain", "to": "./notify",
  "condition": "has(hop.finish_reason) && hop.finish_reason == 'error'" }
```

**3. A tool name nobody answers to.** A model can invent a name, and a name with no edge
is a routing error by design -- the message dead-letters, loudly, and the round then waits
for a result that never comes. If that matters in your tree, give the lane a floor: a
catch-all edge from the dispatcher into a cell that replies with a `tool_result` under the
same `tool_call_id`, keyed on the names you did **not** wire.

## Reading the script

| input | emissions |
|---|---|
| `tool_call` turns present, count ≤ budget | `calls` (the assistant turn), then the interim `answer` if a text turn stood next to them, then one `tool` per call, in bundle order (with `interim` off, the interim `answer` is not emitted; with `stamped`, only when the round carries `context.interim = "1"` or a `context.delegation_id`, otherwise one `interim_dropped` stderr line instead; a *final* sentence still is) |
| `tool_call` turns present, count > budget | `calls`, then the interim `answer` if a text turn stood next to them (the sentence is appended **before** the budget branch runs, so an over-budget bundle still says it), then one `result` per call: `call budget exceeded`, no tool message at all |
| a call whose `text` is not `{name, arguments}` | `result` with `error_code: malformed_tool_call` in place of that one call; the sound calls still run |
| a call `F` whose arguments hold `op` and an `args` object (other keys dropped), or `{op}` alone | one `tool` named `F_op` with `args` (`{}` for `{op}` alone) as its arguments; `op: "help"` instead: `result` with `hop.help_for = F`, no tool message |
| no calls, `finish_reason == 'stop'` or `'length'` | one `answer`, `hop.finish_reason` kept |
| anything else | nothing (empty multi-send, terminal) and one stderr line: `dispatcher: finish '<reason>' without a tool call -- nothing dispatched` |

The OpenAI unwrap is the only content work the cell does: the `llm` cell emits a
`tool_call` turn whose `text` is the stringified `function` object, and a tool cell wants
the arguments alone. The `id` survives that unwrap unchanged -- everything downstream
correlates on it.

Pinned in [`crates/meclaw-cells/tests/dispatcher_template.rs`](../../crates/meclaw-cells/tests/dispatcher_template.rs):
the script half runs the shipped `script_inline` against real stdin documents, the colony
half boots this template and routes a two-tool round through real edges.
[`gh842_a_cut_answer_without_a_call_still_answers.rs`](../../crates/meclaw-cells/tests/gh842_a_cut_answer_without_a_call_still_answers.rs)
pins the `length` answer and the stderr line of every other finish without a call.
