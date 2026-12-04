# `affinity@4.0.0`

The curated record of the people and agents a colony knows -- as one hive of existing
cell types. No new cell type, no Rust, and no model: every judgement in here is a
comparison, so a brief costs nothing, and since 3.10.2 there is no push tick at all:
a write is the event that runs the push (R-AG-1).

Six cells:

| path | type | role |
|---|---|---|
| `store` | `store` | the domain: entities, classes, entries, protected entries, relations, trust, disclosure, subscribers, proposals, audit -- plus `port_scratch`, which is not domain at all (§ The seed) |
| `brief` | `code` | the only reader of the domain -- audience filter and pack rendering. Appends its own `audit` row per brief. Runs `warm` since 3.10.1 (#1021): one brief request is six runs in series (the request, then one per store phase), and it keeps no state between messages and reads stdin as text only |
| `gate` | `code` | the only writer of the domain -- the intake of proposed facts, the ops of the judge (§ Entries and the judge), minting, audit. Runs `warm` since 3.6.0 (#852): it sits under every member door, keeps no state between messages and reads stdin as text only |
| `push` | `code` | push-on-change: hashes what a subscriber would get, and stays silent when it did not move. Writes that hash and `sent_at` back onto the subscriber row only when the pack's receipt comes back clean on `in_pack_ack` (GH #877); until then it resends on the next tick and then after a wait that doubles up to six hours, and a refused receipt parks the pack until it changes (`subscribers.retry`). A `query_timeout` from its clock or its store is transient: said on the error lane, and the resend watchdog is ordered again for the first wait. Plus an `audit` row per tick |
| `clock` | `timer` | the resend watchdog of `push`: one one-shot for the earliest unconfirmed pack, re-armed by `push` (R-AG-1, no tick) |
| `porter` | `code` | the transfer lane: walks the record out as a versioned document, takes one part back into a running hive. It transfers and decides nothing (§ Taking the record out) |

**This is the first hive with a domain of its own.** Memory produces the raw material
(extracted, unkuratiert, with a confidence); affinity decides. The way from there to
here is the `proposals` table and nothing else, and for a question like *who is X to me*
only affinity is quoted. Memory is allowed to be wrong; affinity has to have decided.

## What it delivers

- **Persons and agents in ONE vocabulary, one fact per row.** Since 4.0.0
  ([#1552](https://github.com/mmeyerlein/meclaw/issues/1552)) an entity row holds no document:
  it carries kind, display name, owner, status and `mx`, and what is known about somebody is
  one `entries` row per fact, each with its class, its origin, its round and its history. A
  member, a channel voice and an agent core are the same shape, which is what lets `brief`
  answer *who am I* and *who am I talking to* out of one record (§ Entries and the judge).
- **Relations as a table, not as prose.** A relationship of two entities is an addressable
  edge, not a sentence about a person. So relations live in their own table, cut
  **exactly on the `traverse` signature** (`src`/`dst`/`kind`/`weight`). *Who is Sam to
  Alex* is therefore ONE store op over two hops, not a graph walk in a script.
- **Visibility as rows, and fail-closed.** A field reaches an audience because a
  `disclosure` row named it -- never because no rule forbade it. An audience with no row at
  all does not even cause the record to be read: the denial happens one read earlier, and
  the only thing that leaves is an audit line.
- **An audience is a SET, not a name** (GH #154). A fact that surfaced in a conversation is
  implicitly released to exactly the people who were there, and never beyond. So a row
  carries `audience_set`, and `brief` uses it iff the CURRENT round is a **subset** of it:

  | origin | later round | verdict |
  |---|---|---|
  | `{e,a,b}` | `{e,a,b,c}` | not a subset -- **must not be used** |
  | `{e,a,b}` | `{e,a}` | subset -- may be used |
  | `{e,a}` (a told the agent about b) | `{e,b}` | not a subset -- a confidence stays one |

  Two things fall out of the rule rather than out of extra code: hearsay never surfaces in
  front of its subject, and a four-person round can only use what all four were present
  for. Strict and fail-closed, including for a participant's own 1:1 self-disclosures --
  the obvious softening (`subject == speaker == present`) is a decision that has not been
  taken, not an oversight. A row addressed to `*` stays universal; a row from before the
  rule is read as its addressee alone, the narrowest reading that cannot widen anything by
  accident.
- **And the round is DECLARED, or there is no answer** (GH #306). The round is the other
  half of the rule, and it is edge truth exactly like the asker: the caller carries it as
  `hop.audience_set` (a JSON array of participant ids) and the door edge promotes it to
  `context.audience_set`, or the caller's own edge promotes that key and the door leaves it
  standing. Inside the lane it then rides in the carry through every store round trip,
  because a `code` cell has no `cell.db`.

  **A round nobody declared is refused** -- `no_round`, its own reason code in the `audit`
  table -- and the previous fallback of reading it as "the asker alone" is gone. That
  fallback called itself the safe reading and was the opposite: for a SUBSET test, `{asker}`
  is the WIDEST set that can be handed in, because every release naming the asker passes it
  whoever else is in the room. Until this issue no modifier in the whole library wrote the
  round under the name this hive read, so `{asker}` was not merely the default, it was the
  only value that ever reached the gate -- the refusal half of the rule was dead code in
  every colony that ever booted, and a round of `{a,b,c,d}` read a row released to
  `{a,b,c}` with the fourth participant unreportable. A 1:1 lane says so out loud (`["a"]`,
  or a declared empty `[]`) rather than being assumed.

  **The round has ONE name, and it is `audience_set`**
  ([#330](https://github.com/mmeyerlein/meclaw/issues/330)). It was not always so: this hive
  read the round under an internal name of its own while every round producer that ships
  writes `context.audience_set` -- `session-keeper`, `memory-drain`, and the receptionist's
  ingress edge per ADR-0002 E8 -- and *nothing bridged the two*. That divergence is why the
  gate could stand open unnoticed: nobody wired the key because the rest of the colony spells
  it differently. The colony's spelling won and the hive's was withdrawn. `context.participants`
  was this hive's internal name for the round until GH #330; it is retired, not aliased -- a
  request that declares its round only under the old name is refused `no_round`.
  **No template may ever introduce a second name for it**: a second spelling is not a
  convenience, it is a second gate that can stand open while the first one reads shut.
- **Identity in the subscriber's own prompt -- through one door.** The pack leaves as
  `system.identity`, `system.peer`, `system.relationship` and `system.channel`, and an `llm`
  cell accumulates what it is handed per path in its own `cell.db`: an attune at birth and
  every later change update only the slot that moved. A generation's brain is not reached
  that way. The pack reaches the subscriber's brain only through `in_pack`, which admits
  `identity`, `persona`, `handover` and `instructions` -- the collector's closed list
  (`PACK_SLOTS`) -- and refuses a pack that names any other family whole (`slot_unknown`). A
  subscription meant to land in a brain therefore asks for `identity` or `brain`; `peer`,
  `relationship` and `channel` answer a caller on the tool lane (`out_brief`).
  What a turn needs about its COUNTERPART reaches a generation's brain as the per-turn brief
  instead (`collector` since 4.3.0, [#834](https://github.com/mmeyerlein/meclaw/issues/834)), never as
  a pushed slot.
- **And the agent's own identity has its durable home here too** (GH #488). The `system.*`
  tree of a brain is a delivered COPY; what an agent is and how it answers lives in the
  reserved `mx.brain` subtree of its own entity record, is asked for by the fifth request
  slot `brain`, and therefore travels on the export lane this hive already has. Until then
  those slots existed only in a brain's `cell.db`, nothing exported them and a rebuilt
  colony greeted its own agent as the vendor's default assistant. See § The agent's own
  identity lives here.
- **And every slot carries its own rendering** (GH #258). The right *place* is not yet the
  right *shape*. An `llm` cell flattens what arrives in `system.*` into leaves, stopping at
  the first object that carries a `text` key, and concatenates exactly those `text` values
  into the prompt. The pack had none anywhere, so it produced no leaf at all -- nothing
  persisted, nothing rendered, and the subscriber's model answered from whatever else it
  had while the audit table said `ok`. Each slot on `system` therefore ships its structure
  and, at the top of the same object, a `text` rendering of it: `path: value` lines under a heading
  that names the subject, because a leaf reaches the prompt on its own and has to say what
  it is about. The `text` sits at the top so the leaf walk stops there and the four slots
  stay exactly four -- which is also what keeps a subscriber that pins `system_writable` to
  them accepting the write.
- **And a push costs a write, not a call** (GH #263). An `llm` cell stays silent for a
  body with **no** `messages[]` at all -- it persists the slots and returns. So the push
  lane carries `system` and nothing else, which is the shape that silence rule is written
  for. It used to carry the tool lane's `tool_result` as well, because both lanes left
  through one `answer()`: every changed subject then bought the subscriber an inference,
  on a tool result answering a call it never opened -- an orphan a real provider answers
  with a 400 rather than with silence. A push with nothing to disclose now says nothing
  at all, because an empty body is not silence to an `llm` cell, it is a parse error.
- **And the same pack on the tool lane** (GH #242). A sealed agent hive delivers a tool
  answer as `messages[]` alone -- the `system` slot does not survive the boundary -- so an
  answer that travelled only there reached the asking model as a receipt line with nothing
  behind it. The `tool_result` therefore carries the receipt line and, below it, the pack
  as JSON -- every slot's structure, key for key, without the `text` rendering the push
  lane needs, and with non-ASCII characters as they are (GH #864). A model on the tool lane
  reads the JSON itself; with the rendering beside it every released value stood there
  twice, and a brief with a 1,600-character channel persona grew from 2,174 to 4,309
  characters -- past the collector's `tool_chars` of 4,000, which cut the `peer` slot's
  `trust_rank` off before the model saw it. One disclosure decision, two lanes, each in the
  shape its reader needs -- the push lane with the rendering, the tool lane with the structure
  alone: which one a caller reads is a fact about its wiring, not about what it is allowed to
  see. `mx.brain` families keep their `{"text": ...}` leaves on both lanes, because
  those texts are the content and not a rendering of it.
- **The answer names the call it answers** (GH #241). A `code` cell has no `cell.db`, so
  the id of the tool call rides in the lane's carry through every store round trip. Before
  that it was read from a context key nothing wrote, and every brief served after a store
  read left with an empty id -- which closes no fan-in, so the asking turn ended in its
  idle window while the audit table said `ok`.
- **A correction never deletes.** A new entity row supersedes the active one by status, a new
  state of an entry is a new row that the old one points to (`superseded_by`); a
  withdrawn relation gets `status: retracted`; a narrowed release is a newer `disclosure`
  row that `brief` prefers. No branch of `gate` emits `delete` -- see the honest note below
  about what that promise is worth.

## Cells and lanes

```
affinity/                     hive  -- scope marker, ten internal edges
  store/                      store -- 10 domain tables + `port_scratch` + 2 store-owned alias tables
    seed/{entities,classes,entries,relations,trust,disclosure,subscribers}.jsonl
  brief/                      code  -- read port: who -> trust -> disclosure -> traverse -> entity
  gate/                       code  -- write port: validate -> store ops -> audit -> ack
  push/                       code  -- change detector, renders nothing itself
  clock/                      timer -- the resend watchdog
  porter/                     code  -- transfer port: the record out as a document, one part back in
```

A `code` cell has no `cell.db`, so a lane that needs several reads keeps its state on the
wire: `brief`, `push` and `porter` emit their phase and their carry on the **hop**, the
internal edge promotes both to **context**, and the store's answer brings them back. The store
round trip *is* the cell's memory. That is why this hive has ten internal edges and not five.

### Ports

| port | direction | lane |
|---|---|---|
| `in_brief` | in -> the **hive path** | the request as a `tool_call` turn (`{subject, channel, slots}`), plus TWO facts a body may never carry: `hop.audience` (who asks) and `hop.audience_set` (the round, a JSON array of participant ids). The door edge promotes both to `context.asker` and `context.audience_set` -- a caller that promotes those keys on its own edge is served the same way, and **wins** where both exist (see § Identity comes from the edge). `participants` is **retired, not aliased** ([#330](https://github.com/mmeyerlein/meclaw/issues/330); see the retraction note under the audience-SET rule) -- a request that spells the round that way declared no round at all. **Both facts are required** -- no asker is `no_audience`, no round is `no_round`, and either is a denial with an `audit` row and no `system` slot at all |
| `in_brief` `{"op": "list"}` | in -> the **hive path** | (GH #965) the PEOPLE the round may see the name of, not a brief: same edge truth (`context.asker`, `context.audience_set`), one disclosure read over all subjects, R-AF-3 and newest-row-per-path exactly as the brief, and of each person only the released name parts (`released_name`, the `who.name` rule of PP-S3-10 / the slot head of GH #939) and nothing else -- no participant reference (the people listed are absent ones), alphabetical by that name. A person no usable row releases a name part of is absent -- no entry; the asker is never listed; no asker or no round answers the empty list. Answered on `answer` with the body slots `op: list`, `ok`, `people: [{name}]` beside the `tool_result`. The screen reads it through the builder's `reads_residents` |
| `out_brief` | `./brief` -> the asking `llm` cell, or an agent hive's tool lane | `hop.route == 'answer' && hop.subscriber == ''`: the `system.*` slots the request asked for **and** the same pack as JSON in the `tool_result` (its structure without the per-slot `text` rendering, since 3.6.1, #864), under the id of the call being answered, plus the body slot `who {ref, name, identity, known}` -- on the served brief and on every refusal after the subject was read whose subject is in the round (§ Who is speaking, since 3.6.0) |
| `in_propose` | in -> the **hive path** | the proposal as a `tool_call` turn (`{op, ...}`), **one per message**: the last `tool_call` runs, every earlier one is refused with its own `rejected` ack (`reason_code` `multiple_calls`) and an audit line, never dropped ([#1591](https://github.com/mmeyerlein/meclaw/issues/1591)); the edge **MUST** promote the writer to `context.actor` and, for `subscribe`, the subscribing cell's address to `context.subscriber`; the round the call is made in rides as `hop.audience_set` (or an edge-pinned `context.audience_set`) and lands in `proposals.origin_round` ([#822](https://github.com/mmeyerlein/meclaw/issues/822)) |
| `out_ack` | `./gate` -> the proposer | `hop.route == 'ack'`, `accepted` or `rejected` plus a `reason_code` |
| `out_push` | `./brief` -> each subscribed `llm` cell | `hop.route == 'answer' && hop.subscriber == '<cell path>'`: the `system.*` slots the subscription asked for and **no** turn beside them, so the update costs a write and not an inference (GH #263; the `llm` cell returns without calling when a body carries no `messages[]`). Since #877 it also carries `hop.pack_sub` (the subscriber row) and `hop.pack_hash` (the hash of what is sent); the delivering edge promotes both into context. The delivery is booked only when the receiving side answers `pack_ack` with both keys on an edge back into `in_pack_ack`, as the curator behind a generation's rims does; an `llm` cell answers none, so a pack pushed straight at one goes again on the retry schedule for as long as its row is active |
| `in_pack_ack` | in -> the **hive path** | the receipt of one pushed pack (GH #877), with `context.pack_sub` and `context.pack_hash` as the delivering edge promoted them. A clean one books the delivery (`pack_hash`, `sent_at`) onto that row while it is active; one with `hop.error_code` set books no delivery and parks that hash in `subscribers.retry`, so the pack goes again only once it changes; one without `pack_sub` is dropped with a line on stderr |
| `out_error` | `./gate`, `./brief`, `./push` -> a drain | `hop.route == 'error'` -- the parent MUST wire it |
| `in_export` | in -> the **hive path** | a demand that this hive hand out everything it holds. No keys travel with it: an export is about the whole hive, never about a round (§ Taking the record out) |
| `in_import` | in -> the **hive path** | ONE part of such a document, for a hive that is already running. Applying the same part twice leaves the same state |
| `out_export_done` | `./porter` -> a drain | `hop.route == 'export_done'`: this hive's store wrote its whole seed set itself and says where -- `hop.seed_dir` relative to `params.transfer.base_path`, `hop.export_hive`, `hop.export_of`, `hop.rows_written` (#555) |
| `out_dump` | `./porter` -> a drain | `hop.route == 'dump'`: the receipt of one applied import part (`hop.rows_written`, `hop.export_final == "1"` on the last). Since #555 that is all it carries. The edge that satisfies the gate must be **plain** -- see below |
| `out_reject` | `./porter` -> a drain | `hop.route == 'reject'`: a transfer this hive would not carry out, with `hop.reject_reason` naming the case. `reject` is new in `affinity@3.2.0`; before it the hive spoke only `answer`, `ack` and `error` |

All five in-lanes are asserted at the hive path and not at a cell behind it: `params.ports`
is empty, so a wiring that names `./brief` or `./gate` is refused with
`hive_port_boundary`. Which cell serves a lane is the template's business, which is what
makes it replaceable.

`out_push` leaves `./brief` and not `./push` on purpose: `push` decides **whether** a
subscriber hears anything, `brief` decides **what** it hears. One renderer means the
audience filter can only be wrong in one place. Both lanes leave on `answer`, so
`hop.subscriber` is what tells them apart -- an `out_brief` edge written without that
condition also collects every push, and the asking cell then gets slot writes meant for
somebody else.

### The slots a request may ask for

`slots` in the request body names what the pack carries. Four of them are **person** slots
-- projections of somebody's curated record, rendered here and read by a model -- and the
fifth is the agent's own durable state:

| slot | reads | lands in the recipient as |
|---|---|---|
| `identity` | the subject's names (released `name` entries), its kind and, for an agent, its valid `core` entries | `system.identity`, one rendered leaf |
| `identity_short` | names and kind out of the `identity` the same request would render, never more, cut at a word boundary after `identity_short_max` characters (default 400; asked for explicitly, never by default) | `system.identity_short`, one rendered leaf |
| `peer` | the subject's names, where to reach it (`mx.peer`), and how far this record trusts it (`trust_level` and its `trust_rank`, § The write ops) -- in an answered brief only: a refusal carries neither, and a missing rank means no | `system.peer`, one rendered leaf |
| `relationship` | the relation walk from the asker to the subject | `system.relationship`, one rendered leaf |
| `channel` | the channel persona for `channel` | `system.channel`, one rendered leaf |
| `brain` | the reserved `mx.brain` subtree of the subject's own record ([#488](https://github.com/mmeyerlein/meclaw/issues/488)) | one `system.<family>` per family, one leaf per raw text below it -- see § The agent's own identity lives here |
| `hints` | how the subject meant earlier requests ([#1279](https://github.com/mmeyerlein/meclaw/issues/1279)): since 4.0.0 the valid `clarification` entries of the subject (the curator still proposes `mx.hints.clarify`; the gate turns it into such an entry on arrival), newest first, at most `hint_rows`, each only when the round asking is a subset of the entry's `audience_set` (R-AF-3) | `system.hints`, one rendered leaf `{subject, hints}` (only when there is one), and on the tool lane the body list `hints: [{question, answer, class}]` -- an empty list too. Asked alone, the brief reads no document and no disclosure; asked beside other slots, it rides on the served brief only |

**The `peer` slot also carries an address, and only when a row released it.** An entity's own
`mx.peer` holds two strings -- `name`, what a colony calls itself at its boundary, and `url`,
the mount a reverse proxy publishes for it -- and they come out under `address` when a
`disclosure` row names the field path `mx.peer` for the asking audience. Nothing else of
`mx.peer` travels, and without the row the slot carries what it always did. So one brief
answers all three questions a colony has about a counterpart before it speaks to it: may we,
how, and where.

**A request with no `slots` field gets the four person slots and never `brain`.** That is a
decision and not an omission: `brain` is asked for by a self-subscription and by nothing
else, and a caller that wanted a briefing on a person must not be handed that person's
agent's charter because it left a field empty.

**`identity` and `brain` cannot travel in one request.** Both land on the same top-level
key -- the rendered person slot is exactly one leaf, an `mx.brain` `identity` family is one
leaf per path below it -- so delivered together the rendered one swallows every path under
it, silently, and the damage shows up two turns later as an agent that has stopped knowing
its own soul. The request is refused whole with `slots_conflict` and an `audit` row rather
than served half; subscribe the two separately.

### Wiring `out_push` for a subscribing brain

A subscription has two halves and the `subscribe` op is only one of them. The op says
**what** -- which subject, which channel, which slots -- and the edge that carried it says
**who** (`context.subscriber`, see § Identity comes from the edge). The **graph** says where
the answer runs, and the parent draws it at instantiation. Two edges, no new construct:

```json
{"from": "<affinity>", "to": "<the subscribing cell>",
 "condition": "has(hop.route) && hop.route == 'answer' && hop.subscriber == '<the subscribing cell>'"},
{"from": "<affinity>", "to": "<the asking cell>",
 "condition": "has(hop.route) && hop.route == 'answer' && hop.subscriber == ''"}
```

**One edge per subscribing cell.** `hop.subscriber` carries the address `./push` read out
of its own subscription row, so the condition compares it against the very path the edge
ends at. Two subscribers are two edges. There is no fan-out form and there is nothing to
add inside the hive -- the subscriber list lives in the store, the delivery list lives in
the graph, and the push only travels where both agree. That edge delivers and confirms
nothing: a delivery is booked only when the subscriber answers `pack_ack` on an edge back into
`in_pack_ack` with `pack_sub`/`pack_hash` in context (GH #877), which a bare `llm` cell never
does -- so a brain is subscribed through the curator in front of it, as below.

**When the subscriber is a COMPOSITION and not a cell** (GH #561). A generation is one
agent with two brains behind two sealed rims, and since the `assistant` level stopped
carrying the pack the push ends at those rims instead of at the generation's own path.
That is a **v-lane** -- a deep edge that names its lane -- and it costs one edge per rim,
plus one back for each receipt:

```json
{"from": "<affinity>", "to": "<generation>/talky", "lane": "in_pack",
 "condition": "has(hop.route) && hop.route == 'answer' && hop.subscriber == '<generation>'",
 "modifier": {"set_hop": {"route": "'in_pack'"},
              "set_context": {"pack_sub": "hop.pack_sub", "pack_hash": "hop.pack_hash"}}},
{"from": "<generation>/talky", "to": "<the container>", "lane": "pack_ack",
 "condition": "has(hop.route) && hop.route == 'pack_ack'"}
```

The row is still ONE row and it still names the GENERATION: a subscription is a statement
about an agent, and the fan-out is the edges. The `lane` field is what makes the edge legal
-- the level it skips declares the three rims as connect points (`"at": ["./talky",
"./talky-chat", "./cogny"]`), and an edge that ended anywhere else is refused `v_lane_no_connect_point`
(GH #559). The rule of the paragraph above is unchanged and only reads one level deeper:
the guard names what the row names, and every rim that is to receive the pack is an edge.

**The second edge is not optional.** An edge conditioned on `hop.route == 'answer'` alone
matches *every* answer this hive speaks, so a brief edge written without
`hop.subscriber == ''` also collects every push: the asking cell gets slot writes meant for
somebody else, under no call id it ever opened, and the subscriber's own lane is missing
nothing it can notice. That comparison is safe because `./brief` sets `subscriber` on
**every** emission of the answer route -- the tool lane sets it to the empty string rather
than leaving the key off, so the emptiness is a value and not an absence. Both facts are
asserted together in `the_two_answer_lanes_are_told_apart_by_the_subscriber_key`
(`crates/meclaw-cells/tests/misc_1/affinity_template.rs`), which provokes both lanes in one colony
and drains each sink until it falls quiet to prove neither saw the other's message.

**A `subscribe` cannot draw its own edge.** Writing an edge is a mutation, and mutation
authority belongs to the colony alone -- a cell has none, a hive has none, and a `subscribe`
op that could wire its own delivery would be a cell granting itself a route. So the
composite wires the lane at instantiation, before anybody subscribes, and the op that
arrives later only fills a row the graph already has an address for. A subscription with no
edge behind it is accepted, written and silently undeliverable; that is the parent's bug to
avoid and not something the hive can refuse for it
([#289](https://github.com/mmeyerlein/meclaw/issues/289)).

### Subscribing is one act with two halves

A subscription becomes live through **one act with two halves**, and
[#458](https://github.com/mmeyerlein/meclaw/issues/458) fixes their order:

**The edge is drawn first, the row is stamped second.** A mutation adds the push edge --
from `<member>/affinity` to the subscriber's own hive path (or, for a generation, one
v-lane to each of its brain rims -- see above), guarded on `hop.subscriber` naming what the
row will name and re-stamped onto the subscriber's `in_pack` lane -- and only then does a
`subscribe` op reach `./gate`, which writes the row `active`.

**Why that order and not the other.** An edge with no active row behind it carries
**nothing**: `push` selects on `status = 'active'`, never sees the subscriber, and emits no
pack, so the intermediate state is inert and invisible. A row with no edge behind it is the
opposite -- accepted, written and **silently undeliverable**, which is exactly the failure
[#289](https://github.com/mmeyerlein/meclaw/issues/289) named and could not refuse. The
order is chosen so that the half-finished state is the harmless one. Since 3.6.2
([#877](https://github.com/mmeyerlein/meclaw/issues/877)) the wrong order no longer loses the pack
either: a row counts as served only when a clean receipt comes back. Until then the pack goes
again after five minutes and after that on a wait that doubles each time, capped at six hours
(`subscribers.retry`); a receipt that refuses the pack parks it until it changes.

**Nobody mints the token.** `hop.subscriber` carries the row's own `cell_path`, so the
subscriber's **address is** the token -- both halves can name it before either has run, and
there is no third value to agree on.

**And the same mutation draws the lane the `subscribe` itself travels.** `./gate` takes the
subscriber from `context.subscriber` on the edge and refuses a body that asserts one
(`subscriber_not_on_edge`, `identity_from_body`), so the propose edge with its
`set_context` is part of the same act -- not a prerequisite somebody wires later.

### The persona is a projection, not a copy

The seed under `seed/entities.jsonl` is the **birth state** and nothing more. After birth
the agent's own record lives in this hive as one entity with its entries, and `out_push` delivers it
into the subscribing brain's `system.identity` slot whenever it changes. Changing the
person is one write here; every brain that subscribed hears it in the same flow, and no
file anywhere is edited. The brain holds a projection of a record, not a copy of a text.

The counter-example is the persona **cell**: a `code` cell that carries the persona in its
`script_inline` as a literal and re-injects `system.identity.soul.text` on **every turn**,
so the sentence exists once per cell that needs it and changing it means editing each of
them -- the N-transcriptions shape. That is the right call for a two-cell demo with no hive
behind it, and the wrong one the moment two brains have to agree about the same person.
The shipped library no longer carries an example of it: the demo bots that did have given
way to the seed route (`templates/talky/brain/seed/system.jsonl`), which writes the
identity once at birth instead of once per turn.

**Who owns the subscription: the `member`.** That was the open half of
[#302](https://github.com/mmeyerlein/meclaw/issues/302) and it is decided
([#453](https://github.com/mmeyerlein/meclaw/issues/453)). The record lives at the member
level because two assistants of one person read one record; a subscription is a **row in
that record**, so it belongs to the level that holds it and not to the generation that
reads it. An assistant is replaced per generation -- a subscription owned there would have
to be re-written on every swap, and the brain that comes up after the swap would be silent
until somebody remembered to.

**The seeded subscription ships INACTIVE.** `seed/subscribers.jsonl` ships exactly one row --
the seeded agent's own record, addressed at the seeded agent's own brain, on every
channel (§ The seed) -- and it ships it with `status: "inactive"`
([#458](https://github.com/mmeyerlein/meclaw/issues/458)). A row is only half a
subscription: the other half is an edge, and writing an edge is a mutation, so mutation
authority being the colony's is exactly why the shipped half cannot be the whole. A row
that called itself `active` at birth therefore claimed a delivery the tree cannot make --
its `cell_path` names a brain no shipped graph draws an edge to, and until #458 no shipped
brain even had a lane that accepts an identity. The row is an **example of the shape**, not
a live subscription.

The `cell_path` in it is a **birth-state token**, exactly as `entity:alex` is: the mutation
that instantiates the member either draws the push edge conditioned on that token, or
rewrites the row through `./gate` with a `subscribe` naming the real address. Either way
the two edges above are drawn by that mutation, one per subscribing cell -- and `./gate`
mints the live row under the id it derives (`sub:<subscriber>|<subject>`). The seeded row
carries that same id since [#877](https://github.com/mmeyerlein/meclaw/issues/877) (F19), so a
`subscribe` for the seeded address supersedes the example by status, exactly as a second
`subscribe` supersedes the first: one active row per id, the old one kept inactive beside it,
nothing deleted.

**What the silence means is written on the row.** An untouched hive says nothing
because **nothing has subscribed**, not because nothing changed -- and the two are told
apart by reading `status`, a fact anybody may select. `docs/development-rules.md` § 2c (an
empty result and a forgotten call must never look alike) is satisfied by the column rather
than by a fiction: `./push` selects `where status = 'active'` and finds no subscriber at
all, which is a different, readable state from finding one whose hash did not move.

### The agent's own identity lives here (`mx.brain`, #488)

A brain's `system.*` tree is a **delivered copy**. The durable home of what an agent is and
how it answers is a reserved subtree of its own entity record in this hive, `mx.brain` --
one object per `system.*` family, one raw text per leaf:

```json
"mx": {"brain": {"identity": {"soul": "You are Aiden ..."},
                 "instructions": {"reply": "Answer in the language ..."}}}
```

The dotted path of a leaf **is** the slot path the receiving brain ends up with
(`identity.soul`), and the text is wrapped as `{"text": ...}` on the way -- which is exactly
the value shape an `llm` cell writes into its own `system` table, so a slot that made the
round trip is byte-identical to the one it was read from. These leaves therefore do **not**
go through the renderer every person slot goes through: that renderer puts a `text` at the
top of a slot, which is what makes a person slot one leaf, and doing it here would collapse
the whole family to one leaf and lose every path below it.

**Why it lives here and not in the brain.** Until #488 those slots existed only in a brain's
own `cell.db`: nothing exported them, no template seeded them, and a colony rebuilt from its
own export brought a brain up with an empty charter that answered as the vendor's default
assistant. `entities.mx` is a `json` column of a table this hive already exports (§ Taking
the record out), so putting them there gives the identity the transfer lane it was missing
without a fifth holder, a new document format or a change to `./porter`.

**The way back out is an ordinary self-subscription.** The agent subscribes to its own
subject with `slots: ["brain"]`, `./push` notices a changed hash, `./brief` reads the
subtree and emits it on `out_push` as `system.*` and no turn beside it, and the receiving
composite's `in_pack` lane upserts it into the brain -- the same two halves as any other
subscription (§ Subscribing is one act with two halves), and the same closed list of
families the pack lane accepts (`identity`, `persona`, `handover`, `instructions`; see
`templates/collector/README.md` § "The door in the wall"). One consequence worth knowing on
a rebuild: `subscribers.pack_hash`, `sent_at` and `retry` are cleared by `./porter` on import,
which is why the first identity pack after a rebuild fires at all instead of being read as
already delivered or parked.

**And the disclosure filter applies unchanged.** `mx.brain` is a field path like any other:
without a `disclosure` row naming it for the asking audience the renderer delivers nothing
at all, fail-closed, and the only thing that leaves is an audit line. The seed ships that
row for the placeholder agent (`disc:aiden-self-brain`, § The seed) so the path is a worked
example and not a description.

### Identity comes from the edge, never from the body

`brief` takes its audience from `context.asker` and its round from
`context.audience_set`, `gate` takes its actor from `context.actor` -- and `gate`'s
`subscribe` takes the subscriber's **address** from `context.subscriber` and the
disclosure **audience** from `context.actor`, keeping only the subject from the body
([#288](https://github.com/mmeyerlein/meclaw/issues/288)). A standing disclosure whose
target the body chose would keep delivering to an address the topology may not even have
an edge to. None of them reads a
name out of the body. A cell knows no sender, and the only trustworthy origin in this
substrate is a `set_context` value on an **edge** -- edges are written by the colony, bodies
are written by whatever produced the message, up to and including a model. An audit row
whose actor came from the body would not be worth the write.

The door edge (`. -> ./brief`) is where the read lane's two keys are promoted, and the
precedence is **edge-pinned first**:

```
asker:  context.asker        →  hop.audience      →  ''
round:  context.audience_set →  hop.audience_set  →  ''
```

A non-empty context value **wins**, and the hop only fills the gap. That order is the rule
of this section applied to itself: an edge is written by the colony, a hop key by whatever
cell the message passed through -- so a cell downstream of the pinning edge must not be able
to shrink its own room by stamping `hop.audience_set`.

The write door (`. -> ./gate`) promotes the round by the same precedence, and `gate` writes it
into `proposals.origin_round` of every `propose` row
([#822](https://github.com/mmeyerlein/meclaw/issues/822)): the round a proposal was made in is
edge truth like its actor. A body that names `origin_round` is ignored, never read -- a round a
model may choose is a room it may choose. No round is `''`, and a row with `''` belongs to no
round: whatever works per round (a counselor task that may only propose inside the round its
source spoke in) drops it, fail-closed.

A `decide_proposal` row writes `''`: a verdict has no round of its own. The value it judges was
spoken in the round of the proposal, and stamping the round of the verdict would move it --
proposed in front of `[alex, bo]`, judged in front of `[alex]`, and bo's word would count in a
room without bo. A round-bound reader follows `supersedes` to the row the verdict judged and
takes that row's `origin_round` (through a chain of verdicts, to the `propose` row at its
start); a verdict whose origin row it cannot find has no round, fail-closed.

`context.participants` was this hive's internal name for the round until
[#330](https://github.com/mmeyerlein/meclaw/issues/330); it is retired, not aliased -- a
request that declares its round only under the old name is refused `no_round`.

The `has(...)` guards are not decoration either: a `set_context` expression that cannot
resolve makes the modifier fail, and a failed modifier **skips the edge**, so a caller who
stamped nothing would have its message vanish instead of being told no.

The door also **resets** `aff_phase`, `aff_carry` and `aff_subscriber`. `context` travels
colony-wide -- every cell emission carries the context it was handed -- so without the reset
a fresh `in_brief` could arrive carrying a phase from an earlier lane and be read as a
mid-lane echo, with a stale carry, or leave on the push lane because an inherited
`aff_subscriber` still named somebody. The internal `./push -> ./brief` edge has always done
this; the door had not.

That internal edge promotes the same identity keys, and `push` declares the round explicitly
(`[audience]`) rather than leaving it to a default -- a push is not a conversation, so its
room is the one audience its subscription was written for.

### This hive is the SOLE source of truth for an identity reference

The round is a set of identity **references** (`member:alex`, `agent:aiden`), and the rule
above only says who may *stamp* one. This is the other half, and it is a contract rule of
the same standing (GH #330):

> **Affinity alone mints and maps identity references.** Internally they are backed by this
> hive's entity UUIDs, so renaming a person is one mapping edit and the history stays
> attached to the same entity. On the wire travels the affinity-minted vocabulary, and it
> travels **byte-identically**: every other cell -- `receptionist`, the memory hive, `talky`
> -- only transports the string it was handed. None of them resolves it, normalises it,
> re-spells it or looks it up.

Two things follow, and both are the point. A reference that no cell rewrites means the
`audience_set` a turn was stored under and the `audience_set` a later read declares are
comparable at all -- a subset test over two vocabularies is not a test, it is a coincidence.
And a resolution step anywhere else would be a second minting authority: two places deciding
what `member:alex` means is exactly the divergence #330 closed for the *key*, one level down
at the *value*.

The memory hive's writer states its half of this in its own scope note -- it *never looks up
an identity*, `context.speaker` arrives already in affinity vocabulary because translating a
connector's own user id is the talky edge's job (ADR-0002 E8) -- and that is asserted, not
merely written: `a_present_speaker_is_written_exactly_as_it_arrived`
(`crates/meclaw-cells/tests/misc_2/gh272_identity_travels_per_message.rs`) hands the writer a
reference and reads the stored column back unchanged.

### Who is speaking: one reference per participant (#848)

A model in a channel with several participants has to know, turn by turn, who a turn is
from -- by name AND by exact identity -- and memory has to know whom a statement came from.
Both read the same short **participant reference**, and this hive is where it comes from
([#848](https://github.com/mmeyerlein/meclaw/issues/848)).

**The identity.** A subject is an identity with the road it came by in front of it:
`peer:` for a counterpart colony (the member's entry edge composes
`context.counterpart = 'peer:' + ...`), `member:` and `agent:` for this colony's own people
and agents. The identity is the subject without that prefix, in the form
`<colony>/<org>/<member>/<agent>`, a missing part written `-`: `colA/org1/jonas/-`. Its first
segment is the colony the substrate verified at the mount (`hop.peer`); the rest is what that
colony says about its own members -- the same trust its `origin user` already gets. Who
composes the form is the edge or the application gate that stamps `context.counterpart`
(member README § *The two channel keys*). The identity is compared byte for byte and never
normalised: `colA/org1/jonas` and `colA/org1/jonas/-` are two identities with two references,
so whoever composes it writes all four segments, `-` for a missing one, every time.

**The reference is a function, not a record.** It is the first 8 hex characters of the
identity's sha256; if this hive's own store holds ANOTHER identity with the same 8, it is 12.
`./brief` runs exactly this, and it is published here so that anybody who needs the
reference before this hive has answered computes the same one:

```python
IDENTITY_PREFIXES = ("peer:", "member:", "agent:")


def identity_of(subject):
    """The identity a subject names: the subject without its road prefix."""
    s = str(subject or "")
    for prefix in IDENTITY_PREFIXES:
        if s.startswith(prefix):
            return s[len(prefix):]
    return s


def participant_ref(identity, stored=()):
    """The participant reference of `identity`: the first 8 hex characters of its
    sha256, or 12 when another identity in `stored` has the same 8."""
    digest = hashlib.sha256(identity.encode("utf-8")).hexdigest()
    for other in stored:
        if other != identity and \
                hashlib.sha256(other.encode("utf-8")).hexdigest()[:8] == digest[:8]:
            return digest[:12]
    return digest[:8]
```

Three things follow from computing it rather than storing it. Every affinity instance of an
organisation arrives at the same reference for the same identity without asking any other one,
so it is the same in every channel and in memory. A stranger this record never stored has it
already: an application gate that admits an unknown participant computes the **provisional
reference** itself, and it is the same string the record will use once it knows them -- there
is no hand-over from a provisional to a final value. And `./brief` stays a reader: nothing is
minted, `./gate` remains the only door that writes.

All of that holds while no store involved holds an 8-character twin of the identity -- another
identity whose sha256 starts with the same 8 hex characters, about n/2^32 for a store of n
identities. The 12-character form depends on the OWN store: an instance that holds a twin
answers 12 characters where another instance, or an application gate that has no store, computes
8, and a reference that was 8 characters long grows to 12 once a twin is stored, so what memory
recorded as the source before then no longer matches it. The rule is deterministic within one
store -- both twins see the collision the same way -- and it only ever grows: a reference once
12 characters long stays so (superseded rows count, and no row is ever deleted).

**The brief says who.** Every answer on the tool lane that names a subject carries a
top-level body slot beside `messages` and `system`:

```json
{"who": {"ref": "3a47fe3e", "name": "Jonas", "identity": "colA/org1/jonas/-", "known": true}}
```

`known` is whether an active entity of this record has the subject as its `entity_id` (or the
same identity under another prefix); `name` is the name THIS round was released -- the same
rule and the same cut view as the slot head (#939): the entity's `display_name` when every word
of it is a released name part, else the released parts, capped at 64 characters -- and the key
is **absent** when the disclosure releases no name part (a refusal before the disclosure is
read releases none). Never the full `display_name` past the disclosure rows, never the
edge-stamped `context.counterpart_name` in its place. `who` rides the served brief AND every refusal after the lane
read it -- `audience_not_subset`, `not_disclosed`, `unknown_subject` -- whose subject is **in the
round**: the declared set plus the asker, compared identity to identity. The identity of
somebody in the room is what the channel already shows, so naming it discloses nothing, and a
refusal still carries no slot content at all. A subject outside the round is a different
question -- the tool lane lets a model ask about anybody it can spell -- and its refusal carries
no `who`, whether the record knows the subject or not: the one sentence it was before 3.6.0, so
it says neither a `display_name` nor whether a record exists. The requests refused at the door
-- `no_subject`, `no_audience`, `no_round`, `slots_conflict` -- carry no `who`, and neither does
the push lane, whose body stays `system.*` and nothing else. The price is one read of three short
columns of `entities` per tool-lane brief, ordered by `entity_id` and bounded at 5 000 rows.
Beyond that bound the check sees the first rows only: a collision further on is missed (the
reference stays 8 characters), and a subject whose row lies further on reads as `known: false`
-- a less precise answer, never another participant's.

**What reads it.** The collector turns `who` into the session's legend and into the
`speaker_ref`/`speaker` of a peer turn, and the llm cell frames such a turn as
`[peer <ref> · <name>]`. Memory keeps the reference as the **source** of what that participant
said: a statement by one participant about another stays that participant's statement, next to
the other's own, never a self-statement of the one it is about.

## Entries and the judge

Since 4.0.0 ([#1552](https://github.com/mmeyerlein/meclaw/issues/1552)) the record holds no
document. What is known about somebody is one row per fact, and a fact enters the record only
through the judge.

### An entry

`entries` and `protected_entries` have the same columns; a class marked `protected` lives in the
second table. Both are append-only: a new state of a fact is a new row, and the old row keeps its
value and gains only a status and a successor.

| column | holds |
|---|---|
| `id` | `en-` plus 12 hex characters |
| `entity_ref` | the entity the fact is about (for a reported fact: the third party) |
| `class` | a name from `classes` |
| `value` | JSON: `text` plus the fields of the class (a `marker` carries `kind`, `count`, `observed_at`) |
| `origin` | `said`, `measured`, `interpreted`, `set` or `reported` -- required |
| `status` | `hypothesis`, `valid`, `confirmed`, `superseded`, `revoked`, `forgotten` or `expired` |
| `quote_ref` | `{turn_id, session_id, episode_id}` -- where the fact was said, never its text: a `turn_id` or an `episode_id` (the episode a memory hive keeps), at least one of them not empty, else `quote_ref_invalid`; an entry from before the episode carries none |
| `told_by` | the teller of a `reported` fact |
| `source_ref` | who proposed it (`counselor`, `speaker`, `seed`, ...) |
| `purpose` | a list, defaulting to the class's; a new purpose never applies backwards |
| `release` | `companion`, `matching` or `counterpart`; a protected class never goes past `companion` |
| `audience_set` | the round the fact surfaced in (R-AF-3) |
| `consent` | `{wording, at}` -- the question that was asked, not the answer -- or empty |
| `valid_from`, `valid_until`, `expires_at` | validity; only the judge sets `expires_at` |
| `supersedes`, `superseded_by` | the chain, both directions |
| `proposal_id`, `decided_by`, `recorded_at` | where the verdict came from |

### The classes

`classes` is a seed table (`name`, `protected`, `purpose_default`, `speaker_only`, `internal`,
`direct`). A new class is one seed row and nothing else; a class the table does not know is
refused (`unknown_class`).

| class | protected | immediate way only | internal | note |
|---|---|---|---|---|
| `allergy`, `medication`, `condition`, `limitation` | yes | yes | no | safety facts: only what the person said, confirmed out loud |
| `important_person` | no | yes | no | a safety fact without a health reference |
| `taboo`, `address_form`, `agreement` | no | no | no | a wish to be spared, a form of address, an agreement on form |
| `name`, `core` | no | no | no | the names of every entity; the core sentences of an agent (origin `set`) |
| `clarification` | no | no | no | how the person meant a name; `direct`: valid on arrival |
| `hint`, `biography` | no | no | no | a hint, a life story |
| `marker` | yes | no | yes | an observation about the bond, with a quote or a count; purpose `observation` |

`speaker_only` means a fact of the class enters only through `assert_entry`; a role that
proposes one is refused (`protected_only_by_the_person`). One door beside it: `set_entry` of origin
`set` by the operator or by the owner of the entity when the owner is a member (the record says
who, the actor comes from the edge) for a speaker-only class that is not `protected` -- the seed
names the people around a member through the member's door, today `important_person`. An agent
about itself and a role have no such door, not even for an entity they claimed and so own, a
protected class stays refused for everybody but the judge, and a proposal of either kind too. A protected
class needs the consent wording on `assert_entry` and on the new
entry of `supersede_entry` alike (`missing_consent`). `internal` means no view of
`brief` shows the class and no release `entry:<class>` is taken for it (`internal_class`);
only the judge reads it, through `entries_query`. `direct` means a proposal of origin
`said` is a valid entry the moment it arrives, with no verdict and no `entry_proposed`. Only
`clarification` carries it: the curator still proposes `mx.hints.clarify`, the gate turns it
into a `clarification` entry on arrival, and the `hints` view shows it in the next turn.

### The judge

The judge is the actor named in the gate's param `judge` (§ Settings). It is compared with the
actor the edge promoted (`context.actor`), never with anything in the body, and an empty param
means that nobody judges -- fail-closed, never everybody. A colony that runs a judge sets the
param through `override_params` (a set names the actor of its `character`); the param is
declared in `contract.settings`, which is what lets a set override it at all.

A proposal of an entry is `open` until the judge decides it, whoever proposed it -- there is
no `auto_accept` for entries. Every new proposal goes out once on `entry_proposed`
(`{proposal}`, in the round it was made in). That message only wakes the judge: what waits is
read with `open_proposals`, which also survives a rebirth and a lost message. It is sent only while
the gate's knob `proposals_out` is `"1"` (§ Settings): a colony that wires no judge sends nothing
and gets no dead letter, and whoever draws the edge to the judge sets the knob.

### The ops of entries

They arrive on `in_propose` like every write op, one `tool_call` per message.

| op | who | fields | refused with |
|---|---|---|---|
| `propose` | any role with an edge; origin `set` only who may set it (`set_entry`) | `entity_ref`, `class`, `value`, `origin`, `quote_ref`, `quote`, `told_by`, `purpose`, optional `id` -- the key of the proposal: sent again, it is answered with the proposal that holds it (`unchanged`); without effect for a `direct` class of origin `said`, which writes its entry at once and keeps no proposal | `proposal_id_invalid`, `proposal_id_taken` for an id another entity or class holds, `unknown_class`, `missing_quote_ref` (not for a `marker` of origin `measured`: a count has no turn; not for origin `set`), `quote_ref_invalid` for a reference naming neither a turn nor an episode, `protected_only_by_the_person`, `told_by_missing` for `reported`, `no_round`, `not_allowed` for origin `set` from anybody else |
| `decide_entry` | judge | `proposal_id`, `verdict` `accept` / `hypothesis` / `reject`, `reason`, `expires_at`, `run` | `not_judge`, `unknown_proposal`, `proposal_not_open` -- the verdict claims the proposal before it writes, so of two overlapping verdicts only the one that moved it writes an entry |
| `assert_entry` | judge | an entry, `status` `valid` / `confirmed`, `consent` | `not_judge`, `missing_consent` for a protected class |
| `set_entry` | judge; the owner of the entity, the operator (param `operator`) or an agent about itself only with origin `set` | an entry, `status` | `not_allowed` |
| `replace_entries` | as `set_entry`, origin `set` only; it replaces what was set -- the current rows of origin `set`, never a `confirmed` one and, beside the judge, none the judge wrote; the same values in the same rounds as those rows write nothing (`replaced: 0`, `unchanged: true`) | `entity_ref`, `class`, `entries` | `not_allowed`, also for a protected class beside the judge, `entries: []` included |
| `supersede_entry` | judge | `id`, a new entry or only a `status` (`superseded`, `expired`, `hypothesis`), `reason` | `not_judge`, `class_change` -- a supersede never changes the class |
| `revoke_entry` | judge | `id`, `reason` | `not_judge` |
| `forget_entry` | judge | `id`, `reason` -- the value and the consent wording are emptied, the row stays as a tombstone | `not_judge` |
| `entries_query` | any caller with a round, cut per entry by the round rule and the release of its class (`entry:<class>`, `share`); a hypothesis and an interpreted entry, and an internal class, for the judge alone; newest first, at most `entries_query_rows` per table, and a cut read says `truncated: true` | `entity_ref`, `status[]`, `class[]`, `since` | `no_round`, `not_judge` for an internal class |
| `open_proposals` | judge | `limit` -- the proposals without a verdict, with their quote, oldest first | `not_judge` |

`entries_query` and `open_proposals` answer on `entries_result`; every other op answers on
`ack`. Every op of this table but `propose` names who asks: without `context.actor` it is
refused `actor_missing` ([#1728](https://github.com/mmeyerlein/meclaw/issues/1728)), so an edge
that forgot to promote the asker is not read as an audience nobody holds and answered with
nothing. A quote travels with its proposal only until the verdict: after any verdict the quote on
the proposal row is empty. A `reported` fact keeps its teller and is never `confirmed`; a
protected class above `companion` is refused (`protected_beyond_companion`). Every op writes
one `audit` row, refusals included.

**A change is announced without its value.** When an entry of a class that is not internal
becomes `valid` or `confirmed`, or leaves that state, `entry_changed` (`{entity_ref, class}`)
goes out on the route of that name, in the round of the entry. It carries no value; whoever hears
it reads again with `entries_query`. An internal class announces nothing. Like `entry_proposed` it is
sent only while its knob is on, `changes_out` `"1"` (§ Settings); off (shipped) nothing leaves.

Several of these ops read before they write -- the class, the proposal a verdict names, the row a
supersede moves -- so `./gate` runs them in phases, the pattern of `./brief`: the phase and the
carry ride on the hop to the store and come back in `context.aff_phase` and
`context.aff_carry`. The carry is a header, which the substrate never moves out as a blob and no
mailbox cap counts, so it is capped ([#1728](https://github.com/mmeyerlein/meclaw/issues/1728)): an act
whose carry would be larger than `carry_max_bytes` (§ Settings) is refused `carry_too_large`, the
ack and the audit row name `bytes` and `limit`, and nothing of it is written. Every edge out of
`./gate` but the one to the store clears both keys, the one to `./clock` included: the push
debounce leaves in the run that answers the store, and without the clearing the lane state, the
person's words of a `propose` with it, rode to the timer cell.

**`accepted` means the writes landed** (GH #1728). `./gate` sends the writes of one act to the
store as one message (a bundle when there are several) and nothing else with them; the store's
answer brings the audit row, `entry_proposed` or `entry_changed`, the `accepted` and the push
debounce. A refused write answers `rejected` with `store_error`: the audit row names the store's
code (`detail.error_code`), nothing is announced, and the `error` route names the op. A bundle is
no transaction, so a write ahead of the refused one stays. That is why the writes of an act leave
in stages: the new rows first, and the updates that retire the rows they replace (`supersede_entry`,
`replace_entries`, the `name` entry and the record of `upsert_entity`, `decide_proposal`) only
once those landed. A refused new row leaves the old one current; a refused retirement leaves both
standing, and the audit row says `stage: retire`. A fact never loses its current row to a refused
write. The price is a short overlap: between the two stages the old and the new row are both current
for one store round trip, and a `brief`, an `entries_query` or the read of a `replace_entries` that
falls into it sees both. For `decide_proposal` the verdict row and its release are the new rows and
the proposal is retired after them: when that retirement is refused, an `accepted` verdict stands
beside the proposal it judged, still undecided, and a second verdict on it writes a second verdict row and
release. Nothing is lost, and it is visible (`rejected`, the audit row with `stage: retire`). A
subscription is the one exception: its new row keeps the id of the old one, so it is retired
first, in the same bundle. A verdict of the judge hands its
proposal back -- `open` again, with its words -- because the claim moved it before the entry was
written; the words go only once the entry landed. When the store refuses that last write, the
words stay on the decided proposal; that is said only on the `error` route, with no audit row of
its own.

### Releases of entries

A release names `mx.<path>` or `entry:<class>`; the old document root is refused
(`disclosure_field_unrooted`). Per entry two rules apply in this order: first the round rule on the
entry's own `audience_set`, then the release of its class -- the intersection, nothing else.
A protected class goes no further than the companion: its release is addressed to one agent and
usable in no round that names `*` or a directory (otherwise `protected_beyond_companion`), and
only a release of the class itself, addressed to the caller, opens it in `entries_query` --
never `*`.

### The entity row

`upsert_entity` takes `kind`, `display_name`, `mx`, `owner_member` and `status` (`active` /
`inactive`). A key outside that list -- a whole `aieos` document included -- is refused as
`unknown_field` rather than dropped, so a caller of the old form is never told `accepted` while
the facts it sent vanish. The owner carries over from the newest row of the entity, whatever its
status: only the judge and the operator name another one, and anybody else may name only the
owner on record or, for an entity nobody has heard of (never a row, no entry, no proposal),
itself -- any other `owner_member` is refused `identity_from_body`, because the owner may set
entries of origin `set` beside the judge. Retiring a record (`status: inactive`) is for its
owner, the judge and the operator; anybody else is refused `not_allowed`. A new entity, or a new
`display_name`, also writes a `name` entry: value `{part: "nickname", text: <display_name>}`,
origin `set`, status `valid`, release `companion`, in the round of the call, `source_ref` and
`decided_by` the actor of the edge. Only the owner of the entity (after this write), the
operator, the judge and an agent about its own entity (`agent:<id>` for `entity:<id>`, so an
enrolment can bring a changed name) write it. Anybody else may write a record without a name
entry, but a change of the `display_name` of an existing record is refused `not_allowed`. The
entry that carried a display name the record had before moves to `superseded` and names its
successor; a call without a round writes no entry, and the next call with a round writes the
missing one and supersedes the entry of the old name, the same name included; the same name again
over a current `name` entry and none of an old name writes nothing. Seeded name parts stay as
they are. A name entry that is due but refused (the class not seeded, or its rules refuse an entry
of origin `set`) leaves the record written and is named: the ack and the audit row carry
`name_entry` with the reason ([#1728](https://github.com/mmeyerlein/meclaw/issues/1728)). The 3.x
form with its document lives on, frozen, as `templates/affinity@3.13.0/`.

The store enforces **no** schema of any kind -- a column is `text`, `int` or `json` and
nothing more. So `gate` is not the first line of validation, it is the only one.

## Data sovereignty, honestly

The contract is one sentence:

> **Only `affinity/gate` writes the DOMAIN of `affinity/store`. Everything else proposes.**

The word *domain* is doing work there, and it was missing until now. `gate` is the only
cell that writes `entities`, `relations`, `subscribers`' membership and `proposals` --
the rows a reader takes as truth. Two bookkeeping writes stand beside it and are not
proposals:

- **`brief` inserts `audit`.** Every brief, granted or denied, files its own row (`actor`,
  `action: "brief"`, `subject`, `outcome`, `reason_code`). A disclosure ledger that only
  the writer may append to would record nothing about who read what.
- **`push` updates `subscribers` and inserts `audit`.** The clean receipt of a pack
  (`in_pack_ack`, GH #877) writes back `pack_hash` and `sent_at` on the row it names -- that hash **is** the
  push-on-change mechanism: without persisting it there is nothing to compare the next
  run against, and every run would resend. Each send notes its try in `retry`, and a
  refused receipt parks the hash there; that note is what bounds the resend of a pack
  nobody confirms. None of the three is domain content, and none is reachable from a
  proposal.
- **`porter` writes `port_scratch` and the two alias tables.** The notepad is the transfer
  lane's own state and no reader takes it as truth; `set_alias` and `reject_pair` re-derive
  an identity binding the source hive had already decided, from a table that travelled in the
  same document. Neither is a fresh judgement about a person, which is what `gate` owns.

So the sentence holds for what a reader believes and does not hold for the three ledgers the
lanes keep about themselves.

How far that is *enforced* rather than agreed:

| layer | mechanism | does it hold? |
|---|---|---|
| internal edges | only `gate`, `brief`, `push` and `porter` have an edge to `./store`. `brief` reads with `select`/`traverse` and appends its own `audit` row; `push` reads, appends `audit`, and updates `pack_hash`/`sent_at` on the subscriber row a clean receipt names; `porter` reads every domain table and writes only `port_scratch` plus the two tables the store keys itself. None of them touches domain content | template convention. The store does not check which op came from whom. |
| external access | a parent scope can no longer wire a deep endpoint into `affinity/store` **by mutation**: `params.ports` is empty, so every path inside the hive is rejected with `hive_port_boundary` (GH #133) and the two lanes are asserted at the hive path itself (`in_brief`, `in_propose`). A **bootstrap** `params.graph` of a parent still can — the birth topology is the colony author's sovereign design; the seal guards against runtime mutation. | **prevented for mutations, by design not for boot.** |
| writing | the store declares `write_surface: "internal"` (GH #132): a write op from a sender outside `/…/affinity` is refused with `write_denied` before it reaches the database, whatever the wiring path. Reads stay free from anywhere — which is what keeps a debug probe straight into `./store` a legitimate move. | **prevented.** |
| `capabilities` | a discovery hint | no. There is no permission layer: whoever can route, may. |
| hard boundary | a sub-colony (own process, own `.env`, own DBs, facade contract) | yes -- and expensive. Not what v1 buys. |

The `writing` row has **two** halves since GH #260, and they are two separate keys on
purpose. `params.write_surface` bounds the ops the store's own `handle()` runs; the
`transfer` body slot is answered by the **substrate**, before `handle()` is ever reached,
so without a second declaration an `import` would write rows straight past the one
sentence this hive is built on. `store/config.json` therefore also carries
`"write_surface": "internal"` in its **`contract`** block. Both halves compute the same
owning scope, so the store has exactly one boundary; an `export` is a read and neither
half bounds it. The transfer lane of `affinity@3.13.0` is not an exception to that and does
not need to be: `./porter` stands **inside** the hive scope and writes through the store's
own ops, so it is bounded by the same sentence as `./gate` is. `clock` carries the contract half as well: its `cell.db` is where the
schedules live, and a planted schedule fires into `./push` with an `emit_to` of the
writer's choosing. `brief`, `gate`, `push` and `porter` do not -- a `code` cell keeps this
lane's state on the wire (the store round trip *is* its memory), so their `cell.db` holds
nothing to protect and a boundary around it would be decoration. `porter` is the sharpest
case of that: the one thing it cannot keep on the wire -- one import part beside the probe
result -- it parks in the STORE, under `port_scratch`, and not in a `cell.db` of its own.

So v1 is **soft sovereignty**: one port, documented edges, an `audit` table and this README.
A bypass is possible and it is *visible afterwards* -- it is not prevented. The boundary
already stands in the right place (one port, one writing cell), so promoting this to a
sub-colony later is a facade swap and not a re-cut.

The same honesty applies to No-Delete: the substrate's `store` has a `delete` op and would
happily run it. That this hive never deletes is a promise of the **template** (no branch of
`gate` emits one), not a guarantee of the substrate. And the audience filter runs in
`brief`, **after** the read: whoever holds an edge to `./store` reads unfiltered, because
the substrate has no row-level visibility.

Three more limits worth stating plainly: `cell.db` is not encrypted at rest, so the person
data is exactly as safe as the filesystem; the system-write gate of an `llm` cell is
slot-based, not sender-based -- it can say *only `identity`, `peer`, `relationship`,
`channel` are writable*, it cannot say *`identity` only from the affinity*, so which writer
owns which slot stays topological; and a push is free for the subscriber only because the
lane carries no turn (GH #263) -- the slot write itself still costs whatever the
subscriber's next inference pays for a longer system prompt.

## The write ops

All of them arrive as one `tool_call` turn whose `text` is the JSON below.

| op | writes | refused when |
|---|---|---|
| `upsert_entity` | insert the new row, then supersede the active one (§ Entries and the judge, `accepted` means the writes landed); the owner carries over from the newest row unless the judge or the operator names one | `owner_member` names somebody else than the owner on record (for an entity with no row, entry or proposal: than the caller) and the caller is neither the judge nor the operator (`identity_from_body`), `status: inactive` from anybody but the owner, the judge or the operator (`not_allowed`), a key outside `kind`, `display_name`, `mx`, `owner_member`, `status` -- an `aieos` document included (`unknown_field`), a status other than active/inactive (`entity_status_unknown`), `kind` is not one of person/agent/org/group/pet, `display_name` is empty |
| `add_relation` | one `relations` row | an endpoint is empty, `kind` is not canonical `snake_case`, `weight` outside 0..100 |
| `retract_relation` | `status: retracted` plus `valid_until` | the id is empty |
| `set_trust` | one `trust` row (append-only, newest wins -- also inside one second, see below) | `entity_id` or `audience` is empty (`trust_target_empty`), or the level is not blocked/stranger/known/trusted/intimate (`trust_level_unknown`) |
| `set_disclosure` | one `disclosure` row (append-only, newest wins) with the `audience_set` it was released in -- default the addressee alone | `entity_id`, `audience` or `field_path` is empty (`disclosure_target_empty`), the mode is not share/summarize/redact (`disclosure_mode_unknown`), the set is empty (`audience_set_empty`), the path is neither `*`, `mx`, `mx.<path>` nor `entry:<class>` (`disclosure_field_unrooted`), the class is unknown (`unknown_class`) or internal (`internal_class`), a protected class released past the companion (`protected_beyond_companion`) |
| `subscribe` | deactivate the old row, insert the new one | in check order: `subject` is empty (`subscription_target_empty`), the body carries `cell_path` or `audience` at all (`identity_from_body`), the edge named no subscriber (`subscriber_not_on_edge`) or no actor (`actor_not_on_edge`) |
| `propose` (field form) | for operational data under `mx.<path>` only: one `proposals` row, **`status: accepted`** -- pass `auto_accept: false` for a row that waits, and an `audience` beginning with `directory:` always waits. A fact about a person is proposed as an entry (§ Entries and the judge) | source/entity/field reference incomplete (`proposal_incomplete`), a path outside `mx.` (`unknown_class`) |
| `decide_proposal` | marks the judged row `superseded` and **appends** the verdict with `supersedes`; an `accepted` verdict that names an `audience` also writes the `disclosure` row it decides, in the same pass (see below) | the id is empty (`proposal_id_empty`), the status is neither (`proposal_status_unknown`), or the new row would carry no content (`proposal_incomplete`), a path outside `mx.` (`use_decide_entry` -- an entry is decided with `decide_entry`); and, for an accepted verdict with an audience, the field path names no field below `mx.` (`disclosure_field_unrooted`), the mode is not share/summarize/redact (`disclosure_mode_unknown`) or the set is empty (`audience_set_empty`) -- a refusal writes neither the verdict nor the release |

**The field form of the proposal lane has no human gate** (R-AF-1). For operational data under
`mx.` the system may and shall extend the record on its own: nothing is ever deleted and every
addition is traceable. A caller working deliberately passes `auto_accept: false`; that is the
exception, not the default. Since 4.0.0 this holds for `mx.*` alone: a fact about a person is
an entry, and an entry is decided by the judge (§ Entries and the judge).

**One audience is the exception, and it is not the caller's to waive** ([#617](https://github.com/mmeyerlein/meclaw/issues/617)).
A proposal carries the audience it would be released to, and an audience beginning with
`directory:` stays `open` whatever `auto_accept` said. Extending the picture of a person is
what R-AF-1 licenses; publishing it into a directory somebody else keeps is a different act,
and the member makes it. The wish is overruled rather than refused, because a guard a body can
switch off is not a guard and a body is written by a model.

**An accepted verdict is the release** ([#831](https://github.com/mmeyerlein/meclaw/issues/831)).
The member makes the release by deciding, and `./gate` applies it in the same pass:
`decide_proposal` with `status: accepted` and an `audience` writes the `disclosure` row --
`entity_id` is the `entity_ref` the verdict carries, `field_path` and `audience` are the
verdict's too (the single pass never reads the proposal row, so a caller sends all three with
the verdict), `audience_set` defaults to the audience alone, `mode` comes from the verdict
(default `share`), and the row's `id` is `disc:` plus the hex of the verdict's own id, so every
release names the verdict that made it. The `ack` and the audit row's `detail` carry it as
`disclosure`. The verdict never applies the proposed `value`, and the value is written by
`upsert_entity`, by whoever applies it: `disclosure` has no value column, and changing the
entity row needs a read of the active row that this single-pass cell does not make. A
`rejected` verdict releases nothing, an accepted one that names no audience releases nothing,
and a proposal accepted as it arrives -- R-AF-1, `auto_accept` left on -- never releases, or
every memory-born guess would be a publication. Since 4.0.0 the old verdict judges the field form alone, so a
path outside `mx.` is refused as `use_decide_entry`. A verdict releases one path below the root,
so `mx.` with nothing below it is refused as `disclosure_field_unrooted`: `*` and a bare `mx`
would match the whole record or the whole root, and a release that wide is a `set_disclosure`.
An unknown mode is `disclosure_mode_unknown`. All three refusals write nothing at all, the
verdict included.

**A verdict appends** (R-AF-4). Deciding a proposal does not overwrite it: the judged row
is marked `superseded` and the decision arrives as a new row pointing back at it -- and the
release it makes, if it makes one, carries that new row's id. That is
what keeps the agent **answerable** when somebody asks why its picture of them changed --
the timeline is a read, not an archaeology problem. Conflicts between canon and episode are
resolved by time: the temporally latest assertion counts.

**Trust is an order, and one level says no on purpose** ([#832](https://github.com/mmeyerlein/meclaw/issues/832)).
A `trust` row names one of five levels, lowest first; the position is its rank:

| rank | level | means |
|---|---|---|
| 0 | `blocked` | says no on purpose -- a door that reads the rank refuses this counterpart from the next message on; distinct from `stranger`, which is the default of a pair nobody decided |
| 1 | `stranger` | nobody decided about this pair; also what `brief` reads when the pair has no row at all |
| 2 | `known` | the record knows this counterpart |
| 3 | `trusted` | the record trusts it |
| 4 | `intimate` | the closest circle |

`brief` reports both in the `peer` slot, `trust_level` and `trust_rank`, and the receipt line
reads `trust <level> (<rank>)`, so a caller compares a number and not a word. Both ride in an
answered brief only. `brief` answers once at least one field of the subject is released to the
round; with nothing released it refuses before it reads the subject's record
(`not_disclosed`, or `audience_not_subset` when the release went to a smaller round), and that
refusal carries neither `trust_level` nor `trust_rank` -- a `blocked` pair with nothing
released reads exactly like a `known` one. A caller that derives a permission from the rank
therefore reads a missing rank as no. `brief` itself compares nothing: what rank is enough to
talk is the caller's rule. A stored word outside the
five -- a row that came in from elsewhere -- is passed through as `trust_level` and ranked as
`stranger`. **The newest row of a pair wins, inside one second too.** `set_trust` stamps
`decided_at` to the microsecond, and only there: at second precision two verdicts of one
second tied, and the store served the one it scanned first -- the earlier. The tie cannot be
broken on insertion order instead, because the store resolves an `order_by` column through
its catalog, which does not list `rowid`. One mix still sorts the wrong way: a row stamped
before 3.5.0 carries no fraction (`…:24Z`), and against a 3.5.0 row of the very same second
(`…:24.000100Z`) it reads as the newer, because `Z` sorts after `.` -- only an upgrade or an
import landing inside that one second can produce such a pair.

Every one of them writes an `audit` row, refusals included -- a refusal is the more
interesting half of the log.

Relation kinds are **canonical English keys** in `snake_case` (`parent_of`, `child_of`,
`works_with`), the same discipline the memory hive holds for predicates and for the same
reason: a relation is a key, not prose, whatever language the turn was in.

## The seed

`store/seed/*.jsonl` ships four **generic placeholder** entities -- three persons (`Alex
Kern`, `Robin Kern`, `Sam Kern`) and one agent (`Aiden`) -- plus their relations, trust and
disclosure rows. No real person appears anywhere in this template. Since 4.0.0 the seed also
ships `classes.jsonl` (the classes of § Entries and the judge) and `entries.jsonl`: the name
parts of all four entities and two `core` sentences of `entity:aiden`, each of origin `set`,
status `valid`, release `companion`. No seeded entity row carries a document.

The seed is also the shape a caller can copy: `entity:alex` is a filled-in person, and
`entity:aiden` is a filled-in agent, and they are the same row type. The relation
chain `alex -parent_of-> robin -parent_of-> sam` is there so the two-hop question has an
answer on the first boot, and the disclosure rows are deliberately **narrow**: `agent:aiden`
sees the names of Alex and Robin (`entry:name`), Alex's `mx.relations`, and its own names, core
and `mx.brain`, and nothing else. An
audience that is not in that file is told nothing about anybody, which is the whole point.

`entity:aiden` also carries the reserved `mx.brain` subtree as a worked example -- an
`identity.soul` and an `instructions.reply`, the two slots that decide who a brain is and
how it answers (§ The agent's own identity lives here) -- released to the agent itself by
`disc:aiden-self-brain` on the field path `mx.brain`. Without that release the subtree is
read by nobody, the same as every other field in here.

`seed/subscribers.jsonl` is the one table that is a **wiring** birth
state rather than a data one: one **inactive** row, `entity:aiden` addressed at
`./assistants/aiden/brain` on channel `*` in the `identity` slot, cut by the
`disc:aiden-self-*` releases that name `entry:name`, `entry:core` and `mx.brain`. It ships inactive
([#458](https://github.com/mmeyerlein/meclaw/issues/458)) because a row alone is half a
subscription and the edge behind it can only be drawn by a mutation: it is the **shape** a
`subscribe` writes, not a delivery the template can keep. A fresh hive therefore stays
silent, and `status` is where a reader finds out why -- see § *Wiring `out_push` for a
subscribing brain* and § *Subscribing is one act with two halves* for what the `cell_path`
token is and who turns it into a subscription.

Seed applies only on `OpenStatus::Created`; a re-open never overwrites it. That is also the
reason the transfer lane exists at all: everything the record decided AFTER a seed was written
has no way into a running hive except a message (§ Taking the record out).

**One table in the store is seeded by nobody and is not domain.** `port_scratch`
(`key`, `kind`, `payload`, `created_at`) is the transfer lane's notepad -- the place one import
part and the answer to the probe about what this store already holds meet under a single key,
because a `code` cell holds no state between hops and a store cannot return two result sets at
once. It ships no seed file, `./porter` is the only cell that reads or writes it, and it never
travels in an export: carrying it would restart another hive's half-finished import in a colony
that never had one. Counting it, the store declares eleven tables and creates two more of its own
(`entity_aliases`, `entity_rejected_pairs`) out of `params.canonical`.

## Taking the record out, putting it into another hive (#471)

`memory` produces and `affinity` decides. Until `affinity@3.2.0` a member's export carried the
memory hive and nothing else, so a member reborn from it remembered everything it had been told
and knew nothing about who may be told what -- the curated record IS the disclosure machinery,
and an export carrying one and not the other is not a smaller backup, it is a different posture
wearing the same name. Two lanes close it, both served by `./porter`: `in_export` walks the
record out as a versioned document, `in_import` takes one part of one back into a hive that is
already **running**. The porter transfers without deciding -- no filter, no audience test, no
second opinion about an identity. What leaves is what `./gate` had already decided.

### Four edges, and both drains in the same mutation

```json
{"from": ".", "to": "./porter", "condition": "has(hop.route) && hop.route == 'in_export'",
 "modifier": {"set_context": {"port_phase": "'export'"}}},
{"from": ".", "to": "./porter", "condition": "has(hop.route) && hop.route == 'in_import'",
 "modifier": {"set_context": {"port_phase": "'import'"}}},
{"from": "./porter", "to": ".", "condition": "has(hop.route) && hop.route == 'dump'"},
{"from": "./porter", "to": ".", "condition": "has(hop.route) && hop.route == 'reject'"}
```

Inside, `./porter -> ./store` on `hop.route == 'astore'` promotes `affinity_origin`,
`port_phase`, `port_run` and `port_table`; `./store -> ./porter` brings them back on
`context.affinity_origin == 'aporter'`. Both ingress edges land on the same cell and differ only
in the phase they pin, because a `code` cell has no `cell.db` to tell a walk out from a walk in
with -- and `port_phase` is the porter's own key, so the lanes that were here first cannot
collide with it.

**`params.required_drains` names four pairs** (`in_export`->`export_done`, `in_export`->`reject`,
`in_import`->`dump`, `in_import`->`reject`): whoever draws an ingress edge draws both drains in
the SAME mutation, or the mutation is refused. Each pair prevents a state nothing else notices.
An export nobody drains writes the whole seed set and nobody is ever told where. An export that
could not write says so on `reject`, and an undrained one leaves a directory that looks like a
document. An undrained receipt means nobody learns whether an import landed, and an undrained
refusal makes a transfer this hive would not carry out look exactly like one it did. **The drains
have to be PLAIN `hop.route` edges**: one that also tests a second hop key reads to the
required-drains probe as no drain at all, and the mutation is refused although the wiring looks
finished.

### The document


**Since 0.30.0 the EXPORT half of this does not travel as messages at all**
([#555](https://github.com/mmeyerlein/meclaw/issues/555)). This hive's own store writes the
seed set itself, through the substrate's `transfer` slot, inside the fence it declares in
`params.transfer.base_path`: one `<dir>/seed/<table>.jsonl` per table of the walk, the schema
declaration on line 1 and one row per line after it, and `seed/export_final.json` last. The
porter names the directory and raises `export_done` off the slot's own receipt
(`hop.export_hive`, `hop.seed_dir`, `hop.export_of`, `hop.rows_written`). The document shape
below is therefore what an IMPORT part looks like — and what one of those files, read back the
other way round, becomes.

**Where the export lands.** The shipped fence is the relative `export`, a directory of this
hive (GH #1234): what lands under it is this hive's CURATED RECORD — the identities, the
statements and the disclosure rules that decide who may be told what — and it stays inside the
hive that holds it, never in a directory the machine shares. An absolute path via
`override_params` on `"affinity/store"` still works; collect the holders' directories into one
place before `build_import.py`.

Twelve parts, one per table, each a whole JSON object. There is no monolithic file: the store
cannot return two result sets at once, so a part *is* one table.

```json
{"format": "meclaw-affinity-export/1", "hive_template": "affinity",
 "export_id": "…", "exported_at": "…",
 "table": "disclosure", "part": 9, "of": 12, "final": false, "absent": false,
 "key": ["id"], "schema": {"id": "text", "…": "…", "audience_set": "json"},
 "rows": [ {"…": "…"} ]}
```

The header travels beside a receipt, so a drain can read it without parsing the body:
`hop.route == 'dump'`, `hop.port_hive == 'affinity'`, `hop.port_table`, `hop.export_part` of
`hop.export_of`, `hop.export_final` (`"1"` on the last part) and `hop.rows_written`.

The walk order is fixed -- `entity_aliases`, `entity_rejected_pairs`, `entities`, `classes`,
`entries`, `protected_entries`, `relations`, `trust`, `disclosure`, `subscribers`, `proposals`,
`audit` -- and load-bearing on the way **in**:
the two alias families come first because `entities.canonical_name` is derived from them, so a
document in this order needs no repair. Out of order it still lands right, but only because the
final part triggers a `canonicalize` over `entities.display_name`. `format` is a version because
a document outlives the code that wrote it: a reader meeting an unknown one refuses instead of
guessing. `final` is the completeness marker -- a document missing the part that carries it is
incomplete, and nothing else in the pile says so. And `absent` is not `rows: []`: an empty table
says *this hive decided nothing here*, an absent one says *it never had the table*.

### What travels, and what deliberately does not

`port_scratch` never travels -- it is this lane's own notepad, and carrying it would restart
another hive's half-finished import in a colony that never had one. The FTS shadow tables stay
for a different reason: the store rebuilds them from `params.fts` when it wakes, so they are a
derived index rather than something the source decided.

`entity_aliases` and `entity_rejected_pairs` are store-owned (created out of `params.canonical`)
and travel as parts of their own, applied through `set_alias` and `reject_pair` -- the store's
own upserts on a real `PRIMARY KEY`, so applying such a part twice is arithmetic rather than a
second row. `entities.canonical_name` is **derived** and travels anyway, because a backup that
cannot be diffed against the store it came from is not a backup; it is stripped before the insert
and re-derived from the alias table that arrived in the same document -- a deterministic function
of transferred data, which is the line this lane runs on: *transfer what was decided, do not
decide it again.*

**`subscribers.pack_hash`, `sent_at` and `retry` are RESET to `""` on the way in**, the one place a
column is blanked rather than copied. They do not say what the source **decided**, they say what it had
already **delivered** or tried -- to a cell path in a colony that no longer exists. Carried over, the
receiving push lane compares a fresh pack against a hash it never sent, or finds it parked, and
stays silent for ever (`templates/affinity/push/config.json`), so a reborn member would never get its first identity
pack. The subscription *decision* travels untouched: who, which subject, which slots, which
channel, and `status`.

### Provenance is never reconstructed

A transfer is exactly where a row can lose what governs who may be told it, so the guard is
fail-closed and refuses whole parts rather than single rows. A part whose declared `schema` does
not carry those columns is rejected with `missing_audience` and nothing is written: `disclosure`
needs `audience` and `audience_set`, `trust` needs `audience`, `subscribers` needs `audience`,
`entries` and `protected_entries` need `audience_set` and `release`. A
row whose audience did not survive is a row that may be told to anyone, and an audience is not
something anybody can reconstruct afterwards. An audience present but **empty** is written as it
stands -- empty means invisible, the honest fate of such a row, and inventing one would *be* the
laundering. The other refusals: `export_write_failed` (the store would not write the seed set;
no marker was written, so the directory is not a document -- and a prefix looks complete to
whoever imports it), `import_format`,
`import_unknown_table`, `import_schema_drift` (the source declares a column this store lacks --
growing the schema is a template change, not something an import may do silently),
`import_probe_failed` and `import_write_failed`.

### An export of the old form is read, not refused (4.0.0)

A part written by `affinity` 3.x is read on the way in, so the data of a rebirth survives the
major ([#1552](https://github.com/mmeyerlein/meclaw/issues/1552)). An `entities` part whose
schema still declares `aieos` and `aieos_version` is accepted; each entity row is inserted
without its document, and the name parts of an active row become `name` entries (origin `set`,
release `companion`, the round `["*"]`, id derived from entity and part, so applying the part
twice leaves the same state). A `disclosure` row on `aieos.identity.names` becomes
`entry:name` under its own id. A release of one name part (`aieos.identity.names.first`, ...)
is not a release of the class and is dropped as `partial_name_release`
([#1728](https://github.com/mmeyerlein/meclaw/issues/1728)); every other release under the old
document root, and a whole
`proposals` part of the old form, is dropped. The receipt counts what was dropped
(`dropped`) and what was written as entries (`entries_written`). A live column of that name is
never read: the old form is a schema, not a value.

### Idempotency, and why it needs a probe

`params.schema` declares columns and types and no keys, so a repeated `insert` would duplicate a
row. The importer asks first: it parks the part and the key columns the target already holds
under one `port_scratch` key, reads both back in a single `select`, and inserts only what is not
there. The keys are `entity_id` for `entities`, `name` for `classes`, `id` for `entries`,
`protected_entries`, `relations`, `trust`, `disclosure`, `subscribers`, `proposals` and `audit`. **The same document
applied twice leaves the same state**
-- which makes the repair for any failure "send it again", with no compensating action to get
wrong, and a partial import a state rather than a failure.

**A key is decided over all its rows, never by the first one**
([#1720](https://github.com/mmeyerlein/meclaw/issues/1720)). `entities` and `subscribers` keep their
history under the key: a correction marks the active entity row `superseded` and appends the new
one, a new subscription marks the old row `inactive`. A key the target does not carry yet gets
all of its rows there, the current one and its history, nothing deleted; a second current row
under one key (a broken source) is counted as `duplicate_key` and its old-form names are not
entered twice. In every other keyed
table a key names one row: the current one (not `superseded`, not `inactive`) is written and
every other row is counted in `dropped`, with its reason in `dropped_reasons` --
`superseded_history` for a row the source had already replaced, `duplicate_key` for a second
current one, `old_form` for what the old form leaves behind, `partial_name_release` for an old
release of one name part.

### Birth is a different act and uses no lane at all

A seed is read **once**, when the `cell.db` is created, and is inert for ever after. For a birth,
write each part as `store/seed/<table>.jsonl` (line 1 `{"schema": …}`, then one line per row) and
instantiate; no message travels. [`examples/memory-import/build_import.py`](../../examples/memory-import/)
does that for a whole member, and it **deletes** the placeholder seeds this hive ships wherever
the export carries it -- a fictional `Alex Kern` beside an imported record would be a second
person nobody imported. `in_import` is the other half: the way into a hive that is already
running, which no seed can reach.

**An export older than this hive is resolved, not edited** ([#822](https://github.com/mmeyerlein/meclaw/issues/822)).
A column is declared either as its type (`"text"`) or as `{"type": "text", "default": ""}`, and
a seed part written before the column existed takes the declared default -- at birth and at
every later boot. `proposals` declares two: `audience` (a part from before 3.4.0 has none) and
`origin_round`, both `''`, both fail-closed -- an empty audience releases nothing to anybody, an
empty round is no round. `in_import` is stricter: both are provenance, and the substrate never
fills a provenance column from a default on import -- a part without `audience` or
`origin_round` is refused naming it (`import_schema_drift`). An export older than the column
enters as the seed of a new hive, where the template's default decides, never into a running one. Every other difference stays a refusal at birth
that names the column (`schema_mismatch`): a missing column without a default, a changed type, a
column this store does not declare, a header `version` newer than the table's.

`affinity` hangs directly under the member (`member/affinity`, a `ref` to `affinity@3.13.0`) and
its `in_export` is fanned by the member's own. The sink files the parts under
`<export_dir>/affinity/seed/`, and a directory per hive is a requirement rather than tidiness:
`memory-hive` and `affinity` both have a table called `entities`, and a flat sink would have
written one over the other.

## Settings

**Since 3.3.0 every knob of this hive is a param** ([#138](https://github.com/mmeyerlein/meclaw/issues/138),
following the `collector` migration pattern in [#136](https://github.com/mmeyerlein/meclaw/issues/136)).
There is no `${AFFINITY_*}` token left in the template and no `.env` line this hive reads —
it asks no provider anything, so it has no environment lane at all. Each cell declares its
knobs under `params`, declares them again in `contract.settings`, and reads them off the same
stdin document the request arrives on. The defaults did not move a byte.

**What that buys.** A knob that lived only as a `${VAR}` inside a script was colony-global by
construction, and `override_params` could not name it at all — the mutation door only accepts a
key the addressed cell actually carries under `params`
([#294](https://github.com/mmeyerlein/meclaw/issues/294)). Two members of one colony can now
keep their records at two cadences, and a mutation retunes one of them without touching the
other.

`./brief`:

| param | default | what it bounds |
|---|---|---|
| `disclosure_rows` | 200 | the visibility read for one subject and audience |
| `traverse_depth` | 2 | hops the relationship slot walks (store cap 5) |
| `traverse_nodes` | 200 | node bound of that walk (store cap 5000) |
| `name_cap` | 64 | characters of `who.name`; a longer name is cut with the mark `…` ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)) |
| `hint_rows` | 20 | `clarification` entries the `hints` slot carries, newest first, after R-AF-3 on their `audience_set` ([#1279](https://github.com/mmeyerlein/meclaw/issues/1279)) |

`./gate` (since 4.0.0, [#1552](https://github.com/mmeyerlein/meclaw/issues/1552)):

| param | default | what it names |
|---|---|---|
| `judge` | `""` | the actor whose verdicts and judge ops are carried out (§ Entries and the judge); empty means nobody judges |
| `operator` | `operator` | the actor that may write facts of origin `set` beside the judge, the owner of the entity and an agent about itself; empty means nobody |
| `proposals_out` | `"0"` | `"1"` (or JSON `true`, `"true"`, `"on"`) sends every new proposal of an entry on `entry_proposed`; off, nothing leaves on that lane. Set it where the edge to the judge is drawn |
| `changes_out` | `"0"` | `"1"` sends `entry_changed` for every change of a non-internal class; off, nothing leaves on that lane. Set it where the edge to a reader is drawn |
| `carry_max_bytes` | 1048576 | the bytes of lane state an act may carry on its hop to the store and back; over it the act is refused `carry_too_large` and writes nothing ([#1728](https://github.com/mmeyerlein/meclaw/issues/1728)). The cap catches the pathological act, not a grown record: a read keeps at most `entries_query_rows` (500) rows per table, about 0.7 KB each, and 1 MiB lets the reads of both tables through whole |
| `entries_rim` | `"0"` | `"1"` stamps `hop.entries_rim` "1" on `entry_proposed`, `entry_changed` and `entries_result`; the level holding this record (`member`) carries a stamped lane past its own rim, an unstamped one stays with its reader inside ([#1723](https://github.com/mmeyerlein/meclaw/issues/1723)). Set it where the judge or the reader sits outside that level |

`./push`:

| param | default | what it bounds |
|---|---|---|
| `subscriber_rows` | 200 | subscriptions and subjects read per push run |
| `retry_first_s` | 300 | seconds the first resend of an unconfirmed pack waits; each later wait doubles, capped at six hours |

`./clock` has no cadence to tune since 3.10.2 (R-AG-1, [#1096](https://github.com/mmeyerlein/meclaw/issues/1096)):
it ships no schedule. Every accepted write of `./gate` re-arms a retrigger watchdog on it
(`affinity-push-write`, a debounce with one second of quiet), so the writes of one turn reach a
subscriber as one pack a second after the last of them, and `./push` arms the clock's one watchdog (`affinity-push`, a
one-shot with `rearm`) only while a pack is unconfirmed, for the earliest resend. The pack hash
covers the newest trust verdict of the pair and the newest disclosure decision of the subject as
well as the entity row and, since 4.0.0, the entry rows of the subject in both entry tables
(id, status and stamp, newest first -- a revoke or a forget changes it too), because `./brief`
renders all of them: a `set_trust` or a new entry reaches the subscriber like an
`upsert_entity` does.

**A knob that is not configured, or is `null`, or is a blank string, is the shipped default** —
an operator who blanks a line in a config means the default, and there is no number in an empty
string. A number typed as a string is read as a number, because that is what a config line
somebody types looks like.

**A running instance keeps the bytes it was born from.** Instantiation copies the subtree, so
this bump reaches no colony that is already up; upgrading is instantiating the new version
beside the old one.

## What is deliberately not here

- **No curator.** A proposal is not *read* by a model in order to be judged: `gate` holds
  no model, and every judgement in it is a comparison. This is the one place where the
  north star *no question may be answered wrongly* and person data meet, and a model that
  decides on its own what is stored about a family member is not worth it. What is
  decided is deterministic and it is decided here: a proposal of the field form (`mx.*`) is
  accepted as it arrives (R-AF-1), `auto_accept: false` asks for a row that waits, and an
  audience beginning with `directory:` gets one whether it asked or not. A proposed fact about a
  person waits for the actor in `judge`, which may hold a model of its own outside this hive;
  this hive only carries out its verdicts.
- **No name resolution.** A `subject` is an entity_id. The store carries the canonical name
  binding (`display_name` -> `canonical_name`, normalising) and an FTS index over it, but
  nothing turns a free-text name into a subject. For a channel the brief answer IS the lookup
  since 3.6.0: it names the subject it was asked about -- reference, name, identity, whether
  the record knows it (§ Who is speaking) -- and it resolves nothing it was not handed.
- **Per turn only when asked, and never into `system.*`.** Until
  [#834](https://github.com/mmeyerlein/meclaw/issues/834) nothing in a turn asked this hive at
  all. Since `collector@4.3.0` a turn on a channel with many counterparts asks it ONCE, at the
  turn's opening: an ordinary `in_brief` about `context.counterpart`, raised as the collector's
  `brief` and stamped by the member (`asker = 'agent:' + context.assistant`, the turn's own
  round), and the answer -- or an error, as an empty leg -- reaches the brain as a synthetic
  `affinity_brief` tool result. Nothing of it is written into `system.*`, so the rule stands:
  affinity owns `identity`, `peer`, `relationship` and `channel` on the push lane, one writer
  per system path, and the brief writes none of them. The per-turn memory wire (collector ->
  memory, a `memory_recall` tool result since GH #278) is unchanged. The rows a turn's brief
  can use carry the round WITH the counterpart in it (R-AF-3: the asker always counts to the
  round, and the turn's round is the one asked in).
- **~~No export lane.~~ Retracted in `affinity@3.2.0`
  ([#471](https://github.com/mmeyerlein/meclaw/issues/471)).** This entry used to read: *"No
  export lane. The substrate does have a counterpart to the seed -- the `transfer` body slot,
  `export` and `import`, answered before `handle()` for every cell with a `cell.db`. This
  template declares no lane for it ... so a backup from outside is a read: an `export`, or a
  `select` plus a file."* The hive now declares `in_export` and `in_import` and serves both
  from `./porter` (§ Taking the record out). The retraction is written out rather than the
  paragraph quietly deleted, because a promise this README made is a promise somebody may have
  wired against, and `docs/development-rules.md` § 3 asks for the withdrawal in the text.

  What was true in it and stays true: the substrate's own `transfer` slot is still bounded to
  the hive scope by `contract.write_surface`, and this lane does not widen that -- `./porter`
  writes from **inside** the hive, through the store's own ops. What was wrong was the
  conclusion. A `select` plus a file is not a backup of this hive: it carries no schema header
  that says what the columns meant, no completeness marker, and no guard at all against a
  disclosure row arriving somewhere without the audience it was decided for.
