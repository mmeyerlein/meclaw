# `builder@2.0.1`

The intake that turns a structural wish into a **manifest** — an ordered list of
mutation declarations, ready to be submitted by whoever asked for it.

## What it delivers

A **draft**. Never an application. What leaves this hive on `manifest` is a
proposal plus the sha256 digest over its canonical bytes and one sentence a
human can read before saying yes. Whether it is ever applied is decided
somewhere else, by somebody else, under their own identity.

A draft may also propose a **reusable template**, not only a topology: an
`add_templates` declaration puts a class in the colony's instance-local library
(GH #440). It is applied like every other declaration — by `submit`, under the
identity of whoever asked — and it reaches no further than that library: the
target path is composed from the colony's own template root and the declared
name, so a declaration can add to the library but never rewrite it.

## This hive drafts and never applies

That is not a promise in this file. It is a property of the files:

- **No cell in this template has an edge onto anything but a READ.** The two
  `/colony` edges it does have are `eyes → /colony/graph` and
  `eyes → /colony/registry`, and both are reads. A cell emission is routed over
  the SENDER's out-edges — `target` on an emission is a diagnostic, not an
  address — so a cell without an edge onto the mutation door cannot reach it
  whatever its script does.
- **The edge cannot be added later either.** `/colony/mutations` is not among
  the endpoints a mutation may draw (`MUTATION_DRAWABLE_VIRTUAL_ENDPOINTS` holds
  `/colony/graph`, `/colony/registry` and `/colony/ledger`, on every scope). The
  one edge onto the mutation door lives in the BIRTH topology, and it belongs to
  the submitter.
- **Both facts are measured**, off this tree, by
  `crates/meclaw-cells/tests/builder/gh425_the_builder_cannot_reach_the_mutation_door.rs`
  — where the sharper half has an assertion of its own
  (`no_config_in_the_builder_draws_an_edge_onto_the_mutation_door`), so widening
  the read whitelist cannot quietly widen the guardrail — and, at runtime, by the
  scenario case `I2`. ADR-0015 decision (2) is untouched in substance; its
  amendment of 2026-08-27 changes the SHAPE of one assertion and nothing it
  decides.

## This hive is sealed

`params.ports` is `[]`. There is one address — the hive path — and one way in.
The cells below are named so a reader can follow the walk, not so a caller can
address them.

## Cells

| Cell | Type | What it does |
|---|---|---|
| `classify` | `code` | Reads the tool arguments and decides the CLASS: a named recipe whose parameters are complete, or everything else. Calls no model. |
| `recipes` | `code` | The fast lane. Renders one of six predefined recipes straight into a manifest, deterministically — including the whole transit edge set of a composition level, the wiring an app declares, and a `simple-agent@3` in one block. |
| `builder-librarian` | `ref builder-librarian` | Retrieval over the corpus. Referenced, never copied (ADR-0011). |
| `brief` | `code` | Assembles the authoring prompt: the retrieved sections become instructions, the request stays a user turn. It emits twice — the prompt to the composer, and the same question and the same instruction tree into the round table, because round 1 onwards is briefed by the loop and not by this cell. |
| `compose` | `llm` | The model call of the design lane — asked once per round, not once per build. |
| `dispatcher` | `ref dispatcher` | Which tools did that answer ask for, and is the bundle within budget? Fans one answer out into one call per tool, referenced rather than copied. |
| `lib` | `code` | What does the corpus say? Adapts `librarian_search` and `catalogue_lookup` onto the referenced librarian and its briefing back into a `tool_result`. The edge in from `./dispatcher` (like those to `./eyes` and `./unknown`) sets `context.input_soft` from the composer's stamp, so the briefing takes its 10 % of the composer's window (GH #1085); every exit to `.` deletes it again. |
| `eyes` | `code` | What does the colony actually look like right now? Turns `graph_read` and `registry_read` into a `/colony` question and the answer back into a `tool_result`. |
| `unknown` | `code` | A tool that is not one of the four — answered, by name, with `unknown_tool`, so a round never waits for a call that will never run. |
| `weave` | `code` | Is this round complete, and what happens next? The fan-in: it counts, it adopts a refusal, and it decides between another round, a draft and a named stop. |
| `transcript` | `store` | What was said in this build so far? One row per turn — the question first — plus the row holding the instructions every round is re-briefed from, plus the binding row that lets a later refusal find the build it is talking about, plus the compare-and-set guard that lets exactly one path cross the re-entry edge. |

## Lanes

| Direction | Lane | What travels |
|---|---|---|
| in | `in_build` | a structural wish. It carries no promoted identity: this hive never emits a mutation, so it has nothing to attribute, and an edge modifier cannot reach the envelope where the only real identity lives |
| in | `in_receipt` | a draft that was refused at the mutation door, on its way back to the composer that wrote it. It carries `hop.error_code` and the digest of the manifest it refused — no identity, for the same reason `in_build` carries none |
| out | `manifest` | the draft: the declaration list, `hop.manifest_sha256`, `hop.manifest_class`, `hop.declaration_count` |
| out | `error` | a wish this hive did not turn into a manifest, named in `hop.error_code` |
| in | `in_ingest` | a nudge to reconcile the corpus behind this hive against the colony's own template registry. The body is not read: the message IS the nudge |
| in | `in_model` | a model package for `./compose`, pushed by the colony's `llm-registry`: a params-only body (an empty `system` slot, no `messages`) the cell merges into its live params and answers with nothing. See *The model door*. Since 1.15.0 ([#858](https://github.com/mmeyerlein/meclaw/issues/858)) |
| out | `model_refused` | a model push `./compose` refused: its error, with `hop.refused_subscriber` and `hop.refused_model`, instead of on `error` as `composer_failed`. `meclaw-os` carries it back to its registry. Since 1.15.1 ([#863](https://github.com/mmeyerlein/meclaw/issues/863)) |
| in | `in_params` | a params-only update for one cell of this hive, named by `hop.subscriber` ([#1353](https://github.com/mmeyerlein/meclaw/issues/1353)) |
| out | `params_applied`, `params_refused` | the answer of that cell |
| out | `catalogue` | what that reconciliation did — `hop.catalogue_known`, `hop.catalogue_ingested` and the names it wrote |

A build that stops says so on a lane. Never as silence, and never as an empty
manifest — an empty manifest is a failure wearing the face of an honest answer.

### `in_ingest` is a TRANSIT lane, and that is the whole of its design (GH #504)

Since 1.5.0 the hive path takes a fourth lane that nothing in this template
reads. It goes straight to `./builder-librarian`, under the very name the librarian
accepts, and the reconciliation's report comes back out on `catalogue`. Two
edges, no cell, no decision.

It exists because the corpus behind this hive is a **seed**: it is loaded once,
when the librarian's store is created, so it describes the library of the moment
this colony was born. A class registered afterwards — an `add_templates`, a
directory dropped in plus a rescan — is resolvable at the mutation door and
invisible to the composer. [GH #496](https://github.com/mmeyerlein/meclaw/issues/496)
built the reconciliation that fixes that and named the one caller who can drive
it: the submitter, which is the only cell in a tree that knows both that a
manifest committed and that its diff registered a class. That caller stands
**outside** this hive, and an edge from it to a cell **inside** this one crosses
two seals — so the lane has to be at the hive path or it cannot exist at all.

The two are paired in `params.required_drains`: a caller that nudges and does not
subscribe to `catalogue` is refused. The counts are the only difference between
*nothing was missing* and *the nudge never ran*, and those two facts must not
look alike.

### The model door (`in_model`, [#858](https://github.com/mmeyerlein/meclaw/issues/858))

**A model package reaches `./compose` through `in_model` and nothing else.** The hive is sealed,
so no edge from outside may name `./compose`; since 1.15.0 one door edge is the way in, drawn for
the colony's `llm-registry`:

```json
{"from": ".", "to": "./compose", "condition": "has(hop.route) && hop.route == 'in_model'"}
```

The body is params-only -- an empty `system` slot, no `messages` -- which the `llm` cell
merges into its live params, persists in its own `cell.db` and answers with nothing
(`docs/cell-types.md` § `llm`). A request on any other lane cannot change the model a
cell runs on: package keys are taken from a params-only message only (GH #853). The one other lane
that carries such a message is `in_params`, the operator's ([#1353](https://github.com/mmeyerlein/meclaw/issues/1353)).

**`./compose` says what it needs, in prose.** `params.requirement` names the role, the latency,
the context, the depth of reasoning and the price the cell can bear, and never a model; a
registry translates it against its catalogue once per change and keeps the result
(`templates/llm-registry/README.md`). Without a registry the door stays unused and the
cell runs its start value.

In `meclaw-os` the shell draws the road for `./compose` -- a sibling edge carries the
registry's pushes addressed to `/os/builder/compose` onto this door -- and does NOT announce
it (`templates/meclaw-os/README.md` § The model registry). `./compose` is born on
`LOCAL_LLM_BASE_URL` with no `base_url_allow`, and an `llm` cell refuses a run-time `base_url`
that is not its start endpoint; the shipped catalogue names the hosted provider only, so a push
would be refused at the cell while the registry booked it. An operator whose
`LOCAL_LLM_BASE_URL` is the endpoint of a catalogue row makes it a subscriber by hand: `in_hand`
`{"op": "subscribe", "cell_path": "/os/builder/compose", "start_model": "<MODEL_BUILDER>",
"requirement": "<the cell's params.requirement>"}`.

**A refused push goes back** (since 1.15.1, [#863](https://github.com/mmeyerlein/meclaw/issues/863)). A push `./compose` refuses -- a `base_url` outside its
`base_url_allow`, a timeout its backstop does not clear -- is no build's failure, and before 1.15.1 it left on `error` as `composer_failed`. The refusal of a push
addressed to the cell itself carries two header keys of its own, `hop.refused_subscriber` (the
cell's path) and `hop.refused_model` (the model the push named); every other out-edge of the
cell excludes it, and one way back per cell leaves the hive with it as `model_refused`:

```json
{"from": "./compose", "to": ".", "condition": "has(hop.refused_subscriber)",
 "modifier": {"set_hop": {"route": "'model_refused'"}}}
```

Each way back also clears the interior context keys every exit of this hive clears.

In `meclaw-os` the shell mirrors its push edge: `./builder -> ./llm-registry` on `model_refused`, with
the same address test on `hop.refused_subscriber`, restamped to the registry's `in_refused`
lane, where `show` names the refusal until the next push or a `reset`
(`templates/llm-registry/README.md` § A refused push). A parent without that edge dead-letters
it `no_route`, loudly. A push addressed to another cell is refused as `invalid_input` without the
two keys and leaves on `error` as `composer_failed`, like any composition that failed -- the
forward that caused it is the defect.

## The two classes

**Fast lane** — the caller named a recipe and its parameters validate. Five
recipes ship: `rewire_edge` (remove the old edge, then draw the new one),
`add_node` (grow a cell from a template and wire it in), `attach_drain` (hang a
lane on an existing pair), `grow_level` (§ *A level is a recipe*) and
`install_app` (§ *An app is a declaration*). No model is
consulted, no network is reachable, and the whole walk is a python start plus
string work.

A recipe that is NAMED but incomplete is an **error**, never a downgrade into
the design lane. A typo in one argument would otherwise silently buy an
inference and answer a different question than the one that was asked.

One sentence is **recognised** rather than named: `grow a <level> named <name>
from <template> under <path>` takes the fast lane without a `recipe` argument.
That is not the forbidden downgrade in reverse — nothing was named, so nothing
is quietly re-asked of a model — and it fires only when every parameter it needs
is in the sentence. A half-read wish falls through to the design lane, which is
where an incomplete sentence belongs.

**Design lane** — everything else. The corpus is consulted first, the briefing
is assembled, one model call is made, and its answer is read. Retrieval is an
ENHANCEMENT: a corpus that is down comes back marked `degraded`, the composer is
TOLD it is working without patterns, and the build carries on.

**Since `1.9.0` the lane asks before it submits.** A param a template declares
`operator_set` has no usable default, and the mutation door refuses a node grown
without it with `operator_param_unset`. The briefing states that rule and the
catalogue marks the params it applies to — `[operator-set]` after the name on the
`PARAMS —` line — so a wish that does not name the value comes back as
`wish_incomplete`, with the question, instead of being drafted and refused a
round later.

The briefing carries a **grammar** as well as a vocabulary: the diff keys that
exist, the ENTRY SHAPE of an `add_nodes` entry (`name` and `template`, both
required, plus the one optional `override_params`), the endpoint rule for
`add_edges`, and the one topology rule that decides whether what the model wrote
is reachable — a unit whose edges all stay inside it is born inactive. It sits in the prompt HEAD rather than among the
retrieved patterns, because a corpus outage is when a model has the least to
lean on. Measured rather than assumed: before it existed, a capable hosted model
designed the right topology three times running and encoded every `add_nodes`
entry wrong, and the door refused all three at declaration 1
(`crates/meclaw-cells/tests/assemble/builder_brief_mutation_grammar.rs`).

It also carries the rule that a template may **demand** keys before it can be
instantiated, and points at where that demand is legible: every row of the
librarian's template catalogue now opens with a contract line naming the `ctx`
keys an instantiation owes, refs included. That line exists because the catalogue
did not publish what it enforced — a `template.json` is serialised
description-first, the retrieving cell handed the model the first 1200 characters
of a row, and for a large composite the `requires` block was not in that row at
all. Measured the same way: with the grammar in place and the contract still
invisible, the same model encoded every entry correctly and was refused one level
higher, with `requirement_missing`, for naming a template and passing it an empty
`ctx` (`crates/meclaw-cells/tests/misc_8/librarian_catalogue_carries_the_contract.rs`).

Since `1.2.0` it carries four more blocks, and each one answers a draft that
LOOKS right — the failure class that costs a round rather than a refusal:

- **`OVERRIDES`** — `override_params` is admitted as the one optional key of an
  `add_nodes` entry, and it is **addressed**: the key is a cell path inside the
  template (`{"cogny/brain": {"temperature": 0.2}}`), `""` is the node itself,
  and a key addressing no cell is a refusal that lists the cells there are. It
  is not a channel for `ctx`, and the grammar says so in both directions.
- **`REFS`** — `ref` is a declaration form and not a cell type a model may ask
  for. It is where the union that the catalogue's `CONTRACT —` line computes
  actually comes from: `assistant` demands `ctx.model` and `ctx.model_fast`
  without restating either, because its refs do. The union goes the other way
  too: since [#516](https://github.com/mmeyerlein/meclaw/issues/516) that level
  declares one key of its **own** on top of what it inherits — `ctx.model_surface`,
  the model its conversation surface infers with — because a level that
  references `talky` AND `cogny` is instantiated with one flat `ctx`, so without
  a key of its own both brains resolve `ctx.model` and the surface runs the
  reasoning model. Read the `CONTRACT —` line and supply every key on it: the
  count is not fixed at two.
- **`LEVELS`** and **the address rule, v1** — the transit edge set of a level is
  fixed and is not to be invented as a subset, and one edge per assistant guarded
  on `context.assistant` is a **sum, never the cross product**, because `Edge.to`
  is a static path in this substrate. The rule holds one storey up unchanged, on
  `context.org` and `context.member`. The rule holds one storey up unchanged, on
  `context.org` and `context.member`. That rule lived only in
  `templates/README.md` and `templates/member/README.md`; a model that never read
  those wrote the cross product. Beside it stands the first example at path depth
  **two** (`assistants/scribe`), because every example the grammar had was one
  segment deep and a level is never one segment deep.
- **The model is not yours to invent** — see below.

Since `1.4.0` there is a fifth, and it answers the opposite failure — not a
draft that looks right, but **no draft at all**:

- **`TEMPLATES`** — `add_templates` was named in the head's list of eight diff
  keys and its FORM was published nowhere, so the one key that answers *the
  class I need does not exist* was the one key the composer could not use, while
  `seed_rows` had `ROWS`, `override_params` had `OVERRIDES` and `birth` had
  `BIRTH`. Measured on 2026-08-29 with a real hosted model on the first wish no
  recipe covers — *"a feed cell under the researcher that fetches three RSS
  feeds every ten minutes and emits one headline document per new item"*: the
  composer spent all seven rounds and every one of them well, never lost the
  thread, never wrote nonsense, and spent the whole budget searching the
  catalogue for a `timer`, a `web_fetch`, a `code` cell and a `store` — the four
  types `templates/_cell-types/README.md` deliberately ships no single-cell
  template for. It ended on `no_manifest_in_answer`, prompt grown 5 557 → 50 220
  tokens. The block gives the entry shape (`name` plus `files`, `template.json`
  required, the name pattern, `{templates_root}/local/<name>/`,
  `invalid_template_name` and `template_name_taken`), says the operation runs
  **first** in its diff so an `add_nodes` of the same diff resolves the class it
  just registered — which is why a build out of an own design is one manifest
  and not two — and names the price: a manifest bringing executable behaviour
  makes the submitter ask a **second** capability question, `code.author`, off
  by default, and a `code_author_denied` means *this colony does not allow
  imported execution*, not *your manifest was malformed*. Two sentences carry
  the whole saving. That the four types have no template to name is what ends
  the search loop; that the colony decides is what keeps the block from reading
  as a prohibition — the composer learns that `add_templates` EXISTS, and gains
  nothing it was not already allowed to do (#482).

### The composer may ASK instead of guessing

The one thing a design lane cannot do honestly is fill in a fact it was never
given. A measured run wrote its `ctx.model` as an invented literal: a manifest
that validates, applies cleanly and boots against an endpoint that does not
exist — which is the most expensive kind of wrong, because every gate before the
first inference says yes.

So `requires.ctx.model` is a **mandatory question** — and so is every other key
the `CONTRACT —` line names, `ctx.model_fast` and `ctx.model_surface` included.
If the request names no
model and the template's `CONTRACT —` line asks for one, the composer answers
with `{"question": "…"}` and no declarations, and `normalise` turns that into the
`error` lane under a code of its own: **`wish_incomplete`**, carrying the
question verbatim. It is deliberately not `declarations_not_a_list` — "you did
not tell me the model" and "your answer was not a list" call for opposite
repairs, and a refusal a human cannot read is one they cannot answer.

## A level is a recipe

Growing a child into a composition level was, until `1.2.0`, a paragraph a model
rewrote from scratch on every build: an organisation gets **29** transit edges, a
member **29**, an assistant **41**, a channel **5**, a screen **2**, an app
**2** — and they are the same edges every time, with the child's name
substituted in. `examples/organism` writes all six out by hand, which is what
made them measurable.

A container level — an org, a member — costs the doors `in_turn`, `in_recall`,
`in_brief`, `in_propose`, `in_build_result`, `in_export`, `in_conversations`, `mutation_committed` and, since
[#926](https://github.com/mmeyerlein/meclaw/issues/926), `in_stats`, and the exits
`answer`, `bundle`, `ack`, `reject`, `error`, `write`, `turn_write`, `build`,
`close_report`, `export_done`, `dump`, `stats`, `stamp`, `opened`, `closed`, `inner_silent`,
`conversations`, `entry_proposed`, `entry_changed` and `entries_result` (`in_conversations` and the five exits
from `stamp` to
`conversations` since GH #1314, the three entry lanes since GH #1552: lanes both contracts declare and each
parent carries on up to the shell). The two levels share one renderer
because they share one contract, lane for lane, one storey apart. `in_import` is
the lane both accept and neither wires: an import addresses the level's own
path, so an edge from the container could never deliver one. **The table stood
at thirteen from before the member had a memory export** and nothing was red,
because the byte pin below compared it against examples generated out of itself
([#470](https://github.com/mmeyerlein/meclaw/issues/470)); the second generator
of that same set, `examples/memory-import/build_import.py`, had been writing it
correctly the whole time, and the two are now compared element for element.

**A container's children are ADDRESSES, not a broadcast** ([#478](https://github.com/mmeyerlein/meclaw/issues/478)). Each
of those nine doors carries the child's own name beside the lane —
`(!has(context.member) || context.member == '<name>')` for a member,
`context.org` for an organisation — because `Edge.to` is a static path one storey
up as well. Without the name, a container holding two children fans every message
on the lane out to *both*: two inferences, two costs, a turn in the memory of a
member it has nothing to do with, and an `in_export` addressed at one member that
exports all of them. The guard is **permissive** on purpose. Nothing in a grown
topology promotes either key today, so a strict `has(…) && … == name` would
strand every existing colony's turns at the container the day it landed; without
the key the delivery is exactly what it always was, with it, the message reaches
one child. It is the form the assistant level already writes for
`in_build_result`. The table stood unguarded from the day it was written and
nothing was red, because every colony grown out of it held exactly one member per
organisation — where an unguarded lane and an address are indistinguishable. Same
blind spot as [#470](https://github.com/mmeyerlein/meclaw/issues/470), one guard
over. One door is strict instead: `in_stats` ([#926](https://github.com/mmeyerlein/meclaw/issues/926))
asks for one person's counts, so it carries `has(context.member) && context.member == '<name>'`
(`context.org` for an organisation) and a question that names nobody stops at the
container as `no_route` rather than being answered by every child.

### Where a level declares itself

A level **declares itself at the container it grows into**: an organisation at
`/os/orgs`, a member at `<org>/members`, an assistant at `<member>/assistants`, a
channel or a screen at `<member>/channels`, an app at `<member>/apps`. The scope
root *is* the container, the child is named **bare** in `add_nodes`, and the
edges are `.` ↔ `./<name>` — `.` being the declaration's own scope
([#487](https://github.com/mmeyerlein/meclaw/issues/487)).

Until `1.4.3` the declaration stood one storey higher: the scope was the
container's parent and the container travelled inside the node name
(`{"scope": "/os", "add_nodes": [{"name": "orgs/acme"}]}`, `./orgs → ./orgs/acme`).
Both forms grow the same tree — the absolute edges are identical to the byte —
but the scope root is what the **broker** judges, and the shipped
`colony.mutate.default` rule permits `/os/orgs` and below. The first
organisation of a colony is grown at `/os`, so the one build every colony starts
with came back `requester_not_permitted` at the front door while the very same
manifest, applied by an operator, committed. Every other level was already under
the prefix and never noticed
([#503](https://github.com/mmeyerlein/meclaw/issues/503)).

The recipe **parameter** `scope` is unchanged: it is still the parent the wish
talks about ("grow an org named acme under `/os`"). Only the rendered
declaration moves down into the container. One level keeps the wide form on
either of its two switches, and it is a reachability fact rather than a taste:
the identity door reaches `./affinity` and the credential road reaches
`./access`, both **siblings** of `./assistants` that no declaration standing
inside the container can name, and the lowest common ancestor of a brain and
either of them is the member. See § *The identity door is opt-in* and
§ *The credential lanes are opt-in too, and they ride in the level's own
declaration*.

An **assistant** level costs the two turn doors (`in_turn`, `in_bundle`, both
guarded on `context.assistant`), `in_build_result`, the seven exits `answer`,
`recall`, `sidecar`, `write`, `turn_write`, `error` and `build` —
and, since [#476](https://github.com/mmeyerlein/meclaw/issues/476), the three
**transfer** edges [#475](https://github.com/mmeyerlein/meclaw/issues/475)
opened: `in_export` and `in_import` down under the same `context.assistant`
guard a turn carries, and `dump` back up. A generation holds one store its
member cannot recompute — the session ledger of its own `session-keeper`, four
levels down — and until the recipe drew those three, a generation grown from a
wish could not receive it: an `in_export` that named it stopped as `no_route` at
the container, silently, because an export that walked three holders looks
exactly like a complete one. Since GH #555 the recipe draws FOUR: the keeper
writes its own ledger and says `export_done`, and `dump` carries the receipt of
an applied import part. Both exits are **plain** on purpose: every level between
the container and the keeper pairs `in_export` with `export_done` and
`in_import` with `dump` in `params.required_drains`, and the probe that checks a
pairing runs the described hop through the real edge evaluator — an edge that
additionally tested a second hop key reads as no drain at all and the mutation
is refused. Since [#926](https://github.com/mmeyerlein/meclaw/issues/926) two more
ride beside them in the same form: `in_stats` down under the same strict
`context.assistant` guard — a question about one brain names the generation that
holds it — and `stats` back up on a plain exit.

**Since `1.12.0` it costs one more: the `in_delegation` door**
([#803](https://github.com/mmeyerlein/meclaw/issues/803)). Since `member@1.9.0` the level is
wired for a channel whose model answers on its own timeline, and a `delegation` goes from `./channels`
straight to `./assistants` — past the firewall, whose exit stamps `in_turn`. That edge ends at
the **container**, and a container is not a pass-through: `Edge.to` is a static path, so the lane
has to be carried one more hop, named for the child, exactly as `in_tool` and `in_menu` are. It
is the permissive guard and not the strict one, because a delegation promotes the channel, the
engine and the delegation id and says nothing about `context.assistant`. Measured on a built
colony before it existed: the container carried seven lanes into its generation and not this one,
every delegation died there as `hive_no_route`, and the one manifest that wired a duplex channel
drew the hop by hand beside the table. A **channel** grew the mirror of it in the same place —
see § *A channel is a node and a chat*.

**Since `1.13.0` it costs four more: the brief road**
([#834](https://github.com/mmeyerlein/meclaw/issues/834)). A turn on a channel with many
counterparts asks the member's `affinity` about the one it is with, and the road is the memory
road one lane over: per SURFACE one v-lane `./<name>/talky -> .` and `./<name>/talky-chat -> .`
on `brief`, each stamping `context.brief_surface` with its own name, and one door back on
`in_briefing` into each, guarded on `context.assistant` — the typed surface's door also on
`hop.brief_surface == 'talky-chat'`, the spoken surface's the **default**, the shape of the two
`in_bundle` doors. Both surfaces, as the memory road draws both since
[#895](https://github.com/mmeyerlein/meclaw/issues/895): the assistant sets the brief knob on both
surface ref markers, and a surface whose knob is on and whose road is missing waits for its brief
on every turn with a counterpart.

**Since [#895](https://github.com/mmeyerlein/meclaw/issues/895) it costs two more:** the memory road
of the typed surface, `./<name>/talky-chat -> .` on `recall` stamping `recall_caller 'talky-chat'`
and its door back on `in_bundle` guarded on that token -- without them a chat turn waited for its
memory until `round_idle_ms` and answered without it. **And one more since
[#896](https://github.com/mmeyerlein/meclaw/issues/896):** the door `in_renewed`, permissive like
`in_delegation`, through which a duplex call renewed at its provider's limit comes back to its
generation -- the member re-stamps it onto `./assistants`, and a container is not a pass-through.

`grow_level` renders them from a table. What it does **not** decide is the
template: which class a level is filled with is a catalogue question, and the
catalogue is the librarian's. The recipe is told the template and renders the
edges; the model looks the template up and names it. Same for `ctx` — the recipe
passes what it was given straight into the declaration and asserts nothing about
it, because the authority on what a template demands is the mutation door, which
answers `requirement_missing` by name and hands it back on `in_receipt`. With
**one** exception, and it is the exception that proves the rule: `member_person`
on a `channel` (§ *A round is provenance*).

| Parameter | Required | What it is |
|---|---|---|
| `scope` | always | the parent level, e.g. a member path — the wish's own word for it. The rendered declaration stands one storey deeper, at the container (§ *Where a level declares itself*) |
| `level` | always | `org`, `member`, `assistant`, `channel`, `screen` or `app` — a name the table does not carry is refused as `level_unknown`, never rendered as something close |
| `name` | always | the child's own name, written **bare** into `add_nodes` — the container it lands in is the declaration's scope, not part of the name |
| `template` | always | the class to instantiate, pinned |
| `assistant` | `channel` | the agent a turn defaults to. A CEL guard is evaluated against `hop` and `context` and cannot read a node's `params`, so the default of a channel has nowhere to live but the edge that applies it |
| `screen` | `app` | the one screen the app writes its views onto |
| `bind_chat` | `channel`, except the self-bound templates | the one `chat_id` whose turns carry the member's round (GH #940). The ingress edge takes that chat and no other — `string(hop.chat_id)` equal to it, or, for Slack's composite id, one of its threads — and a turn from any other chat finds no edge: no turn, no round, a dead letter, and nothing is said to the stranger. A literal or exactly `${NAME}` (bound from the colony's `.env` when the manifest is applied; a missing variable fails the mutation). A channel wish without it, or with a default `${NAME:-…}`, renders nothing and is asked as **`channel_unbound`**. `chat-channel`, `voice`, `web` and `terminal` stamp no foreign chat id and grow without it (`SELF_BOUND_CHANNELS` in `recipes`); `telegram-connector` and `slack-agent` never do |
| `bind_user` | optional, `channel` (ignored by the self-bound templates) | the sender who speaks AS the member (GH #949). `bind_chat` is the member's own one-to-one chat; `bind_user` is the sender id (`hop.user_id`, a Telegram or Slack user id) whose turns on the bound channel stamp `context.speaker = 'member:<person>'` — the spelling of the member's entry in the round. Without it the bound chat id stands in as the proof (`string(hop.user_id) == bind_chat`, true only in a one-to-one chat); without a sender proof a turn names no speaker (`speaker` is empty), so a group or a Slack channel names one only with `bind_user`. Same forms and the same refusal as `bind_chat` (`channel_unbound`, `missing: ["params.bind_user"]`); both refuse a quote, a backslash, a line break and every other control character |
| `ctx` | optional, **`member_person` required for `channel`** (and for `install_app` with `pins`, `candidates` or `reads`) | the declaration's own `ctx` block, mutation-wide. The recipe reads exactly one key out of it — `member_person`, the identity of the person a channel speaks with — and a channel wish without it renders nothing and asks instead, as `wish_incomplete` (§ *A round is provenance*) |
| `override_params` | optional | addressed per cell of the template (`{"cogny/brain": {"temperature": 0.2}}`) |
| `birth` | optional | `active` or `inactive` — the door's own vocabulary, written top-level on the `add_nodes` entry. A name the door does not know is refused here as `birth_unknown`, one hop from the wish that made it, rather than at the door one hop from the manifest. The default is the door's (`active`) for every level except `channel`, which is born **asleep** |
| `subscribe` | optional, `assistant` | draw the identity door as well — since #877 six v-lanes: one push from the member's own `./affinity` into each brain rim of the generation (`talky`, `talky-chat`, `cogny`), and one `pack_ack` drain back from each. It is not part of the level and is not counted in the table above; see § *The identity door is opt-in* |
| — | never for `member` | there is **no** parameter that turns the screen off, chooses what fills it or names its door. A member always gets both devices, and what fills them is the builder's own configuration (§ *A member grows a screen and an app, and the OS hands out the mount*) |
| `credential` | optional, `assistant` | grow the generation with **no key of its own** — four more v-lanes to the member's own broker, the grants that answer them, and both credential params on both brains. `{"cred_ref": …, "subject": …, "expires_at": …}` are required inside it, `rule_id` and `rate_per_min` optional. Since `1.6.1` it is drawn in the SAME declaration as the generation, which stands at the member for it; the four edges are not counted in the table above; see § *The credential lanes are opt-in too, and they ride in the level's own declaration*. A template the consumer list does not carry falls back to its level's consumers for an assistant, a member and a screen — a derived member class (an instance derivation of `member`) has the cells of `member`, a derived screen class (`display-<x>`, the builder's `member_screen_template`) those of `display`, and each takes `credential` like its base; an app and the presenter stay strict |
| `credential` | optional, `install_app` (the presenter) | the same object for an app whose template has a cell that spends a provider key -- today the presenter's `decide` ([#976](https://github.com/mmeyerlein/meclaw/issues/976)): an EMPTY `api_key` and `credential_grant_id` on that cell (`override_params`), two v-lanes between it and the member's `./access` (requester `app:<app>/<cell>`, handle `grant:<cred tail>@<subject>/<app>-<cell>`) behind the app's own edges, and the grant with its birth event in `seed_rows`. WHICH cells spend a grant is the app's own rim: the `at` of the `credential_request` emit in its template's `params.contract`, which the wish hands in verbatim as `contract` (beside `declaration`; OR-AG-35, until then a fixed list of two templates). A `credential` without a `contract` that names such an `at` is refused as `app_declaration_invalid` on the field `contract`; every consumer spends `cred_ref`. A `contract` whose `accepts` marks `in_sealed` as `required` without a `credential` is refused on the field `credential`. An app whose rim requires `in_briefing` and `in_pack` embeds a `simple-agent@2` (orga's coordinator): `install_app` then draws the agent's rim with the `simple_agent` block's own edges -- the brief and pack roads to the member's `./affinity`, the receipt and the model road (beside, or through `model_registry_scope` as a second declaration) -- with ONE `agent_id` for the edges, the door and the enrolment (the wish's, or the one the agent's own `<agent>/door` / `<agent>/enrol` overrides name, default the app's name; two different values are `app_declaration_invalid` on `agent_id`), the block's own override keys and the brain's start value from `ctx.model`; the second brain spends a grant only with `strong`; the agent's search cell stays anonymous unless the credential names a search key, and only its brain gets the empty `api_key` ([#1312](https://github.com/mmeyerlein/meclaw/issues/1312)); the embedder's grant row names `embed_cred_ref`, the vault name its handle is drawn from (without it `cred_ref`), and with `app_id` a consumer of the rim BESIDE the agent (orga's `./closer` next to `./coordinator`) gets `x_title`/`http_referer` under its own path, never under the agent's folder, and keeps an app id the wish already names on it; inside the agent `app_id` overwrites an app id the wish names there, because those cells belong to the block ([#1319](https://github.com/mmeyerlein/meclaw/issues/1319)) |
| `credential` | optional, `channel` (`voice`, `telegram-connector`) | the same object for a channel whose cell spends a key ([#1061](https://github.com/mmeyerlein/meclaw/issues/1061)): `stt_cred_ref`, `tts_cred_ref`, `duplex_cred_ref` for `voice`, `bot_cred_ref` (or plain `cred_ref`) for the Telegram connector, beside `subject` and `expires_at`. One ask v-lane from the cell to the member's `./access` (requester `agent:<channel>/channel`), one answer per handle, the grants in `seed_rows`, the declaration at the member; the ingress no longer carries the cell's `credential_request` as a turn. See § *A channel that spends a key asks the same broker* |
| `door` | optional, `assistant` | grow the generation as its **member's door**: one default edge more, from the container into it, on `in_turn` only, stamping `context.assistant` with its name — so a turn that names no agent reaches it instead of dying at the container as `hive_no_route`. One door per member is a rule of the wish, not checked here. A value that is not a boolean is refused as `door_invalid`; on any other level it is refused as `door_level_invalid`; see § *The member's door is one default edge* |

### A member grows a screen and an app, and the OS hands out the mount

Since `1.7.0` a `grow_level` wish for a **member** grows the person **and** the
two devices that person speaks through
([#543](https://github.com/mmeyerlein/meclaw/issues/543)), and since `1.7.2`
they travel as **one manifest**
([#585](https://github.com/mmeyerlein/meclaw/issues/585)). The first
declaration is the level, unchanged to the byte; the two behind it are the
devices:

```json
{"manifest": [
  {"scope": "/os/orgs/acme/members",
   "diff": {"add_nodes": [{"name": "alex", "template": "…"}], "…": "…"}},
  {"scope": "/os/orgs/acme/members/alex/channels",
   "diff": {"add_nodes": [{"name": "display", "template": "display@2.15.0",
                           "override_params": {"web": {"mount": "alex-display"}}}], "…": "…"}},
  {"scope": "/os/orgs/acme/members/alex/apps",
   "diff": {"add_nodes": [{"name": "colony-view", "template": "colony-view@1.2.1"}], "…": "…"}}]}
```

**There is no way to ask for a member without them.** A person in this substrate
is the thing that HAS input and output devices; whether they are used is a
second question, and whether they exist is not one at all. A `screen: false`
would not even be expressible — `classify` drops a falsy key, so *set to false*
and *never mentioned* are the same wish — and there is no third state to
express.

Since `1.15.1` the screen is `display@2.8.0`, which runs behind a strict
Content-Security-Policy ([#867](https://github.com/mmeyerlein/meclaw/issues/867));
for the screen only the pin moved (the same version draws the ways back of
[#863](https://github.com/mmeyerlein/meclaw/issues/863), *Every composite gets a way back*).
Since `1.15.2` the hive's own dispatcher is `dispatcher@1.2.2`, which passes a block a splitter
cut out of an answer on to the collector ([#871](https://github.com/mmeyerlein/meclaw/issues/871));
the composer has no splitter, so nothing it does changes, and the recipes count an assistant's
lanes off the current `assistant`; and its librarian is the current `builder-librarian`, whose
corpus is regenerated over this number's templates and docs. Only pins moved.
Since `1.15.3` ([#886](https://github.com/mmeyerlein/meclaw/issues/886)) its librarian is the current `builder-librarian`, whose corpus is regenerated over
this number's templates, and the recipes count an assistant's lanes off the current `assistant`. Only pins moved.

Since `1.16.0` ([#877](https://github.com/mmeyerlein/meclaw/issues/877), [#889](https://github.com/mmeyerlein/meclaw/issues/889)) the recipes draw the identity pack and its receipt for
`talky-chat` as well, carry `pack_sub` and `pack_hash` on the pack's lane, announce each brain's
`curator/summarizer` to the model registry and render no `prune` exit and no `pack_ack` above the
member; the librarian, the `assistant` it counts and the `display` it grows are the current ones.
A wish now yields something it could not before, so it is the second place.

Since `1.17.0` ([#895](https://github.com/mmeyerlein/meclaw/issues/895), [#896](https://github.com/mmeyerlein/meclaw/issues/896)) the recipes draw the memory road for `talky-chat` as well -- the
`recall` lane and an `in_bundle` door guarded on `hop.recall_caller` -- and give an assistant's
container the door `in_renewed` beside `in_delegation`; the `assistant` they count and the
librarian are the current ones. A wish now yields something it could not before, so it is the
second place.

Since `1.17.1` ([#899](https://github.com/mmeyerlein/meclaw/issues/899)) its librarian is the current `builder-librarian`, whose corpus now
carries `file-space`. Only the pin moved, so it is the third place.

Since `1.17.2` ([#905](https://github.com/mmeyerlein/meclaw/issues/905), [#908](https://github.com/mmeyerlein/meclaw/issues/908)) its librarian is `builder-librarian@2.2.10`, whose corpus
carries `projection` and the file tools. Only the pin moved, so it is the third place.

Since `1.18.0` ([#916](https://github.com/mmeyerlein/meclaw/issues/916)) `install_app` takes `close` among the
`listens` and the field `pins`, and its librarian is `builder-librarian`. A caller can declare what it
could not before, so it is the second place.

Since `1.18.1` ([#921](https://github.com/mmeyerlein/meclaw/issues/921), [#922](https://github.com/mmeyerlein/meclaw/issues/922)) its librarian is `builder-librarian@2.2.12`, whose corpus
carries the proxy platform `webhook` and the timer's `catch_up`. Only the pin moved, so it is the third place.

**What fills them is the builder's, not the wish's.** `member_screen_template`,
`member_app_template` and `screen_mount` are `params` of the `recipes` cell,
overridable per instance with `override_params`, and the recipe reads them off
its own stdin. That keeps the rule the fast lane has always run under: it is
**told** which template to instantiate, because what a level should be filled
with is a catalogue question. It is colony-wide rather than org-wide, and in a
colony carrying one organisation those are the same statement; the substrate has
no per-org surface at all (an org is a namespace, `HiveParams` is
`deny_unknown_fields`, and no read endpoint hands params out).

**The name is the OS's to hand out.** `screen_mount` with `{member}` filled in
— `alex-display` for the member `alex` — written as `override_params` on the
screen's own node. A colony carries exactly **one** OS, and the OS is what
allocates what is system-near: since `web@2.0.0` that is a name on
the colony's one listener rather than a port. The allocation in this builder is
the first form of that responsibility, because the builder is part of the OS
(ADR-0022).

**The screen is namespaced per member, the microphone is not.** The button on a
screen talks to the mount named in the display's own `compose.voice_mount`
(default `voice`), and the OS does not render that name per member the way it
renders `screen_mount`. One OS-grown screen needs nothing; an operator who grows
a second sets `voice_mount` per screen — and mounts that member's `voice` cell
under the matching name — or both buttons speak into one door.

**The member's own screen is `./channels/display`, and it stands from the member's
birth.** A `screen` wish is for a second screen, under a name of its own. A draft
named `display` adds a subtree that already runs, and the mutation door answers it
as what it is, a resume of running cells: `resume_requires_stopped_cell`, naming the
first running cell inside it (GH #985). Nothing is staged, and the screen that
stands keeps answering.

**Two organisations with a member of the same name render the same name, and
the builder has no knob for the organisation today.** `{member}` is the only
substitution, and `recipes` is one cell in the one builder a colony has, so a
richer pattern renders the same string for both organisations. The second
registration answers `MountFailed`, the cell keeps its task and its page is not
reachable; the diagnosis is that event in the journal, not a boot failure. A
colony hosts one organisation, so this only happens where the `orgs` container
was made to hold a second one, which is not a supported deployment. Two
things get a colony out of it: a member name that is distinct colony-wide, or a
hand-written manifest that gives the second screen its own
`override_params.web.mount`.

**A member's name has to render a mount.** `[a-z0-9-]{1,64}`, and none of
`colony`, `messages`, `health`, `ui`, `live`, `@client` — narrower than a node
name, so `Alex` and `alex_1` are legal members whose screens have no legal door.
The recipe checks the rendered name and refuses the whole wish as
`wish_incomplete`, naming the grammar and asking for another name. It is refused
**before** anything is rendered on purpose: a manifest rolls forward with no
rollback, so a wish that got past here would commit the person and then lose its
devices at the door. The devices render inside the same refusals as the person:
a screen or app the recipe cannot render answers with that refusal's code, and
anything else a renderer raises answers `recipe_failed` with the reason — never
a wish without an answer.

**Since `1.9.0` a member wish reads nothing at all.** Until `1.8.1` the fast
lane counted the members an organisation already carried, off `/colony/graph`,
and stamped the number on the wish; a screen was reached by a port made from it.
Since `display@2.0.0` a screen is reached under a name, and the name is the
member's own — so the number was measured, paid for with one colony round trip
and two store operations per member wish, and spent on nothing. The cell that
measured it, its second route out of the switch and the refusal that named an
unreadable number are all gone; what refuses a member wish now is a name that
renders no mount, and nothing else.

**Since `1.10.0` the screen's edges in the container end in the error wire
in** ([#680](https://github.com/mmeyerlein/meclaw/issues/680),
ADR-0039, `plans/adr/0039-a-channels-failure-reaches-the-screen-as-a-notice.md`).
Up: `event` and `receipt`, stamped with the two channel keys and the viewer's
`user_id`. Down: a `view` addressed by `context.channel_node`, re-stamped
`in_view` — and, **since `1.11.0`, a `withdraw` on the same edge**, re-stamped
`in_withdraw` by one ternary
([#709](https://github.com/mmeyerlein/meclaw/issues/709)). Since GH #1597 that
down edge is the member's, drawn straight out of `./apps` (see below), so the
container keeps two. A view outlives the turn that produced it, so ending one is
a message rather than an absence. One edge and not two, because the two are one
lane pair of one producer.

And down: every `error` in the `channels` container, re-stamped
onto the screen's `in_notice`, so a channel that failed is a system notice on
the person's screen and not only a line in the operator's journal:

```json
{"from": ".", "to": "./display",
 "condition": "has(hop.route) && hop.route == 'error'",
 "modifier": {"set_hop": {"route": "'in_notice'"}}}
```

The error edge carries **no `channel_node` guard** on purpose. A failure carries
no context of the screen it belongs to — it belongs to the member — and every
channel failure in the container is a notice for that member's screen. It cannot
loop: the display declares exactly two emissions, `event` and `receipt`, and
never `error`. The member's own exit edge `./channels -> .` stays as it is, so
the operator still sees everything the screen sees. The edge lives **here** and
not in the `member` template because the container knows its screen only
through the mutation that grows it: `Edge.to` is a static path, and a template
that ships an edge onto `./display` would ship a promise about a child it never
creates. What the screen makes of the code (`stt_failed` → *The microphone did
not catch that.*, and the rest of the table) is the display's, not the
builder's: [`display`](../display/) § *A channel's failure is one of them*.

**Since GH #1597 a screen is two declarations: its two edges in the
container, and the member's half behind it.** What the MEMBER sends a screen —
an app's view and the mutation receipt — goes from the member straight to that
screen, on two edges at the member's scope, which no declaration standing in the
container can name. The second declaration travels behind the screen in the same
manifest (behind the app, in a member wish), so the door rolls it forward
against the tree the screen just grew:

```json
{"scope": "<member>", "diff": {"add_edges": [
  {"from": "./apps", "to": "./channels/display",
   "condition": "has(hop.route) && (hop.route == 'view' || hop.route == 'withdraw') && has(context.channel_node) && context.channel_node == 'display'",
   "modifier": {"set_hop": {"route": "hop.route == 'withdraw' ? 'in_withdraw' : 'in_view'"}}},
  {"from": ".", "to": "./channels/display",
   "condition": "has(hop.route) && hop.route == 'mutation_committed'"}]}}
```

The display hive takes `mutation_committed` onto its cold `compose`, so the
receipt of the mutation that grows the screen, and the boot receipt of every
restart, draws its page map before any app has written (GH #1590); unguarded,
like the app level's, because a receipt carries no context. Until GH #1597 the
[`member`](../member/README.md) carried both lanes into `./channels` on static
edges and the screen level carried them on: in a member with no screen — or for a
view addressed to a screen the member does not have — every one of them ended in
the empty container as `hive_no_route`. Now an edge into the container's inside
exists exactly when its target does, and two screens hear one receipt each.

**Since GH #1598 an app hears the receipt the same way.** The `app` level draws
its two edges in `<member>/apps`, and a second declaration at the member draws
the receipt straight to the app — in a member wish it rides in the screen's
member declaration, one entry and not two:

```json
{"from": ".", "to": "./apps/colony-view",
 "condition": "has(hop.route) && hop.route == 'mutation_committed'"}
```

`install_app` draws the same edge, at the member's scope it already stands at,
for an app that `listens` on `mutation_committed`; an app that embeds
`simple-agent@2` brings the identical edge with the agent's rim, and the two are
one. Until GH #1598 the `member` carried every receipt into `./apps` on a static
edge and the app's own binding carried it on, so in a member with no app hearing
it every receipt ended in the empty container as `hive_no_route`.

**One wish is one submission, because the order is semantics.** The devices draw
into `<member>/channels` and `<member>/apps`, scopes only the declaration in
front of them creates, and a manifest rolls forward with no rollback — declared
the other way round the screen is refused for a scope that does not exist. Until
`1.7.2` the two halves left this hive as **two** submissions in the same turn,
and a front has no ordering across two: measured on a fresh colony, the devices
reached the door first, were refused with `edge_schema`, and the person
committed behind them — a member with no screen and no app, and a wish that
reported success ([#585](https://github.com/mmeyerlein/meclaw/issues/585)).
Inside one manifest the order is the **door's** to keep: the colony rolls a
manifest off entry by entry through the very handling a single body takes, so an
entry is judged against the tree the entries in front of it grew. Both halves of
that are measured rather than assumed
(`gh585_a_member_wish_is_one_submission.rs`,
`gh543_a_member_always_gets_its_screen.rs`), and the one manifest carries one
digest and one caller row, so its refusal finds the door it came from.

### The credential lanes are opt-in too, and they ride in the level's own declaration

Since `1.6.0` a generation can be grown that spends a key it does not hold: the
provider credential lives in the member's own `access`, and each brain **asks**
for it over a v-lane
([#560](https://github.com/mmeyerlein/meclaw/issues/560)). `credential` renders
the form `templates/member/README.md` § *The credential v-lanes* publishes and
`examples/organism/grow-assistant.json` carries — two edges per brain, both
naming the lane they carry, drawn at the member's own scope because that is
where the lowest common ancestor of a brain and the broker is.

**Since `1.6.1` they are drawn in the same declaration that grows the
generation.** The lane ends on `<generation>/talky/brain`, two levels *inside*
the node that declaration gives birth to, and the connect point that makes it
legal is declared by `talky`/`cogny` — not by the generation. Until
[#567](https://github.com/mmeyerlein/meclaw/issues/567) a mutation read the
contract of a hive it gives birth to from the template **root** only, so the
same four edges drawn beside the `add_nodes` that creates their target's
grandparent were refused `v_lane_no_connect_point` and had to travel one
declaration later. Stage 6 now reads the whole **staged subtree** with `ref`
markers resolved, so the connect point is found in the act that creates it.

That retires the order argument this section used to carry. A manifest rolls
forward with no rollback, so two acts meant a refusal on the second could leave
a generation whose brains hold an empty `api_key` and name a grant nobody wired
— loudly, because the first turn emits `credential_request` onto no edge and
dead letters `no_route`, but standing all the same. There is no roll-forward
between two acts any more: node, edges and grants are judged together and land
together or not at all.

The declaration therefore stands at the **member**, one storey above the
container an assistant otherwise declares itself in
([#503](https://github.com/mmeyerlein/meclaw/issues/503)) — the wide form
`subscribe` already takes for the identity door, for the same reason: an edge
lives in the graph of the lowest common ancestor of its endpoints. Ask for both
switches at once and it is still **one** declaration: one node named
`assistants/<generation>`, one scope, and every edge of both roads behind the
level's own.

`examples/organism/grow-assistant.json` is that one declaration, rendered for
the credentialled wish and byte for byte the recipe's output but for the render
stamps: since [#1061](https://github.com/mmeyerlein/meclaw/issues/1061) the
shipped generation holds no key of its own, and there is no separate credential
file to apply after it.

The grant **handle** is built rather than asked for:
`grant:<cred tail>@<subject>/<consumer>`, one per consumer, because the answer
edge is addressed by `hop.grant_id` and two brains sharing a handle would each
be handed the other's sealed box. That is not the derivation
[#517](https://github.com/mmeyerlein/meclaw/issues/517) forbade — the renderer
writes the same string into the seed row *and* into the brain's own
`credential_grant_id`, so the two ends cannot disagree. What it is built from is
quoted from the wish. `expires_at` is asked for rather than invented: a horizon
is a security decision and a recipe has no business picking one.

And the empty `api_key` on both brains is **the switch, not tidiness**. A brain
asks for a credential only while it holds none, and the key in its config counts
as one; both params are immutable, so both are set where the generation is grown
or the repair is a new generation.

### A channel that spends a key asks the same broker

Since [#1061](https://github.com/mmeyerlein/meclaw/issues/1061) a `voice` cell
(recogniser, synthesiser or one duplex provider) and a `telegram-connector` (the
bot token) hold no key either: a channel grown with `credential` gets the grant
rows, one ask v-lane, one answer per handle and the handles in the same
declaration, which stands at the member like an assistant's. `slack-agent` is
not on that list: it brings its own broker, grants and edges inside its tree.

`override_params` replaces a block **whole** (the mutation door merges top-level
keys and nothing below), so a `voice` wish that names no `stt` block keeps the
template's shipped handle (`grant:deepgram@template-voice/stt`) and the grant is
seeded under it; a wish that names the block gets a handle of its own,
`grant:<cred tail>@<subject>/<channel>-<kind>`, so two voice channels of one
member never share a sealed box. `duplex` ships null, so a `duplex_cred_ref`
without the block is refused as `app_declaration_invalid`, naming the field.

A channel **hive** whose cells spend a key brings no broker of its own either
([#1329](https://github.com/mmeyerlein/meclaw/issues/1329)): its cells obtain
their credentials by grant from an access of the colony, and it declares the credential lane at its rim, `credential_request` and
`in_sealed` at the asking cell's connect point. For such a line (`freeswitch`,
table `SEALED_CHANNELS`) the declaration stands at the member and carries, with
or without a `credential` wish, the grants of its media half in the member's
`./access` (`grant:deepgram@template-voice/stt`, `grant:cartesia@template-voice/tts`,
`grant:openai@template-freeswitch/duplex`, requester `agent:freeswitch/voice`),
one ask v-lane from `./channels/<name>/voice` and one answer v-lane per grant.
A `voice` block the wish names gets the row's handle and an empty `api_key`; a
foreign handle is refused as `app_declaration_invalid`.

### A round is provenance, and provenance is not derived

The ingress edge of a channel declares `context.audience_set`: the round every
turn on that channel is spoken in, as a JSON list in affinity vocabulary —
`["agent:<the assistant>", "member:<the person>"]`. Until
[#517](https://github.com/mmeyerlein/meclaw/issues/517) the recipe **invented**
the second half. It read the member's identity off the last segment of the scope
the wish had named — the DIRECTORY the member stands in — which is the right
answer only while the folder happens to be spelled like the person.

A member directory called `assistant` holding a person called `alex` is the normal
case, not a pathology, and there the edge declared `member:assistant`: a participant
that exists in no row of the store. What that costs is not a wrong string.
`memory-hive/recall`'s gate admits a row only when the declared round is a
**subset** of the row's own, so one wrong name refuses **every** row, in every
leg, before the fusion. Measured on a live colony — 34 facts, 182 episodes, all
carrying one correct round:

| `audience_now` | keyword | semantic | graph | temporal | candidates |
|---|---|---|---|---|---|
| the round the rows carry | 22 | 20 | 9 | 20 | **19** |
| the round the recipe guessed | 0 | 0 | 0 | 0 | **0** |

The bundle then says *"Nothing in this memory answers this question"* — word for
word what a genuinely empty store produces. Nothing on the hop, in the
diagnostic or in the log told the two apart (`leg_sizes_raw` is post-gate by
design, GH #297). The gate behaved exactly as specified; the declaration handed
to it was the lie.

So the person is a thing the **wish** says, in the declaration's own `ctx` block
under `member_person`, and a wish that does not say it is asked rather than
guessed at — `wish_incomplete`, the same code `normalise` returns when a composer
declines to invent a model id, with the question in the words a human has to
answer. `ctx` is where it lives for a second reason: the claim then stands in the
rendered manifest, in front of the reviewer, before it is committed, and the
mutation door ignores a ctx key no template of the declaration requires.

The agent half is **not** the same defect: `agent:<assistant>` is built from the
`assistant` parameter, which is a word the wish is already required to say. It is
a quotation, not a guess.

Two smaller repairs ride on the same edge. `chat_id` and `user_id` are promoted
`has(...) ? ... : ''` rather than as bare reads — the rule
`templates/member/README.md` publishes one storey up, for the reason it gives
there: a modifier that fails to evaluate skips the **whole** edge, and the
connector's own failure emissions carry neither key, which logged
`cel eval set_context.chat_id: No such key: chat_id` on every one of them.

### A channel is a node and a chat, and they are two words now

The half #517 deliberately left alone, and
[#522](https://github.com/mmeyerlein/meclaw/issues/522) is where it was decided.
`context.channel` used to be the **node name**, although
`templates/session-keeper/README.md` describes that key as the chat identity and
the hand-drawn e9-era edge promoted `hop.chat_id` into it — the rows that exist
carry a chat id in every `channel` column a colony ever wrote. It had to be the
node name, because the set this recipe renders has four edges and the third is
the answer's way back: `. -> ./<name>`, guarded on the key, because `Edge.to` is
a static path and a container may hold several channels (the address rule, GH
#454). A `channel` carrying a chat id routed no answer anywhere and the agent
went mute on the surface it was reached on.

So the return path moved onto a key of its own, and the ingress edge renders
**two**:

| key | value | what it is for |
|---|---|---|
| `context.channel_node` | `'<name>'` | the ADDRESS. The third and the fourth edge guard on it; so does `./assistants -> ./channels` one storey up |
| `context.channel` | `has(hop.chat_id) ? hop.chat_id : ''` | the CHAT. One session generation, one rate bucket and one memory room per value |

Written as one word, every chat of one connector shared **one** session
generation: the idle clock, the nightly close and the session id were computed
over the union of all of them, and the channel-local clause of the audience gate
could never match a row recorded under a chat id. A **screen** renders the same
word in both, because a screen is one room; a chat connector does not, and that
is the whole of the repair. `templates/member/README.md` § *The two channel keys*
is where the rule is published, and
`crates/meclaw-cells/tests/misc_5/gh522_a_chat_is_a_generation_and_a_node_is_an_address.rs`
holds the renderer and the addressing rule together.

**Since `1.12.0` the set has a fourth edge, and it is addressed by the same key**
([#803](https://github.com/mmeyerlein/meclaw/issues/803)). Since `member@1.9.0` the level sends
the advice sections an assistant may append beside its answer — `fact`, `context`, `correction`, and since D48 `interrupt` and `renew` — back down
to `./channels` as `in_advise`, addressed by `context.channel_node`, so the model holding a call
can say them in its own words. That edge ends at the container and goes no further until the
level carries it, which is the defect `in_delegation` had one container over. The new edge is the
answer edge with a different lane name, for the reason a second spelling of one address is a
second thing to keep in step. It is rendered for **every** channel, including one whose cell
cannot take it: the edge set of a level is a property of the parent, never of what the child is
filled with (§ *Why a table and not a derivation*), and it costs nothing where it cannot be used —
a section is written only when the front model was told to write one, and it is told that only
for a channel whose engine is `duplex`.

### Born asleep is a parameter, not a second door

`add_nodes[].birth` (GH #437) lets a whole subtree come to the world registered, addressable and
**taskless** — the mechanism a connector needs, because a channel must exist in the topology
before its upstream is real. Until `1.3.0` the recipe could not express it, so a channel grown
from a wish was always born awake and getting it asleep meant routing the draft through the
operator's `in_lifecycle` door instead of submitting it as a manifest: a second door for what is
one decision ([#472](https://github.com/mmeyerlein/meclaw/issues/472)).

It is now a parameter, and `channel` is the one level whose **default** is `inactive`. That is not
a preference about connectors — it is what the substrate does with a `proxy` cell the moment it
has a task, and the ruling behind
[#468](https://github.com/mmeyerlein/meclaw/issues/468) is that a connector comes asleep and is
armed deliberately. Since [#491](https://github.com/mmeyerlein/meclaw/issues/491) the
parameter is a durable decision and not a starting value: a level grown asleep stays asleep
across restarts and across every later mutation that does not name it, so the two mechanisms
now really are one decision each rather than one durable and one temporary.
The switch reads it out of the sentence too: a wish that says *asleep* or
*born asleep* renders `inactive`, one that says *awake* renders `active`, and an explicit `birth`
argument beats both — a key a caller filled in is a decision, a sentence is a reading of one.

### The identity door is opt-in, and only its graph half is renderable

A grown assistant reaches its brain with an **empty** `system` tree: nothing in a grown topology
writes a durable slot, and the one lane that can — `in_pack`, GH #458 — needs an edge from the
member's own record ([#473](https://github.com/mmeyerlein/meclaw/issues/473)). `subscribe: true`
renders it, and since [#561](https://github.com/mmeyerlein/meclaw/issues/561) it renders
v-lanes rather than plain edges — **six** since [#877](https://github.com/mmeyerlein/meclaw/issues/877):
`./affinity → ./assistants/<name>/talky`, `…/talky-chat` and `…/cogny`, each carrying
`"lane": "in_pack"`, guarded on `hop.route == 'answer' && hop.subscriber == './assistants/<name>'`,
re-stamped onto `in_pack` and promoting the pack's `pack_sub`/`pack_hash` into context (the
receipt carries them home, and only a clean receipt books the delivery),
plus one `pack_ack` v-lane back from each rim into `./assistants` — because `in_pack` and
`pack_ack` are one decision and the door refuses the first without the second. The pack ends at
the BRAIN RIMS because the assistant level no longer carries the lane: it declares a connect
point for it (`"at": ["./talky", "./talky-chat", "./cogny"]`) and vouches for the corridor instead of hopping on
it ([#559](https://github.com/mmeyerlein/meclaw/issues/559)). The guard still names the
**generation** and not a rim — a subscription is one row about one agent, and the fan-out is the
edges.

**This one declaration keeps the wide form**, and the reason is measured rather than chosen.
`./affinity` is a *sibling* of `./assistants`: from a declaration standing in the container the
only spellings that could reach it are `../affinity` and an absolute path, and the mutation door
refuses both in an edge endpoint outright. Splitting the door off into a second declaration at the
member does not survive either — `templates/submit/gate` accepts an `in_pack` edge only when its
target is under the requester or is created by *that same* declaration (or lies inside something
it creates — #561, which is how a rim two storeys down is accepted), and a declaration that
only draws edges creates nothing (measured: `subscribe_target_not_self`). So a `subscribe` wish
renders scope `<member>` and node `assistants/<name>`, exactly as it did before
[#503](https://github.com/mmeyerlein/meclaw/issues/503). It costs nothing that matters: an
assistant is grown under `/os/orgs/…` either way, which is inside the prefix the broker permits.

Two things it deliberately does **not** do. It does not draw the edge by default — and since
[#479](https://github.com/mmeyerlein/meclaw/issues/479) that is a **decision** rather than a
mechanical consequence. The submitter's form check now has a second branch for exactly this case:
a parent may draw an `in_pack` edge into a node the same declaration creates, so a level that
always drew one *would* be submittable. It stays opt-in because writing into a brain's prompt is
not something a level should do to every generation grown from it without being asked. (Until
#479 the rule had one branch and the sentence here read the other way round — a level that always
drew one could be grown by nobody, including the brain being grown, because the requester at the
gate is never the brain that does not exist yet.) And it does not write the `subscribers` row —
that is a store write, not a mutation declaration, and it stays a `subscribe` op through
affinity's own gate. What the recipe renders is the half a manifest can carry: the graph the row
will need.

**Why a table and not a derivation.** The obvious idea is to compute the set from
the child's `contract.accepts` / `contract.emits`. It does not work, and the
reason is worth writing down so nobody re-derives the disappointment:

- **A connector has no contract at all.** `telegram-connector` is a `proxy` cell;
  its `accepts` and `emits` are both empty, and its two upward edges condition on
  `has(hop.error_code)` — on a failure key, not on a lane.
- **Lane count is not edge count**, in either direction. `assistant` declares
  twenty-eight lanes and gets thirty edges: three of them are addressed at the
  path directly (ruling W7-R5), `in_pack` and `pack_ack` are the opt-in identity
  door and no part of the level, `tool_result`
  is spoken inside the level and crosses no container edge, `display` folds
  `event`+`receipt` into **one**
  edge one level further out — and since [#562](https://github.com/mmeyerlein/meclaw/issues/562)
  the memory road costs SIX edges for two lanes, because `recall` and
  `in_bundle` are v-lanes and a v-lane is drawn once per asker
  (`./<name>/talky`, `./<name>/talky-chat`, `./<name>/cogny` -- the typed surface
  since [#895](https://github.com/mmeyerlein/meclaw/issues/895)), which no lane count
  could have told anybody. Since [#834](https://github.com/mmeyerlein/meclaw/issues/834) the brief road
  costs four more for two more lanes, `brief` and `in_briefing`, drawn once per SURFACE
  (`./<name>/talky`, `./<name>/talky-chat`): both surface ref markers switch the brief leg
  on, and a surface whose road is missing waits for its brief for ever.
- **Guards, modifiers and literals live in no contract.** `context.assistant ==
  '<name>'`, the `audience_set` literal, `hop.owner.contains(…)`, the
  `set_hop.route = 'in_view'` restamp. Addressing is a property of the parent,
  and `params.contract` has no vocabulary for it.

So: a table, and the table is pinned against the examples rather than described.
`crates/meclaw-cells/tests/misc_4/gh466_grow_level_renders_the_level.rs` renders all six
levels and compares them **byte for byte** against `examples/organism/grow-*.json`
— the recipe and the worked example cannot drift apart, because one is generated
and diffed against the other.

### The member's door is one default edge

Since `1.13.0` an assistant can be grown as its **member's door**: the one generation that takes
every turn that names no agent ([#835](https://github.com/mmeyerlein/meclaw/issues/835)).
`door: true` draws exactly one edge more, as the last edge of the declaration, behind the
level's own set and behind both older switches, so no index either of them renders at moves:

```json
{"from": ".", "to": "./<name>", "default": true,
 "condition": "has(hop.route) && hop.route == 'in_turn'",
 "modifier": {"set_context": {"assistant": "'<name>'"}}}
```

An assistant grown with `door: true` carries **42** edges: the level's own set and this one.
The edge takes the level's form. It is `.` → `./<name>` in the container, and
`./assistants` → `./assistants/<name>` when `subscribe` or `credential` moved the declaration to
the member. The absolute edge is the same either way, so the door adds no third reason for the
wide form.

It is a **default** edge ([#283](https://github.com/mmeyerlein/meclaw/issues/283)): the
container's strict per-assistant edges decide first, and only a turn none of them took reaches
the door. The lane test keeps it to turns, because suppression is per sender and not per lane.
The stamp gives the turn the door's name, so everything downstream addresses the door like any
named agent. The measured failure it removes, the rule of one door per member and where the
door's own rules live are in `templates/member/README.md` § *The member's door*.

The switch is refused off its level. A `door` on any level but `assistant` comes back as
**`door_level_invalid`**, with the level and `known: ["assistant"]`, from the switch before an
inference is bought and from the renderer again, because a member rendered without the door it
was asked for would be a different wish answered. The switch is a boolean, and a value that is
not one (`"door": "false"`, `1`) comes back as **`door_invalid`** with the value, from both cells,
rather than read by its truthiness; `null` is an absent key. The sentence form hears it too:
*grow the member's door named reception from … under …* and *grow an assistant named … as the
member's door* (or *as its door*) both render `door: true`. The words are read as a request, not
as a noun anywhere in the sentence: *… next to the member's door* and *…, not as the door* render
none. An explicit `door` argument beats the words, as it does for `birth`. The worked example is `examples/organism/grow-member-door.json`, held to the renderer
byte for byte by `crates/meclaw-cells/tests/misc_6/gh835_a_door_takes_the_turn_nobody_addressed.rs`.

### A grown brain is a subscriber of the colony's model registry

Since `1.14.0` ([#855](https://github.com/mmeyerlein/meclaw/issues/855)) `grow_level assistant`
knows the colony's `llm-registry`. The `recipes` cell has a fourth setting,
`model_registry_scope` -- empty as shipped, `/os/orgs` on the builder `meclaw-os` refs, because
that is where its shell hands the registry's `update` lane in (restamped `in_model`). Set, and
for a generation of the shipped `assistant` template that lies under it, the manifest gets a
**second declaration** behind the level, at that scope:

```json
{"scope": "/os/orgs", "ctx": {}, "diff": {"add_edges": [
  {"from": ".", "to": "./<org>/members/<member>/assistants/<name>",
   "condition": "has(hop.route) && hop.route == 'in_model' && has(hop.subscriber) && hop.subscriber == '<gen>/talky/brain'",
   "modifier": {"set_hop": {"route": "'in_model'"}}},
  … the same for talky-chat and cogny …,
  {"from": "./<org>/members/<member>/assistants/<name>", "to": ".",
   "condition": "has(hop.route) && hop.route == 'mutation_committed'",
   "modifier": {"set_hop": {"route": "'model_subscribe'"},
                "set_context": {"model_generation": "'<gen>'",
                                "model_announced": "'[{\"cell_path\":\"<gen>/talky/brain\",\"start_model\":\"<ctx.model_surface>\",\"requirement\":\"<what talky/brain states>\"}, …]'"}}}
  {"from": "./<org>/members/<member>/assistants/<name>", "to": ".",
   "condition": "has(hop.route) && hop.route == 'model_refused'"}
]}}
```

One push edge per brain, each onto the generation's own `in_model` door and addressed by the
brain's path -- since [#1616](https://github.com/mmeyerlein/meclaw/issues/1616) (R-80-5) the road ends on the door the
`assistant` level declares and never on one of its rims; the level hands each push to the rim that holds
the cell, and the rim's door to the cell -- one way back off that same door, and one **announcement** edge: every mutation receipt that reaches the generation
also leaves it for the container as `model_subscribe`, with the brains and their start values
(`ctx.model_surface` for both talkies, `ctx.model` for the core), and the shell hands it to the
registry, which makes a subscriber of each brain it does not know. So the row appears after the
commit that made the cell, and a lost row comes back with the next receipt. The generation and
the brains ride as context (`model_generation`, `model_announced`), which only an edge writes,
and the registry takes only brains inside the generation. The list is written as it is (no
ASCII escaping), so a generation named beyond ASCII keeps its road; a brain whose path or
entry would still not be a plain CEL literal (a `'`, or a `"` in its start value, which JSON
escapes with a backslash) is left out of the road, and the recipe says so on stderr and in its
answer -- that brain keeps its start value until it is registered by hand.

**The push, the way back and the announcement are checked at the submit gate** (`submit`, since
its 2.3.2; the way back since its 2.3.4): an edge that names the road -- `in_model`,
`model_subscribe`, `model_refused`, `in_refused`, `context.model_announcer`,
`context.model_generation`, `context.model_announced` -- must be one of these three, byte for
byte. A push edge starts at the declaration's container and carries only the pushes addressed
to one cell standing directly in its composite, or to the summarizer of the curator that composite
stands in front of (GH #877) -- or, since [#1616](https://github.com/mmeyerlein/meclaw/issues/1616), ends on the
`in_model` door of a generation the same manifest grows and carries only the pushes for a cell
behind one of its rims (`<rim>/<cell>`, `<rim>/curator/<cell>`) that the manifest's announcement
names; a return edge runs from one composite under the container (or from such a generation) to
the container itself; an announcement edge starts at a generation the same
manifest instantiates. An agent grown one level below the container (`simple_agent`, or
`install_app` of an app that embeds `simple-agent@2`) adds the one bare `in_model` edge: the
level's door onto the agent, in the entry that bears it, with its push one hive deeper
(`<app>/simple-agent/brain`) and its announcement off the level's receipt -- each only together
with the others and only for the brains that announcement names (GH #1315; before, only an
operator manifest could grow it). Anything else is refused as `model_push_form`, `model_refusal_form` or
`model_announcement_form` before the broker is asked, and so is any edge that writes the hop keys
the road is addressed by, the two keys of a refusal among them (`model_road_key`), or computes a
route the gate cannot list (`model_route_computed`). An edge drawn later at `/os/orgs` therefore
cannot readdress a push or carry a tool call onto the announcement lane. One that leaves the
road's keys and its route as they are (no modifier, other keys, `set_hop route "hop.route"`)
stays a broker question and can still copy pushes into a foreign brain, which applies none of
them: since 0.47.0 an `llm` cell applies a push only when `hop.subscriber` is its own path
([#862](https://github.com/mmeyerlein/meclaw/issues/862)), and it refuses each copy loudly,
without the keys of a refusal -- `templates/submit/README.md` says what remains
(`crates/meclaw-cells/tests/misc_7/gh855_the_model_road_is_a_form_at_the_gate.rs`).

**Why a second declaration, and why the rows are not in it.** The edges live in the graph of the
container scope, above the one the level declares itself at, and a declaration has one scope.
Writing the rows here instead (`seed_rows` into `/os/llm-registry/store`) or drawing an edge out
of the registry would make the manifest's scope root `/os`, which the shipped broker refuses for
every submission through the front door (`colony.mutate.default` is scoped `/os/orgs`). The
container scope is the one it already permits, so the level's own declaration does not move by
a byte, and `gh466`'s pins hold.

Without the setting, for another template, or for a generation outside the scope, nothing extra
is rendered: a tree with no registry keeps its start values and the substrate's params road.
Pinned in `crates/meclaw-cells/tests/misc_7/gh855_a_grown_assistant_is_a_subscriber.rs`, including a
grown generation in the shipped shell whose three brains land as rows in the registry's store.

**Every announced brain carries what it needs** (since `1.15.0`, [#858](https://github.com/mmeyerlein/meclaw/issues/858)).
Each entry of `model_announced` has a third key, `requirement`: the prose the brain's template
cell states in its own `params.requirement`, which the registry translates against its
catalogue. The recipe reads nothing but its stdin, so it carries a copy of each need it
announces -- `talky/brain` for both talkies, `cogny/brain`, the member's four memory cells --
and `gh858_every_llm_cell_states_its_need.rs` holds every copy byte-equal to the template it
was taken from. The gate takes the key as optional, a non-empty string within the 2 KiB the
llm cell holds it to.

**Every composite gets a way back** (since `1.15.1`, [#863](https://github.com/mmeyerlein/meclaw/issues/863)).
Behind the announcement the second declaration carries one more edge per composite that holds a
subscribed brain -- `talky`, `talky-chat` and `cogny` for an assistant, the memory hive once for a
member, whatever number of its cells subscribed:

```json
{"from": "./<org>/members/<member>/assistants/<name>/talky", "to": ".",
 "condition": "has(hop.route) && hop.route == 'model_refused'"}
```

A brain that refuses a push addressed to it leaves its composite on `model_refused`
(`templates/talky/README.md` § The model door), this edge brings the refusal to the container,
and the shell carries it on to the registry's `in_refused`, where `show` names it. No modifier:
the submit gate lets exactly this form through (`model_refusal_form`, since `submit@2.3.4`), from
any one composite under the container to the container itself. It is not bound to a generation
the same manifest grows, so a generation grown before 1.15.1 gets its ways back by a manifest of
these edges alone. Without one a refusal dead-letters `no_route` at the composite's parent.

**A member is grown as a subscriber too** (since `1.15.0`). For a member of the shipped
`member` template under the scope, `grow_level member` renders the same second declaration for
the four llm cells of the member's memory hive: four push edges onto `<member>/memory-hive`, each
addressed by one cell's path (`hop.subscriber == '<member>/memory-hive/closer'` and so on), and
one announcement edge from the member on its mutation receipt. The memory hive's door reads the
last segment of the path and hands the push to that cell (`templates/memory-hive/README.md`
§ The model door). The memory cells are born on the environment, not on the manifest's `ctx`,
so the announcement carries the same tokens -- `${MODEL_CLOSER:-}`, `${MODEL_DIALECTIC:-}`,
`${MODEL_DREAMER:-}`, and `MODEL_JUDGE` with the default the cell has -- and the door binds them
when it applies the manifest, from the environment the cells read. A plain `${VAR}` is announced
with an empty default, so an unset key leaves the cell without a start value at the registry
(its need still resolves) instead of failing the whole growth on an edge. The recipe spells
those tokens in two pieces, because the colony binds every whole `${...}` in the script itself
when it reads the recipe cell's config. The push form the gate checks is one segment below the
edge's `to`: a talky's `brain`, or one of the memory hive's four cells, and nothing deeper
(`crates/meclaw-cells/tests/misc_7/gh858_a_grown_member_announces_its_memory.rs`) -- except
`curator/summarizer`, the curator summarizer behind each rim, which a generation announces since
GH #877 beside its three brains. Since [#1559](https://github.com/mmeyerlein/meclaw/issues/1559) a
generation announces the `decide` cell of `talky` and `talky-chat` too: an entry with
`"protocol": "decisions"`, an empty `start_model` (the cell is born on the template's empty
`model`) and the `requirement` of `talky/decide`, a push edge onto the rim and the rim's way back.
The decider's calibration curve rides only on the registry's push, so without the announcement it
answered every turn `decision_uncalibrated`.

### A grown level's sealed hives are on the params road

With `model_registry_scope` set, every level, app, channel, screen and agent block grown under that
container also gets the road of a params-only update
([#1353](https://github.com/mmeyerlein/meclaw/issues/1353)): per door hive (a sealed hive that
accepts `in_params`) one edge onto its hive path, and one edge that brings the cell's answer back to
the container.

```json
{"from": ".", "to": "./<org>/members/<member>/assistants/<name>/talky",
 "condition": "has(hop.route) && hop.route == 'in_params' && has(hop.subscriber) && hop.subscriber.startsWith('<gen>/talky/')",
 "modifier": {"set_hop": {"route": "'in_params'"}}},
{"from": "./<org>/members/<member>/assistants/<name>/talky", "to": ".",
 "condition": "has(hop.route) && (hop.route == 'params_applied' || hop.route == 'params_refused')"}
```

The recipe draws no inner edge: those are the template's own (`scripts/hive_doors.py`). The doors of
the shipped templates are written down in the recipe and held equal to their contracts by a test. A
`contract` in the wish decides alone: with `accepts in_params` the road is drawn, without it none is.
Without a contract a derivation (`<base>-<x>`) and a frozen version get no road, because an edge onto a
hive without the door is refused with `hive_contract` and the wish with it. The edges join the
model road's declaration where it stands last, and open one at that scope otherwise. A path that is
no plain CEL literal gets none. The submission gate holds the push edge to exactly this form
(`params_push_form`, `templates/submit/README.md`). Pinned in
`crates/meclaw-colony/tests/misc/params_road_out_of_the_shell.rs`.

## A simple-agent is one block

The recipe `simple_agent` ([#1310](https://github.com/mmeyerlein/meclaw/issues/1310)) grows one
`simple-agent@3` beside the `./access`, `./affinity` and `./llm-registry` of the level `scope`,
in ONE declaration at that level: the node, every contract edge between the agent and the three
(credential ask and sealed answer per consumer, brief, proposals with the enrolment's subscriber,
identity pack and its ack, the commit receipt into the agent, the registry's push, refusal and
announcement), the grants in `./access/store` (`seed_rows`, the shape of the assistant's) and the
override params. Required: `scope`, `name`, `model` (the brain's start value, `ctx.model`) and
`credential` (`cred_ref`, `subject`, `expires_at`). Optional: `strong` (the second brain's start
value, also the door's `strong`), `agent_id` (default `name`; an id in the `door` or `enrol` overrides counts as well,
two different ones are refused on `agent_id`), `identity_entries`, `charter`, `disclose`
(to `./enrol`), `start_memories` (to the door), `tools_enabled` (to `./tool_gate`, the families
`bash`, `file`, `edit`, `web`, `weather`; anything else is `app_declaration_invalid`), `app_id` and
`referer` (`x_title`/`http_referer` on every llm cell of the agent: both brains, the curator summarizer and
the four memory cells, and since GH #1315 the embedder `memory-hive/embed`; the search cell calls no model and takes none),
`override_params`, `birth`, `ctx` and `contract` (below). `strong` also decides whether the second
brain spends a grant: without it no grant row, no credential edge and no `credential_grant_id` names
`strong`. Every grant id names the agent (`grant:<cred tail>@<subject>/<agent_id>/<consumer>`), so two
agents of one member never share one.
The consumers are the credential table's row `simple-agent`, held to the template by the same
drift lock as every other row. The block renders no runner mode per tool family: the own
families are built-in cell types without a runner. The three neighbours stand at fixed names,
like the container of a level. Worked through in `examples/simple-agent-colony`.

**The identity is entries** ([#1713](https://github.com/mmeyerlein/meclaw/issues/1713), affinity 4). `identity_entries` is a
list of `{class, value}`: a `name` part `{part: first|middle|last|nickname, text}` or a `core` sentence `{text}`, which
the enrolment writes into the agent's own entry as the agent itself. The recipe hands the list to `./enrol` verbatim and
names the
release in the manifest: the wish's `disclose`, else `entry:name` and `entry:core` to the agent itself. `charter` and
`disclose` travel only with `identity_entries`. A wish that still says `identity` (an AIeOS document) is
`app_declaration_invalid` on the field `identity`, and an entry of another class on the field `identity_entries`:
affinity 4 keeps no document, and an agent grown without the identity its wish named would be a silent loss.

**One level deeper** ([#1312](https://github.com/mmeyerlein/meclaw/issues/1312)). A template that holds
`simple-agent@2` under a ref (`figure@2` keeps it at `./simple-agent`) carries the agent's lanes on its
own rim, every `at` one level down. The recipe reads no tree, so the wish hands that rim in verbatim as
`contract` (the template's `params.contract`, as `install_app` takes an app's), and the block reads the
depth off it: the cells that spend a grant are the `at` of its `credential_request` emit, the agent's
level is the folder of its `in_briefing` `at`, and the brief answer and the identity pack dock where
`in_briefing` and `in_pack` say. Every override key of the block (`simple-agent/door`, ...), every
consumer, requester and lane target then names that level. A template outside the credential table
without `contract` is `app_declaration_invalid` on the field `contract`; without `contract` a
`simple-agent@2` renders as before, byte for byte.

**Where the registry stands.** Without the builder setting `model_registry_scope` the registry stands
beside the agent at `./llm-registry`, and the block is one declaration. With it (`meclaw-os`: `/os/orgs`)
the block finds the registry as the assistant does: its pushes arrive at that container already stamped
`in_model`, and the shell carries announcements and refusals on to the registry. The door judges every
manifest entry on its own, and a required lane is wired by the diff that gives the hive birth, so the
declaration at the level carries the lane: the level's `in_model` door onto the agent's rim and the rim's
`model_refused` up to the level. A second declaration at the container follows with one push edge per
announced brain onto the agent, the refusal on from the level, and the announcement (`model_subscribe`)
off the level's receipt. An agent whose level is not below the container is `app_declaration_invalid` on
`scope`.

## An app is a declaration

An application is installed into a MEMBER by one mutation, and until `1.12.2`
that mutation was a manifest somebody wrote by hand — the member README
published one, every app repository carried its own, and a live colony was
repaired twice where the two had drifted apart. `install_app`
([#599](https://github.com/mmeyerlein/meclaw/issues/599)) renders it from one
block the app's `template.json` carries beside `"tags": ["app"]`:

```json
"app": {
  "screen":  {"out": ["view", "withdraw"], "back": ["event", "receipt"]},
  "listens": ["turn", "answer", "partial"],
  "offers":  [{"kind": "tool", "at": "./timer", "tools": ["set_timer", "cancel_timer"]},
              {"kind": "sidecar", "at": "./show", "section": "display"}],
  "observes_tool_results": "./stage",
  "drives":  [{"cell": "browser", "out": ["open", "close", "navigate"], "back": ["page", "receipt"]}]
}
```

**A `handoff` offer answers in a later turn, like the core's consult** (GH #1312). A
`tool` offer answers inside the round with a `tool_result`; an app that has to ask around
first declares `{"kind": "handoff", "at": "./desk", "tools": ["consult_orga"]}` instead.
Per surface (`talky`, `talky-chat`; the core answers no channel and takes none, so the
offer has no `callers`) the recipe draws the pair `templates/talky/README.md` § The
advisor lanes draws for the core: the call off the surface's rim onto the cell on its
`tool` lane, taken only with a `hop.consult_id`, writing `consult_id` into the context,
clearing `col_phase` and restoring the routing budget; and the way back, `advice` off
the cell restamped `in_advice` onto the surface named by `context.tool_caller`, in the
member's round. Every name is in the family `consult_<x>`, which both surfaces of the
shipped assistant level declare as a handoff (`handoff_tools: consult_*`, the dispatcher
reads a trailing `*` as a prefix): the app is installed after the generation stands, so
its own name cannot be on the list the level wrote. A name outside the family, the core's
`consult_cogny` or a `callers` key is `app_declaration_invalid`. On a surface without the
family the call is sync, matches no handoff edge and is answered by the generation's
`./tools` as an unknown tool -- a loud error instead of a round waiting for a turn that
never comes. A declaration without the word renders what it rendered before.

**The wish carries the block, and the recipe reads nothing else.** `recipes`
reads its stdin and no disk, and the library answers `/colony/templates` with
names and versions, never with a block — so whoever places the wish reads
`app` out of the template and hands it over verbatim as `params.declaration`,
beside `scope` (the member), `app` (the instance name, which is the template's
name), `template` and `screen` (the node in `./channels` the app draws on).
`generation` joins them whenever the declaration offers something, observes
tool calls or tool results, pins, or hands a run, and the switch refuses the wish without it
(`recipe_params_incomplete`, `missing: ["generation"]`).

**`pins`, `candidates`, `reads`, `reads_residents`, `runs` and the results of a `tool` offer travel in the
member's round, never the app's** (GH #949, GH #965). The context an app's message carries is written by the app's
own template, and nothing stops an edge inside it from setting `audience_set` to
any round -- `["agent:<a>"]` alone covers every row the agent is part of. So the
one edge each of these three lanes leaves the app by stamps
`context.audience_set = ["agent:<generation>","member:<ctx.member_person>"]`,
the literal a channel stamps on the member's own turns, over whatever the
message carried; the edge belongs to the builder and runs after every edge of
the app. An app therefore reaches at most what its member may see, and an app
woken by its own timer (no context at all) has a round too. A wish that
declares any of the three and names no `ctx.member_person` renders nothing and
is asked, as `wish_incomplete`, at the switch and at the renderer.

**That member round is a ceiling, and a pin may name its own round inside it -- or the round of
its turn** (GH #972). The member round on the pin edge is the most a pin may reach without proof;
a pin of the set that names its own `audience_set` keeps it when it is narrower, or when it is the
round of the turn the message belongs to. That second round is `context.turn_round`: the channel's
ingress edge stamps it beside `audience_set` with the same literal, at the moment the turn is
born, and no config's own edge may set it (`STAMPED_CONTEXT_KEYS`; the mutation door and the boot
pass refuse such an edge as `edge_schema`). Only the wiring -- `add_edges`, which is what these
recipes render -- stamps it, so an app cannot claim the round of a group it was not raised in. The
curator side (`pin:held`, one message per source) is `templates/curator/README.md` § `in_pin`.

**Every name in a round literal is checked** (GH #967). The assistant of a channel and the
generation of an app stand beside the person in `["agent:<a>","member:<p>"]`, a JSON string inside
a CEL string; like the person, a name with a quote, a backslash, `$`, `*`, a comma or a control
character renders nothing and is asked again (`wish_incomplete`, `missing: ["params.assistant"]`
or `["params.generation"]`). The switch's fast lane takes a channel wish only when the person
passes the same check; otherwise the wish goes to the design lane, which asks.

**The vocabulary is closed**, and a word outside it is refused as
`app_declaration_invalid` with `field` and `known`: `screen.out` is drawn from
`view` and `withdraw` (`error` always travels with them), `screen.back` is
`["event", "receipt"]`, `listens` from `turn`, `answer`, `partial`,
`mutation_committed` and `close`, `pins` names a cell `./<name>` inside the app,
an offer is a `tool` (with its `tools` and, optionally, its `callers`), a `sidecar`
(with its `section`) or a `handoff` (with its `tools`) at a cell `./<name>` inside the app, `runs` is `{at, brain}`, and a drive names a
cell of the member with the lanes it sends and hears back. An app that
"listens to gossip" would otherwise install green and hear nothing. A tool offer
does not name a tool the assistant level answers itself -- `memory_recall`,
`consult_cogny`, `reply_to_consult` or any `file_*`, `object_*`, `lib_*` name --
since that call already has a road to the member's residents and a second one
would put two results on one `tool_call_id`
([#995](https://github.com/mmeyerlein/meclaw/issues/995)); the field is
`offers[<i>].tools[<j>]`.

**Observing is closed the same way**
([#937](https://github.com/mmeyerlein/meclaw/issues/937)).
`observes_tool_calls` is an object `{at, tools, route?}`; `observes_tool_results`
is either the original string `./<name>` (every result, unstamped, unchanged)
or the same object. `at` is a cell `./<name>` inside the app, `tools` lists 1 to
16 distinct names (`[a-z][a-z0-9_]{0,63}`), and `route` (`[a-z][a-z_]{0,39}`) is
what the cell hears them as — `in_tool_call` and `in_tool_result` by default.
An observation is a fan-out, never an interception: the call still reaches
whoever offers the tool, the result still reaches the assistant. Every observer
edge is a **tap** (`"tap": true`): the edge table weighs a sender's edges flat
and drops its DEFAULT edges once a regular edge matches, and a surface's own
`./<caller> -> ./tools` is a default — a regular observer edge on one of the
generation's own tools would take the call instead of overhearing it. A tap
does not count in that decision, so the observed tool runs either way. The
result side is bounded to the generation the app is installed for: the edges
off `./memory-hive` and `./apps` read `context.assistant`, the stamp the call
carried out, so an observer never hears another generation's rounds. The
observing app has to declare the producer's LANE at that cell in its contract
(`{"route": "tool", "at": ["./<at>"]}` or `{"route": "tool_result", "at":
["./<at>"]}` under `params.contract.accepts`) — the mutation door matches the
lane, not the restamped route, and refuses a missing one as
`v_lane_no_connect_point`.

**An app that emits turns needs a member with a door.** A turn an app hands
into its member without naming an addressee is routed by the member's door
(`door: true`, § *The member's door* in the member README); without one it ends
as `hive_no_route`. The recipe reads no tree and no app contract, so it cannot
find that out — the member has to be grown with the door first.

**A resident the member does not have gets no road.** The recipe reads no
tree, so the wish TELLS it which residents the member has: the optional
parameter `residents_present`, a list of resident names (or their cell paths,
`apps/colony-view`), filled by whoever holds the tree. A resident that
`reads_residents` names and the list does not is left out — no edge either
way, and no refusal: an edge onto a node that does not stand is refused at the
door as `edge_schema` and takes the whole installation with it. The app's
question to the missing resident then matches no edge and dies at its rim, so
the topic it would have filled is withdrawn (fail-closed). A name in the list
the recipe has no resident for is ignored; a value that is not a list of
strings is refused as `app_declaration_invalid`. Without the parameter every
resident the declaration reads is drawn, as before — and a member that lacks
one of them refuses the installation at the door. The two member APPS that
keep a result with its round (`daily-digest`, `research-assistant`, GH #976)
are the exception: almost no member has them, so they are drawn only when
`residents_present` names them, and left out — no edge, no refusal — without
the parameter.

**What each kind draws**, all of it in ONE declaration at the member — the
lowest common ancestor of `./firewall`, a generation's surfaces and a device:

| kind | edges |
|---|---|
| `screen` | the view edge out of the app, every declared lane plus `error`, stamped `channel_node`/`channel` with the screen; the owner edge back in on `event`/`receipt` — the two `grow_level level=app` draws |
| `listens` | one observer edge into `./apps` per lane — `turn` off `./firewall` with the firewall's hygiene, `answer` off `./assistants`, `partial` off `./channels` — all of them UNGUARDED; beside the `answer` observer the channel-less exit `./assistants -> .`; and one binding `./apps -> ./apps/<app>` for all listened lanes. `mutation_committed` needs no observer and no binding: it is ONE edge `. -> ./apps/<app>` from the member straight to the app, unguarded (GH #1598). `close` observes the close batch of a session (`write` off `./assistants`, the batch the member's close pass takes) and restamps it `in_close` with the close pass's context (`session_id`, `audience_set`, `channel`); the body travels unchanged (`messages[]`, `rounds`, `hop.turn_count`), and `write` has a regular exit at the member, so this observer suppresses no default |
| `offers` | a `sidecar` is read by name off `./assistants`, straight into the app (GH #1598); a `tool` is a `tool` v-lane from each of its callers, guarded on the tool names -- `callers` names brains of the generation (`talky`, `talky-chat`, `cogny`; GH #981), and an offer without it is offered to the two surfaces; a tool name reaches one cell per caller, so two offers may name the same tool only for disjoint callers; every offering cell answers the menu tick on a `schemas` v-lane, once per caller it offers something (a surface ticks a sidecar's cell too) -- which names a caller's menu shows is the app's to decide by `context.tool_caller`; the `tool_schemas` exit stamps `tool_answerer`. A result leaves in the words of its CALL and of the builder, never the app's: the call edge stamps `offer_tool` (the called name), and the `tool_result` exit lets a result out only when `offer_tool` is one of the offered names, restamping `hop.tool_name` from it and `context.assistant` (the generation), `context.audience_set` (the member's round, as for `reads` -- a round parked in the app's context could be rewritten by its inner edges, so a `tool` offer needs `ctx.member_person`) and `tool_answerer` as literals (GH #963 review N-1, GH #965) |
| `observes_tool_calls` | per surface of the generation one `tool` v-lane into `at` — the offer's own edge (same guard on the tool names, same stamp) with another target, restamped `route` (default `in_tool_call`), drawn as a tap |
| `observes_tool_results` | as a string: two `tool_result` v-lanes into the named cell, from the generation's `./tools` and from `./memory-hive` (unchanged since #599). As an object: one off the generation's `./tools` and one off every holder a result enters the generation from -- `./memory-hive`, `./apps` (the other apps' results, the container as source so the install order does not matter, `context.tool_answerer` excluding the observer's own results), `./file-space`, `./objects`, `./librarian` and `./channels` (#995; a resident only if `residents_present` names it, like `runs`) -- guarded on the EFFECTIVE tool name (the answerer's `hop.tool_name`, else the name the call carried out as `context.called_tool`; the residents write none) and restamped `route` (default `in_tool_result`) and `tool_name` (that effective name); all taps, and every holder guarded on `context.assistant` |
| `pins` | ONE edge from the named cell straight onto the generation, `pin` restamped `in_pin` (body `{pins: [{text, source, until?}], replace_sources?}`); the generation hands it to the curator of each of its brains (`talky`, `talky-chat`, `cogny`). The edge starts at the declared cell, so a `pin` of an app that declares none stays unrouted; an app that seals its rim has to name that cell among its ports |
| `candidates` | ONE edge from the named cell straight onto the generation, `candidate` restamped `in_candidate` (GH #949, the push-candidate twin of `pins`; the body is the curator's `in_candidate` contract); the generation hands it to the curator of each of its brains. Names a cell `./<name>` inside the app, needs the generation like `pins`, and a `candidate` of an app that declares none stays unrouted |
| `reads` | FOUR edges: from the named cell onto the generation, `read` restamped `in_read` for the one brain `hop.organ` names (`talky`, `talky-chat` or `cogny`; none or another and no edge carries it), and the answer `read` back to that cell alone, bound to `context.read_caller` (GH #949). The question edge stamps the member's round (see below), so the curator reads only rows that round may see. |
| `reads_residents` | a list of residents, each named once (GH #965): `memory-hive`, `file-space`, `graph-space`, `objects`, `librarian`, `affinity`, `colony-view`, and the member's apps `daily-digest` and `research-assistant` (GH #976: `./apps/<name>`, `in_read` op `last`, every row with the round it was made for). Per resident ONE edge from the app's RIM onto the resident's own read lane (`in_query`, `in_read`, `in_graph`, `in_tool` for `object_find`/`object_brief` only, `in_lib`, `in_brief`, the colony view's, the digest's and the research assistant's `in_read`), on `resident_read` with `hop.resident` naming it and `hop.op_id` set; the edge stamps the asker (`context.resident_caller`), its id (`context.resident_op`) and the member's round in BOTH `audience_now` and `audience_set` for every resident (a resident's own pulls carry the context on: the library asks the graph space), both reply-to marks (`recall_caller`, `brief_caller`; `resident` for the memory and affinity read, blank otherwise; memory-hive also gets the five recall keys and the screen as `channel`), and prefixes a mirrored `op_id` with `res:`. Per answering route ONE edge back onto the rim, guarded on the asker AND on the mark of this read (a `res:` `op_id` or `tool_call_id`, or the `resident` reply-to token), so the answers of a resident's inner pulls never leave the member; it deletes every context key the question wrote and is restamped `resident_answer` with `resident`, `resident_status` (the route it answered on), the asker's own `op_id` and `resident_round`: the member's round, or `["*"]` for the colony's counts. Needs the generation and the person like `reads`; a sealed app keeps its seal. |
| `shows` | `{"at": "./<cell>"}` (GH #960): the question off the container into the app's RIM, `in_show` naming no app (the topics call every such app hears) or naming this one in `hop.show_app` (the data call); and the answer `show_topics` / `show_data` from the rim onto the container, stamped `show_app` with the app and `show_at` with `at` over whatever the app wrote. The app routes its rim to `at` and back in its own graph, so a sealed app keeps its seal. No generation, no round: the round of a topic lies in its data. The presenter's half comes with the presenter (below) |
| `runs` | `{"at": "./<cell>", "brain": "cogny"}` (GH #981): an app hands one brain of its generation a RUN -- one turn whose tool results and end it hears. `brain` is a brain that answers no channel (`cogny`). IN: ONE edge from the app's RIM straight onto the brain's rim (`./assistants/<generation>/<brain>`), `run_turn` restamped `in_turn` with the routing budget restored -- a door like the consult -- and no `lane` (the app container declares no contract a v-lane could dock at), taken only with a `hop.run_id` of `[a-z0-9-]{1,40}` and below the chain bound (a `run_turn` without one dead-letters, which is its audit; the door restores the budget, so it carries its own bound, GH #82: `context.run_chain` counts the runs of one causal chain, written `has(context.run_chain) ? int(context.run_chain) + 1 : 1`, and the condition passes only `< 16` -- the 17th `run_turn` of a chain dead-letters as well, class `run_chain_exhausted`: route `run_turn`, a valid `run_id`, `run_chain` 16, sent by the app); the body is the turn's text, one user turn. The edge writes `context.run_id`, `run_app` (the app), `run_chain`, `session_id` `run:<app>:<run_id>` (the app's own namespace: another app naming the same id never continues this session), `consult_class` `run` (a label only), `assistant` (the generation), the member's round in `audience_set`, `audience_now` (the graph space reads it first) and `turn_round`, and an empty `speaker`, `channel_node` and `channel`, over whatever the app's context carried -- one session per run, so meclaw holds no run state: how many runs are open is the app's. THE TOOL RESULTS: one TAP `run_tool_result` per road a tool result takes into the generation -- off the member's holders (`./memory-hive`, `./file-space`, `./objects`, `./librarian`, the first four as far as `residents_present` names them, and `./apps`, `./channels`) and off the generation's `./tools` -- guarded on `run_app`, a non-empty `run_id` and the brain as `tool_caller`, restamped `run_tool_result` with `run_id`, `answerer`, `ok` and `tool_name` -- the exact name of the call (GH #995): the answerer's own `hop.tool_name` when it writes one, else `context.called_tool`, the name the assistant level stamps on every edge a brain's tool call leaves by; `tool_call_id` travels as the answerer wrote it, and the body is the result unchanged -- the envelope the brain gets, `{"messages": [{"id": <call id>, "origin": "tool", "type": "tool_result", "text": <the result>}]}`, where `messages[0].text` is the result as text (for the file space, the library and the object hive a JSON object with `ok` and `op`, for the memory the recall in its configured form). THE END: one v-lane `run_answer` off the brain's rim for its `answer`, `error` or `model_refused` of the run, restamped `run_answer` with `run_id`, `capped` and `error` (empty, `round_stale`, or the failure's code). `context.run_id` and `run_app` stay on both. `run_id`, `run_app` and `run_chain` are stamped keys (`STAMPED_CONTEXT_KEYS`): an app's own edge that writes one is refused (`edge_schema`, at the door and at boot), and none may delete `run_chain`. The app declares `run_tool_result` and `run_answer` at that cell in its contract (`{"route": "run_answer", "at": ["./<cell>"]}` under `params.contract.accepts`). Needs the generation and the person like `reads` |
| `drives` | every lane out is restamped `in_<lane>` onto the device, every lane back is plain |

**The presenter is known by its name, and a presenter alone stays quiet.**
An app with `shows` answers the presenter, an ordinary app installed as
`./apps/presenter` (an instance is named after its template); the recipe reads
no tree, so that name is how it tells the asker from the apps it asks. Installing
the presenter draws its half of the road whatever its block says: `in_show` off
its rim onto the container, `show_topics` and `show_data` off the container
back to it, and one DEFAULT edge for an `in_show` that names no app. Both halves
meet at the container, so presenter and apps install in either order and
neither installation names the other; an app with `shows` and no presenter
hears nothing, because only the presenter asks. The presenter asks for topics at
every `mutation_committed`, its own installation's too, and in a member with no
app behind the container that question would end as `hive_no_route`; the
default edge is consulted only when no app's edge matched, and hands it back as
an answer of nobody — `show_topics` with an empty `show_app` and the question's
own body, which carries no topics. A data call names its app and never takes
it. The presenter itself may not declare `shows`: its question would come back
to it.

**Why the observers carry no guard, and why the channel-less exit rides with
them.** An app of a person hears the person's answers whatever carried them —
an operator's errand too; that is the wiring a live colony was corrected into.
A regular edge suppresses the member's guarded DEFAULT `./assistants -> .` on
every case it fires on, so an unguarded answer observer alone would swallow
every answer that names no channel; the regular exit beside it lets that answer
leave the member exactly once.

**The surfaces are both of them.** A tool v-lane starts at a generation's
surface, and a generation has two — `talky` for speech and `talky-chat` for the
typed conversation. The recipe draws every offer from both (`SURFACE_CALLERS`,
a property of the assistant level the way the credential askers are): a tool
only the spoken surface could call is a tool the typed one never sees. An offer
that names its `callers` (GH #981) is drawn from those brains instead -- the
core among them, which is how an app gives the brain it hands a run the tools
of that run.

**A device has to stand first.** The edges of `drives` end on a node the
declaration does not create; an edge onto a node that is not there routes into
the dead letters. The recipe reads no tree, so that is written here and not
checked.

A second app that listens to the same lane draws the same observer edge, and the
edge table holds an identical edge once — installing another app adds only its
own bindings.

What the four declarations that exist render, derived in
`crates/meclaw-cells/tests/misc_5/gh599_an_app_is_installed_from_what_it_declares.rs`
against the wiring a live colony carries for them:

| app | edges |
|---|---|
| `voice2vision` | 18 |
| `ambient` | 11 |
| `chat` | 8 |
| `colony-view` | 3 |

`templates/member/README.md` § *Installing an app* shows one wish and the
declaration it renders, and a test holds the two together.

## The design lane is a loop, and it is bounded four times

The composer is asked, it may call one of four tools, the results come back, and
it is asked again — until it answers with a manifest or until a bound stops it.
Four bounds, and each one buys something different:

| Bound | Where it lives | Default | What it stops |
|---|---|---|---|
| `BUILDER_MAX_ITER` | the condition of `./weave → ./compose` | 6 | a model that keeps looking and never writes |
| `BUILDER_WRITE_ROUNDS` | `params` of `weave` | 1 | the last round being spent looking as well |
| `max_calls` | `params` of the referenced `dispatcher` | 16 | one answer asking for forty tools at once |
| `BUILDER_MAX_REPAIRS` | the condition of the repair edge | 2 | a refusal being retried forever |
| `BUILDER_ROUND_IDLE_MS` | arithmetic in `weave` | 120000 | a fan-in waiting on a result that will never come |

The substrate's own guard is deliberately out of the game: the re-entry edge
declares `restore_ttl`, so the loop pays for one round at a time instead of
fitting all of them into one budget — about a dozen routing hops per round
against a default `ttl` of 64 (`docs/store-backed-tool-loop.en.md` § *The TTL
budget of one round*). That is why the four above have to carry. A TTL death
would be silent: straight to the dead-letter queue, no `reply_to` cascade, and
the `tool_call_id` waiting in `templates/tools/build-draft` would never close.

Three of the four are `params` of `weave` rather than environment variables, so
two builders in one colony are tuned apart and a mutation retunes one without
touching a colony-wide setting. A CEL condition cannot read `params`, so the two
bounds that live on an edge are written twice — as a literal on the edge that
enforces them and as a settings default in the cell that documents them — and
the two spellings are held to one number off the tree by
`crates/meclaw-cells/tests/builder/builder_bounds_agree_with_their_settings.rs`.

**Since `1.4.0` `BUILDER_MAX_ITER` is written a third time, in prose.** The
composer was never told how many rounds it had, and the measured cost of that is
the whole of #482: seven rounds of looking, the cap firing on an answer that was
still asking, and `no_manifest_in_answer` as the ending — paid for, and nothing
delivered. The head now names the number — as **re-entries**, which is what the
edge counts: the composer is asked once out of the brief and `max_iter` times
after that, so "six rounds" would have understated its own budget by one — and
says what to do at the end of it, which is to write the best manifest that
follows from what is known rather than ask once more: a draft the door refuses by name comes back on `in_receipt` and is
repairable, an empty answer comes back as nothing. A number in a prompt is still
a number on an edge, so the same test holds all three spellings to one value.

### The round the composer may not spend looking

**Since `1.4.1`.** The bound above was a bound the model could not see, and #485
measured what that costs: seven rounds, thirteen tool calls, **not one text
turn**, and the build ending on a code about the last answer rather than about
the budget. Eleven builds of that class ran in one rebuild; the only ones that
produced a manifest had a sentence in the *wish* telling the model not to call a
tool — which works for one turn, does not survive a repair round, and is a
workaround rather than a mechanism.

Three mechanisms replace it, and none of them is a sentence the model may weigh:

* **The budget rides in the prompt, recomputed every round.** `weave` already
  held both numbers — it stamps `hop.rounds_done` and `hop.round_capped` on
  every emission that closes a round — and kept them to itself. The re-briefing
  now carries a `system.budget` slot saying which round this is, how many may
  still call tools, and what happens at the end of them. It is a slot of its own
  rather than a paragraph appended to `instructions`, because the instructions
  are **parked** once per build (§ *The question survives in a row*) and a
  number written into them would be round 0's number forever. It is deliberately
  not named in `compose`'s `system_order`: the concatenation appends the slots
  that are not named there after the ones that are, so the budget lands **last**
  in the prompt — which is where a rule about *this* round belongs — and the
  declared order stays the two slots every other shipped `llm` cell declares.
* **The last `BUILDER_WRITE_ROUNDS` rounds are WRITING rounds: the tool menu is
  not published in them.** With no `system.tools`, the request carries no `tools`
  array, so a tool call is not a move the wire admits and the manifest is the
  only answer left. The research budget and the writing budget are two budgets
  for the same reason the repair budget is a third: a model that spends every
  round it has on looking has none left for the answer.
* **The re-briefing is authoritative.** The system tree now carries
  `"$replace": true` at its root (GH #264). An `llm` cell UPSERTS the system
  tree it is sent into its own `cell.db` per slot path, and this composer is ONE
  cell for every build in the colony — so a slot merely left out of a message is
  not gone, it is remembered. The first walk of the new writing round measured
  exactly that: the body carried no tools and the model answered
  `finish_reason: tool_calls`, because the menu of the round before was still in
  the store. The marker is also GH #477's *one spelling of the prompt* made true
  against residue: two builds in one colony cannot leak a prompt into each other.

And when the cap does fire, it says so. A capped thread reaches `normalise` with
`hop.round_capped` on it, and the two codes that mean *nothing usable was
written* — `no_manifest_in_answer`, `declarations_not_a_list` — become
**`design_budget_exhausted`**, carrying the rounds spent. Both old codes are true
sentences about the last turn and neither is the reason the build ended: "your
answer was not a list" sends a reader to look at an answer, "you ran out of
rounds" sends them to the wish, the corpus or the cap. The rename is narrow on
purpose — a capped round that *did* write a manifest still ships it, and a
composer that ASKED is still `wish_incomplete`, because a question is an answer
and the cap did not cause it.

### The sentence beside the bundle is not a dead letter

**Since `1.4.1`.** `dispatcher@1.2.0` splits one model answer into two emissions
when it carries content **and** tool calls: the bundle on `hop.route == 'calls'`,
the sentence beside it on `hop.route == 'answer'` with `hop.interim` set (GH
#378). This hive drew edges for `calls`, for `tool_name`, for `result` and a
default on `hop.route == 'tool'` — and none for `answer`. A hosted model narrates
while it calls, so **every narrating round left a `no_route` dead letter** beside
a round that otherwise worked: noise that hides real ones, and the one part of
the answer that could have carried a manifest, dropped unread.

`./dispatcher → ./weave` now carries it, and `weave` writes it into the round table
under the role `interim`. It is recorded and never replayed: an interim sentence
and its own bundle are ONE provider message, and re-entering the thread as a
second `assistant` turn would put it between a bundle and its results — a message
order no OpenAI-shaped endpoint accepts. `rebuild` skips the role for the same
reason it skips `caller` and `system`. The leg parks **without** a read-back, so
it never joins a round election it did not open.

### How a lane leaves a unit

**Since `1.4.1`.** The `ENDPOINTS` block of the briefing said that `.` is not an
endpoint and stopped there, and a design-lane wish asks for the other half more
often than for any other shape: a notice that must reach a unit's parent, an
answer that must leave a level. Measured twice — once as a model spending a whole
round budget deliberating about the contradiction, once as a manifest the door
refused with `edge_schema` — and the repair is a rule, not a refusal:

> Declare it ONE SCOPE UP and name the unit by its relative path: at the parent,
> `{"from": "./<unit>/<cell>", "to": "./<unit>"}`.

with the trap named beside it, because it is the reason the mistake is made:
**every shipped template spells exactly this lane `"to": "."` in its own
`params.graph`** — legal there, refused in a mutation (GH #487) — so the spelling
a model finds by looking a template up is the one the door will not take. The
block now says both, and says that a wish phrased from inside a unit ("leave the
member on the hold lane") is a declaration written at the organisation.

### A round trip is not a lane, and only one compartment can name its legs

**Since `1.5.1`.** The briefing taught lanes, conditions and modifiers and never
said what a cell does with the ANSWER that comes back on the lane its request
left on. Measured on a verification run: a composer drew the two-phase dedupe a
store that ships no constraints forces — ask what is already there, insert what
is new — and guarded the way back on `context.phase`, which the outbound edge had
set. `context` is persistent, so `phase` was still `'select'` on the answer to
the *insert*; the script re-entered its own write branch and the pair wrote
1 200 rows for 40 distinct links before the TTL stopped it
([#521](https://github.com/mmeyerlein/meclaw/issues/521)).

The `ROUND TRIP` block is the rule that was missing, and it is one asymmetry:

> `hop` is SINGLE-HOP — replaced on every emission, so nothing you stamped on the
> way out survives the answer. `context` is PERSISTENT — carried, and therefore
> identical on every leg. So a return edge is guarded on a field of the ANSWER,
> and POSITIVELY.

with the store's own spelling beside it (`hop.operation` is `select`, `insert`,
or `bundle` as soon as the message carried more than one call) and the second
half nobody remembers: the answer no guarded edge takes needs a home — a second
edge, or one with `"default": true` — or it dead-letters as `no_route`. The
negative shape the rule forbids, *anything that is not a fresh request*, is the
one `workshop/cookbook/reply-to-fallback-loops.md` is named after, and the
librarian this hive refs already recognises its own second phase the right way.

## Four eyes, and no hand

| Tool | Answers the refusal | Reads |
|---|---|---|
| `catalogue_lookup` | `requirement_missing` | the corpus row that opens `CONTRACT —` |
| `librarian_search` | a shape written from memory | the spec, the cookbook, the rewiring doc |
| `graph_read` | the ISLAND | `/colony/graph` — activity is edge-derived, so it SHOWS |
| `registry_read` | the wrong template, named plausibly | `/colony/registry` — what actually stands where |

Each one answers a refusal this system has really produced in a measured
build run (`CHANGELOG.md` § 0.26.0). That is the difference
between this and a general harness: the vocabulary is closed, and its closedness
is a property of the files
(`crates/meclaw-cells/tests/builder/builder_tool_vocabulary_is_closed.rs`).

There is no fifth tool that applies anything. Submitting stays with whoever
asked, under the identity the substrate stamped on the envelope — ADR-0015
decision (2), amended on 2026-08-27 only in the shape of one assertion, not in
what it decides.

There is also one answer the four eyes cannot give: **no template does this**.
`catalogue_lookup` is FTS5 and always returns its best hits, so from the
caller's side *not found* and *found something adjacent* look alike — asked for
a `code` cell template on its last round, it answered with a cookbook page on
scheduled workflows, a rewiring section and `archive-bridge`, all plausible
neighbours and none of them a class to name. A caller that cannot tell the two
apart has no reason to stop asking. So the head states the absence outright,
for the four types that have none, and points at `add_templates` instead of at
another query (#482). Making the catalogue itself answer *no template by that
name, here are the names there are* would end the loop one round earlier and is
the open half of that issue.

### The question survives in a row, and so does the prompt

`brief` runs **once** per build. Everything after round 0 is assembled by the
fan-in out of the round table, so a turn that was never written into that table
exists nowhere one hop later. Two of them were not: the `user` turn carrying the
request, and the `system` tree carrying the grammar, the endpoint rule, the scope
line and the four tool schemas.

Measured (GH #477): a wish went in, the composer opened with two
`catalogue_lookup` calls — the first move the briefing asks for — the fan-in
closed the round, and the body that re-entered `./compose` held two `tool_call`
turns and two `tool_result` turns and nothing else. The model answered by asking
what it was supposed to build; `normalise` named that `wish_incomplete`; the
build was over, with nothing having gone wrong anywhere.

So `brief` parks both, in one bundle over the edge `./brief → ./transcript`, and
it emits that leg **first**: a multi-send is dispatched in plain order, and the
composer's answer still has to cross a model, the dispatcher and a tool before
the fan-in reads the slate back. `weave` reads them back on every route that
re-enters the composer — `fire` and `repair` alike — the `user` row as a turn
(`rebuild` already sorted `user` ahead of the `assistant` of its round; the role
was provided for in the sort key and had never been written), the `system` row
**not** as a turn but as the body's `system` slot, verbatim. One spelling of the
prompt, never two.

The `draft` route deliberately carries neither: it leaves for `normalise`, which
reads a manifest out of the last turn and has no use for a prompt.

Why no case caught it: every scenario case of the design lane drives a stub model
(`workshop/evals/builder-scenarios/answers/*.json`) that answers by position and
never reads its prompt, and a stub cannot notice a missing question. Pinned by
`crates/meclaw-cells/tests/round_1/gh477_the_second_round_still_knows_the_question.rs`,
which asserts the PROMPT and no answer at all.

### What the corpus publishes, and what it used to withhold

**Since `1.4.1`, and it is two repairs of one shape** — the shape the `CONTRACT —`
line was the first instance of: a rule the briefing states exactly, whose data
the corpus does not carry.

* **The level edge sets (GH #486).** The `LEVELS` block tells the composer that a
  level's edges are a fixed set, forbids inventing a subset, gives the counts —
  and named the *fast lane's* renderer as where the sets live, which is the one
  place a design-lane build cannot reach. Two measured builds spent all seven
  rounds reconstructing `grow-screen.json` from prose, one guard at a time.
  `examples/organism/grow-*.json` are the six rendered sets and are byte-pinned
  against that renderer, so they are now indexed — **condensed**, one row per
  level, because `grow-member.json` is 2 934 characters and the retrieving cell
  hands the model 1 200 of them: a fixed set published half is worse than one not
  published, because it looks complete.
* **The store schemas (GH #483).** `seed_rows` must name a table the target
  store's `params.schema` declares and may use no key that is not a declared
  column — and no shipped store's tables or columns were in any chunk. A wish
  needing exactly one `seed_rows` declaration spent seven rounds guessing column
  names, none of them real. The corpus now carries one row per **table** (the
  unit a `seed_rows` entry addresses, and the unit small enough to arrive whole),
  and every catalogue row opens with a second contract line beside `CONTRACT —`:

  ```
  STORES — `argus@<its version>` carries 2 store cell(s): ./charter (tables:
  goals, rules), ./receipts (tables: cycles, waits). …
  ```

  ahead of the truncation, for the same reason the contract line leads.

And the catalogue is now the catalogue. `./lib` has always stamped
`hop.lib_kind = "template"` for a `catalogue_lookup`, and its own contract
published that as *"the same corpus filtered to the rows that open with
`CONTRACT —`"* — but nothing read the key, so both tools ran one unfiltered BM25
query. Measured: `catalogue_lookup "member"` answered with `org` at position one
and `member` at position four, as a continuation chunk. `builder-librarian`'s
retriever now passes the kind through to the store's `where`, which costs one key
and no second query. `librarian_search` stays unfiltered, and it is how the level
rows and the store rows are reached.

### The two eyes carry their own coordinate

A `/colony` read is not a cell: it has no `cell.db`, no timer and no context of
its own, and a reply to it starts a FRESH trace. So nothing of the round survives
the roundtrip except what the question itself carried. That is the `tag`, an echo
field this wave put on `GraphQuery` and `RegistryQuery`, and it holds the whole
coordinate rather than the build alone — `<build_id>.<iter>.<repairs>#<tool_call_id>`,
truncated to 64 characters rather than refused. `eyes` reads it back off the
answer and puts the three numbers into `hop` again, where the edge to `weave`
lifts them into `context`. Correlation is therefore a property of the message,
not of a cell keeping notes: two builds and two rounds may be in flight at once
and no answer can land in the wrong one. A round number that went missing here
would leave a CEL modifier without its key, and a failed modifier SKIPS the edge
— which is why the tag carries all three and never some of them.

### The fan-in carries the caller, and the round table is where it survives

The three coordinates above are what the **loop** needs. What the **caller**
needs — `build_call_id`, `agent`, `build_op`, `build_scope` — was on no list, and
that was decided by a race rather than by a rule: the slate of a round is read by
the leg that arrives **last**, and it is that leg's `context` that travels on. A
`lib` leg comes back on the build's own chain and carries everything; an eye's
reply starts a fresh trace and carries the three restored numbers and nothing
else. Four legs a round and three rounds, and one measured build lost the race
once — the draft came back under an empty `tool_call_id` and the tool round that
had asked for it never closed (GH #460).

So the loop writes the caller down. `weave` parks a `caller` row in the round
table on route `calls` — the one leg of a round that is always on the build's own
chain — and reads it back off the slate whenever a round is decided, newest row
first and never an empty one over a named one. From there the six keys ride the
hop of every emission, present and empty rather than absent, and each edge out of
`./weave` lifts them into `context` again. It is the same move `normalise` makes
for the digest binding, one compartment over: a value that is recomputed from
rows cannot be lost by a hop that forgets to pass it on.

**Six, because the DOOR is one of them.** `meclaw-os` stamps `build_caller` —
and `build_auto_submit` beside it — once at its rim, and the four edges out of
`./builder` read them back to decide between the operator's front door and
`./orgs`. They were lost to exactly the two breaks above, and to a third thing
besides: the row was parked only when a `build_call_id` was named, and an
operator-driven build has none — there is no agent tool call behind a person at
the front door, so the one build whose door could not be recovered any other way
was the one build that never wrote a row. Measured (GH #480): an operator build
whose composer called `graph_read` had its answer delivered into an organisation,
where it ended as `hive_no_route`; the same build calling `catalogue_lookup`
instead kept the key, because that leg travels on the build's own chain. Which
door the answer found depended on which tool the model reached for. The row is
now parked whenever the context names **any** of the six, and both door keys ride
back with the other four.

The severity is the draft lane rather than the error lane: an operator build that
consults the graph and then *succeeds* delivered its manifest into an
organisation — and in a fresh colony `./orgs` is empty by construction, so that
is a silent dead letter, the exact failure GH #469 was opened to remove. What
this repair did **not** reach was the fast lane, and § *The fast lane writes its
own two rows* below is what it took to close that half.

`orig_request` stays in the row and never reaches the hop. It is prose, a header
is not where prose belongs, and the only cell that reads it —
`builder-librarian/retrieve` — re-sets it from its own `hop.orig` on every
lookup. The row is the record; the hop stays short.

Pinned by `crates/meclaw-cells/tests/misc_4/gh460_the_caller_survives_a_lost_race.rs`,
which lets the wrong eye win, and by
`crates/meclaw-cells/tests/misc_4/gh480_an_operator_keeps_its_door_across_a_trace_break.rs`,
which breaks the chain both measured ways and checks that the names the builder
restores are the names the shell guards on.

## A refusal comes back, twice at most

A draft refused at the mutation door returns to this hive on `in_receipt`, and
the code is NAMED in the turn the composer sees: `requirement_missing`,
`scope_out_of_bounds`, `schema`. A refusal a model cannot name is one it cannot
repair. After `BUILDER_MAX_REPAIRS` the build stops on the `error` lane carrying
that same code — never as silence, and never as an empty manifest.

**The attempt count is counted, not carried, and that is not a detail.** A
receipt arrives on a foreign message chain — the submitter parked the build and
popped it from its OWN store — so `context` does not survive the trip and there
is no counter riding along to increment. What bridges it is a row: `normalise`
writes a binding line when it mints a digest (`manifest_sha256 → build_id`), and
`weave` adopts the receipt over that line and then counts the `receipt` rows the
transcript holds for that build. The repair edge reads the resulting `hop.repairs`
and refuses to fire above the cap. A number that is recomputed from rows cannot
be lost by a hop that forgets to pass it on.

**And so is the ROUND count, since GH #501.** It was not, and the omission was
worth a whole second budget: `context.iter` is what the loop's cap reads, the
receipt lane arrives without it, and a repair stamped with a zero re-entered a
loop whose only guard is `int(context.iter) < 6` — on a wish whose briefing had
named six rounds and no more. The slate carries an `iter` on every row of the
build, so the read-back takes the highest of them as the round the build reached
and stamps the repair with that. Only there: on the loop's own chain the context
*is* the counter, and it is the one that is right, because the slate may hold
rows of a round that has not been decided yet.

### The fast lane writes its own two rows

A recipe asks no model, so nothing on that lane ever opened a round, so nothing
was ever written down. A refusal to a model-free build therefore reached `weave`
with a digest nobody in the hive claimed and left again as `build_unknown` — into
`./orgs`, which in a fresh colony is empty by construction. The named refusal
(`template_missing`, measured) was a silent dead letter, and the door it should
have gone back to was on the message that opened the build (GH #480).

`recipes` now writes the same two rows the design lane writes: the caller, and
the digest binding that says which build owns those bytes. Two decisions carry
it:

- **The build id is the digest.** A fast-lane build has no other identity — no
  composer opened a round to mint one — and the digest is the one handle that
  survives the submitter's chain, because the submitter parks and pops a
  submission under it.
- **A model-free build gets no repair round.** That was the open question, and
  this is the answer: a recipe is a pure function of the wish. There is no
  composer behind it, no thread to hand back and no question to re-ask, so a
  repair round would call a model that never ran to re-derive bytes that were
  already determined. The caller row carries `build_lane: "recipe"`, `weave`
  reads the mark on the read-back, and the refusal takes the short road instead —
  named on the `error` lane, at the door the build came from.

A **refused** recipe writes nothing: a build that produced no bytes has no digest
to be refused under later, and a row nobody can reach is a slate that only grows.
The binding travels on its own `bind` route rather than on `recipe`, because both
`./recipes -> .` edges match on `hop.operation == 'recipe'` and a binding wearing
that operation would leave the hive as a second answer to the same wish.

Pinned by `crates/meclaw-cells/tests/misc_4/gh480_a_model_free_build_keeps_its_door.rs`
and `crates/meclaw-cells/tests/round_1/gh501_a_repair_does_not_restart_the_round_budget.rs`.

### Nothing this hive remembers about itself leaves it

`params.ports` is `[]` and the rim is where the hive's own memory ends. Seven
context keys are set on interior edges — `agent`, `build_id`, `build_op`,
`build_scope`, `lib_call_id`, `repairs`, `store_origin` — and every one of the
seven `X -> .` edges clears them with `delete_context`. Context is persistent for
the life of a chain and nothing removes it on its own, so a marker that survives
an exit edge rides on the caller's next message, where a cell that reads the
marker *before* it reads its inbound lane answers this hive's echo (GH #481,
GH #490, and structurally the whole library — GH #494, closed for this template
and `builder-librarian` as GH #499).

Three keys are deliberately not on that list, and each for a reason somebody else
reads them:

- `build_caller` and `build_auto_submit` — `meclaw-os` stamps them at its rim and
  its four `./builder -> X` edges decide the door on them.
- `build_call_id` — `templates/tools` sets it on its own exit edge and
  `tools/build-draft` and `tools/build-apply` read it back off `context` when the answer
  returns through their `in_build_result` door. Clearing it here would leave the
  assistant's build tool call open forever.

The rule is `templates/README.md` § *The hive boundary*, authoring rule 5; the
sweep that measures it is `workshop/tools/hive_context_sweep.py`, and
`crates/meclaw-cells/tests/misc_4/gh494_no_interior_marker_leaves_a_hive.rs` holds it for
every shipped hive.

## The digest, and why it exists

The draft travels down into a chat as a `tool_result`. A human reads it. The
model then repeats it in the second tool call, the one that submits.

A model that reformats, reorders or quietly drops a declaration on the way
produces a manifest that LOOKS like the one that was approved. The digest is
taken over the canonical bytes of the declaration list — keys sorted, no spaces,
no ascii escaping — and travels with the draft, so the submitter can refuse a
changed manifest **by name** instead of applying it by luck.

The same two functions live in three shipped scripts (`recipes`, `normalise`,
and the submitter), because a `code` cell has no shared helper. They sit between
the markers `# --8<-- digest-helper` and `# --8<-- end`, and
`gh425_the_digest_is_one_definition` compares them byte for byte off the tree:
a copy that drifts turns the integrity check into a coin flip that always says
no.

## What it is not

- **Not an applier.** See above; it is a fact about the files.
- **Not an approver.** Whether a draft may be applied is decided where it is
  submitted, not where it is drawn.
- **Not a second corpus.** Retrieval is `builder-librarian`, referenced.
- **Not transactional.** A manifest rolls FORWARD and stops at the first
  refusal, with no rollback. That is why the ORDER of the declarations a recipe
  renders is semantics rather than taste.
- **Not a writer.** No disk, no rescan, no staging. A reusable template becomes
  a declaration in the manifest, not a side channel.

## Configuration

| Variable | What it is |
|---|---|
| `MODEL_BUILDER` | the model the composer asks |
| `LOCAL_LLM_BASE_URL` | the OpenAI-shaped endpoint it asks at |
| `OPENROUTER_HTTP_REFERER` / `OPENROUTER_X_TITLE` | the app attribution of `compose` (`http_referer` / `x_title`, defaults `https://meclaw.ai` / `MeClaw`), sent as the `HTTP-Referer` / `X-Title` headers; a set renames the app through `override_params` |
| *(none)* | the credential is no environment value (#801). As shipped `compose` holds no grant and sends no `Authorization` header (GH #271), which is right for a keyless local endpoint; an endpoint that wants a key gets it through `credential_grant_id` (`override_params`) and `meclaw --vault-add cred:local-llm` (stdin, unlockable vault) |

The four settings of the `recipes` cell are params, set with `override_params` on the builder:
`member_screen_template`, `member_app_template`, `screen_mount` (see *A member grows a screen*
above) and, since `1.14.0`, `model_registry_scope` (see *A grown brain is a subscriber*).

The retrieval knobs are NOT here any more. Since `builder-librarian@2.2.0`
([#138](https://github.com/mmeyerlein/meclaw/issues/138)) they are params of
that template's `./retrieve` cell, set with `override_params` on the librarian a
builder is wired to rather than colony-wide -- which is what lets two builders
in one colony brief at different widths:

| param of `builder-librarian/retrieve` | What it is |
|---|---|
| `topk` | how many corpus chunks the briefing carries |

The briefing's width is no knob any more ([#1085](https://github.com/mmeyerlein/meclaw/issues/1085)):
it is a tool result's share of the reading model's window, rows whole while they fit, the
first one over it cut with the mark and the rest named as dropped.

## One walk of the whole lane, with a real model

The composing lane has been walked end to end against a live model rather than a
stub: one sentence naming three stages went in, a draft with a digest came back,
the requester repeated it verbatim, the submitter had it checked and carried it
to the mutation door, and the subtree it declared was read back out of
`/colony/graph` afterwards. The scenario case that performs it names the model it
used, and the model was a free one — the walk cost nothing.

What that shows is that the lane carries a manifest a model wrote. It is one
walk, and the three limits it exposed belong beside it:

- **It was a template instantiation, not a composition.** Asked for a collector,
  a summarizer and a store, the model answered with one `add_nodes` naming a
  shipped composite that already carries those roles. A cheaper answer, and a
  legitimate one — but not evidence that the composer builds cells.
- **What it grew was an island.** `add_nodes` without a crossing `add_edges`
  produces a subtree that is registered and wired inside itself and that nothing
  can reach: activation is edge-derived, and the manifest declared no crossing
  edge. A build order that wants a reachable structure has to say where it
  attaches.
- **It is not a rate.** On the free tier the walk succeeded and then failed
  repeatedly, every time on the manifest the model produced —
  `no_manifest_in_answer`, `template_missing`, `declarations_not_a_list`,
  `schema` — and never on the lane itself. The case is therefore gated behind an
  explicit `model-dependent` class: a red run of it is a statement about the
  model, not about the substrate.

### And one walk whose structure lives

The first two of those three limits were properties of the free model's answer,
not of the lane, and the same walk on a capable hosted model shows it. On
2026-08-27 the case was run against the model the private colony uses as its
brain, on a throwaway colony, and the manifest it wrote was **applied and came up
alive**: one declaration, four units placed under `/os/orgs/acme/apps`, three
edges crossing between them, every one of the seventeen resulting cells `active`
in the registry — a composition, not a composite instantiation, and not an
island. The declaration carried the `ctx` its templates demanded.

That took three fixes over three rounds, and each one moved the failure one level
up rather than removing it: the entry-shape grammar (three `schema` refusals
before it), the composer's `max_tokens` (a reasoning model spent 2048 on thinking
and returned an empty answer), and the catalogue contract line
(`requirement_missing`). The whole measurement is written up in
`CHANGELOG.md` § 0.26.0.

What it still does **not** show is template CHOICE. The model reached for
`research-assistant` as a collector and `submit` as a store — names that read
right and describe something else — and it wrote its `ctx.model` as an invented
literal rather than one it had been given. The structure lives; whether it is the
structure the sentence asked for is a different question, and an open one.

### The two caps the composer runs on

`compose` declares three numbers that belong together, and reading any one of
them alone gets the lane wrong:

| | value | why |
|---|---|---|
| `params.external_timeout_ms` | 3 058 000 | the operation timeout (A): how long ONE model call may take before the cell emits a clean `provider_timeout` and carries on. Since GH #1097 derived by the timeout chain (`docs/cell-types.md` § llm) from the row the composer is born on (`openai/gpt-6.1-sol`, `contract.settings.external_timeout_ms_row`) |
| `cell.message_timeout` | 3 364 000 | the substrate backstop (B), A plus the backstop margin of the chain (10 s, at least 10 %), so that A always fires first — `docs/meclaw-overview.md` § Timeouts, "B generous, A precise" |
| `params.max_tokens` | 0 | the completion budget, and **reasoning spends it too**. Since GH #1097 (R-HK-13) the cell names no cap of its own: the request carries the model's catalogue `max_output` |

The two caps were both measured, and both measurements first looked like
statements about the model.

**B was missing entirely.** Until `builder@1.0.3` this file declared A and said
nothing about B, so B fell to the colony default of 60 s and killed the cell
before the 170 s call it was supposed to outlast. A run series over 34 builds
(`CHANGELOG.md` § 0.27.0) read that as "high
reasoning breaks the builder": `reasoning_effort: high` died at the backstop in
5 of 6 runs, `low` in none of them, for the plain reason that reasoning depth
lengthens exactly the call the backstop was cutting. Nine more shipped `llm`
cells carried the same inversion; the gate that now forbids it is
`crates/meclaw-cells/tests/llm/a_shipped_llm_backstop_outlasts_its_own_call.rs`.

**`max_tokens` is a budget the thinking eats first.** On the OpenAI-compatible
wire this cell speaks, reasoning tokens are completion tokens: they are billed
as `completion_tokens`, they are itemised under
`completion_tokens_details.reasoning_tokens`, and they count against
`max_tokens` — so a model that thinks past the cap returns
`finish_reason: "length"` with an **empty** answer rather than a truncated one.
That is not inferred, it is what the runs returned: 2 of 4 `effort: high` runs
came back at exactly 8192 completion tokens with nothing written, while the same
lane without a reasoning field spent 679–2119. 2048 was raised to 8192 for this
reason once already and was still not enough, and 16 384 — twice the budget that
was measurably exhausted — left roughly 6 000 tokens of answer under the largest
observed reasoning spend.

**Since GH #1097 it is the catalogue's `max_output`** (R-HK-13: an output cap belongs to the catalogue row, not to the cell); the history below is why a small cap failed.

**From `1.2.0` it was 32 768**, and the reason is arithmetic rather than
appetite. The wish this template exists for is now a whole agent: an
organisation, a person, a generation and a channel is four declarations and
**40** edges, and an edge with a guard and a modifier costs 60–120 tokens of
JSON. That is 4 000–5 000 tokens of answer before a single word of prose, on top
of a reasoning spend that has been measured at 8 192. The old cap left the
composer writing the last third of a manifest under the same condition that
produced the empty answers: `finish_reason: "length"` and nothing usable.

Rendering the edges instead of generating them is the structural half of the
same fix — a wish that takes the `grow_level` lane spends **zero** completion
tokens on those 40 edges — but the design lane still exists precisely for the
wish that is not exactly one recipe, and that is the lane this cap protects.

It is a cap, not an allocation: a lane that does not think does not spend it, and
the runs that answered cost the same as before. The operation timeout is
unchanged at 170 s and stays the binding constraint for a maximum-length answer,
which it already was at 16 384.

There is deliberately **no environment knob** for either. Both are properties of
what this cell does, not of where it runs; an operator who needs different ones
overrides the `params` of the instance, which is what `params` are for.
