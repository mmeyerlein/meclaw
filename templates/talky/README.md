# `talky@9.0.3`

A whole conversational agent as one template. Four referenced units under one hive:
[`session-keeper`](../session-keeper/), [`collector`](../collector/),
[`curator`](../curator/) and [`dispatcher`](../dispatcher/) -- each carrying its template's own name -- plus an
`llm` brain, the sidecar splitter, the declaration of this agent's own sidecar sections
and one error collector. No new cell type, no Rust.

**The first production rollout wired this by hand.** Keeper in the ingress, collector at the seam,
dispatcher for the fan-out, the close batch out to the write port -- one hundred and eighty edges,
each of them a decision that had already been made in a README. That is the definition of a
composite: a recurring unit that should be instantiated, not re-derived. Here it is one
`add_nodes` plus the four port edges the parent has to draw anyway.

## What it delivers

- **One id per conversation, minted once.** The keeper stamps every inbound turn with
  the generation its channel is currently in; the internal edge promotes
  `hop.session_id` to context, and that promotion *is* the stamp. Everything downstream
  reads it and nobody else mints one.
- **The seam, already bounded.** Since `6.0.0` the curator hands the window to the brain
  over ONE edge (GH #889), and that edge carries the two things the loop needs: the iteration
  counter and `restore_ttl`. A tool round is a dozen routing hops; without the restoring
  edge the fifth round dies mid fan-in with nothing emitted towards the surface.
- **A tool round that only needs its tools.** `brain -> splitter -> dispatcher -> (your
  tools) -> collector -> curator -> brain` is pre-wired except for the one lane that is genuinely
  per-instance: which cell answers to `web_search`. Adding a tool is one edge pair, never
  a topology change.
- **A close that hands the day on, once.** When a generation ends, the curator's batch
  (the collector's until `6.0.0`, GH #889) leaves on the write port as it is: the parent decides where a day
  belongs, and the member above the talky turns the close batch into the memory hive's
  close pass (GH #447). Inside this hive a close costs one model call, and it is off the
  hot path: the curator condenses the closed session into a handover note through its own
  summarizer (GH #896), and the next generation reads it on its first call as the leaf
  `history.handover`. Whatever else it needs of the last one comes back with the recall
  bundle of a turn; no `system.handover` slot is written behind the composite's back.
- **One place errors leave from.** The brain's failed inference, its content filter and
  the session-keeper's store refusal -- three failure lanes from two cells -- fan into
  `./errors` and leave as one normalised report. A parent drains one edge, not three
  lanes.

## Cells

| path | type | from |
|---|---|---|
| `session-keeper/{stamp,close,sessions,night,porter}` | `code`, `code`, `store`, `timer`, `code` | `session-keeper` **(sealed)** |
| `collector/{assemble,window}` | `code`, `store` | `collector` **(sealed)** |
| `curator/{intake,policy,writer,ledger,summarizer,clock,schemas,history,push,handover}` | `code`, `code`, `code`, `store`, `llm`, `timer`, `code`, `code`, `code`, `code` | `curator` **(sealed)**, since `6.0.0`; `schemas`, `history`, `push` and `handover` since `6.1.0` (GH #892, GH #893, GH #895, GH #896) |
| `lead/{lead,state}` | `code`, `store` | `lead` **(sealed)**, since GH #1474 -- the switch beside the curator: way and target of each call |
| `dispatcher` | `code` | `dispatcher` (a single-cell template) |
| `brain` | `llm` | this template |
| `quick` | `llm` | this template, since GH #1248 -- the quick voice behind the curator |
| `quick_bridge` | `llm` | this template, since #1398 -- a copy of the quick voice for the calls whose target is `quick_bridge` |
| `schemas` | `code` | this template |
| `splitter` | `code` | this template |
| `errors` | `code` | this template |
| `route` | `code` | this template, since GH #1247 -- the route stamp of every turn |
| `decide` | `llm` (`provider: decisions`) | this template, since GH #1247 -- `./route`'s decider |
| `screen_judge` | `code` | this template, since #1279 -- the screen form of a turn, off as shipped |
| `screen_model` | `llm` | this template, since #1279 -- `./screen_judge`'s structured model |
| `second_judge` | `llm` | this template, since D54g GH #1506 -- `./route`'s second judge, off as shipped |

**The braces are an inventory, not an address list.** The four sealed sub-units declare
`params.ports: []`, so `./session-keeper`, `./collector`, `./curator` and `./lead` are the only sub-unit
addresses an edge from outside may name; `./session-keeper/stamp` and
`./collector/assemble` are refused with `hive_port_boundary`. Which cell inside picks the
message up is decided by the `in_` lane the edge sets, by the hive's own door edges. That
is what lets the inside of a sub-unit change without touching a caller.

### How the sub-units are referenced: by name and version (GH #277)

The five sub-units are **references**, not copies. Each of the five directories holds
one `config.json` and nothing else:

```json
{"cell": {"type": "ref", "template": "collector@9.0.0"}}
```

At instantiation the referenced template's tree takes that position, so the instance is
byte-for-byte the tree the copies used to produce -- and every cell inside it now records
the template it really came from: `collector/assemble` is stamped with the `collector` version it was grown from, with
`talky@9.0.3` above it in its provenance chain. `5.2.2` moves the `collector` pin to
`4.2.1` ([#728](https://github.com/mmeyerlein/meclaw/issues/728)): the answer of an advice or a
delegation round carries the member's turn, and `hop.late` beside it. The same version gives
`brain` the OpenRouter app attribution (`http_referer` / `x_title`, overridable by
`OPENROUTER_HTTP_REFERER` / `OPENROUTER_X_TITLE`, the form the memory-hive cells use), so a
talky's request names its app at the provider. `5.3.0` moves the `collector` pin to `4.3.0`
([#834](https://github.com/mmeyerlein/meclaw/issues/834)) and carries its brief leg across
this rim: `brief` leaves `./collector` for `.`, and `in_briefing` joins the entrance list into
`./collector` beside `in_bundle`. `5.4.0` moves the `collector` pin to `4.4.0` and the
`dispatcher` pin to `1.2.1` and sends a completion cut on `length` through the splitter
([#843](https://github.com/mmeyerlein/meclaw/issues/843)): `./brain -> ./splitter` takes
`length` beside `stop` and `tool_calls`, and `./splitter -> ./collector` restamps it to
`in_answer` -- the old `./brain -> ./collector` edge sent it past the splitter, sidecar and
all, into an answer that looked complete. `length` never reaches the dispatcher, and the
answer that leaves carries `hop.finish_reason` and `hop.truncated = "1"`. The knob `brief_slots` stays empty here -- a standalone talky
has no record of people beside it, and a brief that leaves for an address nobody wired would
hold every turn with a counterpart for ever; the assistant's ref markers set it, where the
member's brief road is drawn. `5.4.3` moves the `collector` pin to `4.4.1` and the
`dispatcher` pin to `1.2.2` ([#871](https://github.com/mmeyerlein/meclaw/issues/871)): the
splitter hands the block it cut out of an answer on as the body slot `sidecar_raw`, the
dispatcher passes it through, and the collector shows every earlier answer with its block in
the window (*The block rides beside the answer*, below). The same version shows a sentence
said beside a tool call with the memory contract's nothing form (knob `nothing_block`), and
reads an unfenced `{"memory": {...}}` as one block (*The legacy fence still reads*, below).
No lane and no edge moved, so it is the third digit.
`5.4.4` declares `hop.model` on `brain` ([#886](https://github.com/mmeyerlein/meclaw/issues/886)): the `llm` cell has always
written the model the provider served into that header slot, and the contract now says so, in the
wording every other `llm` cell of the library uses. No lane and no edge moved, so it is the third digit.
`6.0.0` references `curator` and moves the window, the episodes, the close batch and the
identity pack from the collector to it ([#889](https://github.com/mmeyerlein/meclaw/issues/889)); `in_prune`,
`in_thread_call` and `prune` left the boundary with them, so it is the first digit. The same
number declares on `brain` every hop key the `llm` cell writes into an answer, the cache keys
among them ([#890](https://github.com/mmeyerlein/meclaw/issues/890)).
`6.1.0` moves the `curator` pin to `1.1.0` and the `collector` pin to `5.1.0` ([#892](https://github.com/mmeyerlein/meclaw/issues/892),
[#893](https://github.com/mmeyerlein/meclaw/issues/893), [#894](https://github.com/mmeyerlein/meclaw/issues/894), [#895](https://github.com/mmeyerlein/meclaw/issues/895), [#896](https://github.com/mmeyerlein/meclaw/issues/896)): the curator runs as role `talky` and takes the `window`, `gap`
and `memory` sections from the splitter, answers the `history_*` tools and builds the memory
leg's question inside, the splitter takes the short block ids out of everything that leaves,
and the new lane `in_renewed` carries a renewed duplex call to the curator. A lane joined the
boundary, so it is the second digit.
`6.1.1` moves the `curator` pin to `1.1.1` ([#904](https://github.com/mmeyerlein/meclaw/issues/904)): the curator's cache clock keeps one
standing order instead of adding one per call. Only the pin moved, so it is the third digit.

**The library has to carry the four.** A reference resolves against the colony's template
registry, so `collector`, `curator`, `session-keeper` and `dispatcher` have to sit in
the same `templates/` directory as `talky` -- as they do in the shipped library. A tree
that copied `talky` alone gets `template not found` at the mutation, not at boot.

**The version is pinned on purpose.** A bare `collector` would resolve to whatever the
highest version on disk happens to be, so a standalone bump would silently re-point this
composite. The pin makes the composite say which version it was built against; moving it
is a `talky` bump, in the same commit.

Until GH #277 the sub-units lived here as byte copies of their `config.json` files, held
against their sources by a byte-identity pin. Its successor is
`crates/meclaw-colony/tests/gh277_composite_instantiation_is_byte_identical.rs`: the two
golden manifests prove the instantiated bytes did not move, and
`a_cell_inside_talky_is_stamped_with_its_own_template_and_names_talky_above_it` proves
the origin is recorded.

## Lanes

`params.ports` is empty (GH #228). **The address is the composite's own path**; what
a caller wants rides on `hop.route`, and the door edges inside decide which cell that
means. The four essential lanes are wired in the SAME mutation that instantiates the
composite -- an island without a crossing edge derives inactive and its timer never
spawns.

| lane | direction | what travels |
|---|---|---|
| `in_turn` | in | the surface turn. The edge MUST promote the channel identity to `context.channel`, and the round to `context.audience_set` if closed sessions are to reach a memory. Since 5.4.0 the rim carries two more things through to the collector untouched: the channel's tool scope (`context.tools_allow` / `context.tools_deny`, stamped by the channel edge, constant per session -- the collector sends it with every brain call of the session as `tool_scope`, through `./curator` since 6.0.0, [#845](https://github.com/mmeyerlein/meclaw/issues/845)) and turns of `origin: "peer"` with their `speaker` / `speaker_ref`, which the collector keeps as role `peer` and never as this agent's own answer ([#847](https://github.com/mmeyerlein/meclaw/issues/847)). See the collector's README, "The channel's tool scope" and "The other side's words". Since GH #1305 an **inner turn** enters here too (OR-AG-15): `hop.kind == "inner"` with `hop.inner_source` and `hop.deliver_channel_node` is an event without a speaking person (a reminder an app hands the companion). Its own door puts it on the channel `inner:<inner_source>` with `context.channel_node` = the delivery node, in the round the caller handed in (`context.audience_set`, required) -- so its generation is its own and its window is the person's round. The keeper refuses one without a node (`inner_unrouted`) or without a round (`no_round`) on `reject`. `./curator` frames its words (`inner_header`) and files them as `event`, never as the person's; the answer goes to the delivery node like any answer to `context.channel_node`. A person's turn (`kind` absent or anything else) passes the door untouched |
| `answer` | out | the finished turn. **Three** sorts since `collector@2.1.1`: a real answer, a round that hit `max_iter` (`hop.round_capped`, and since `collector@3.5.0` `hop.partial == "1"` with a named partial answer as its last turn, #570), and a turn the store refused to let be assembled (`hop.degraded`, which carries no `round_capped`). A fourth since GH #1619, only with the knob `error_reply` of `errors` set: the one sentence for a person whose turn a model cell failed, out of `./errors`, told apart by `hop.error_reply == "1"` beside `error_source` and `error_code` (see the knob table) |
| `write` | out | the closed session as one batch |
| `error` | out | a normalised failure report. **MUST** be wired. It also carries the refusals of the word-for-word check (`hop.error_source` `sidecar_verify`, GH #1079): one per item whose quote did not stand in its source, never the item's words -- see "Quotes are checked word for word". A failed model call names the model cell that failed in `hop.error_source` (`brain`, `quick` or `quick_bridge`; GH #1536): the edge into `./errors` stamps it as `hop.failed_cell`, because a cell knows no topology, and a failure without that stamp reads `brain` as before |

The rest, each optional and each still at the same address:

| lane | direction | what travels |
|---|---|---|
| `tool` | out | a tool call for a cell you wired; `hop.tool_name` says which |
| `turn_write` | out | **one message per turn, never a batch** (GH #298): one `user`/`assistant` turn, `hop.turn_id` = `<session_id>#<index>`, `hop.turn_index` and `hop.happened_at`. On unless the instance switches it off at `curator/writer` (since 6.0.0, GH #889) -- see "Per-turn episodes" |
| `recall` | out | a memory read this turn needs |
| `in_tool` | in | one tool result coming back |
| `in_advice` | in | an advisor's answer coming back |
| `in_delegation` | in | an errand the voice model handed the backend of its own accord, in a duplex call. It comes STRAIGHT from the channel, not through a firewall -- a firewall's exit stamps `in_turn`, and this is no turn of the conversation. Promote `context.delegation_id` (the correlation the answer travels back under) and `context.engine`. Since 5.2.0 |
| `in_renewed` | in | a duplex voice session of a running call was renewed at its provider's limit (GH #896): `hop.call_id`, `hop.engine`, `hop.renewal_n`. It goes to `./curator` only -- no round, no model -- and comes back out as ONE `sidecar` section `context` carrying `hop.renewal_n`, with the curator's handle `context.live` set on the way in (`hop.call_id` when `hop.engine` is `duplex`, else empty; D58 live), so the member's advice edge hands the running conversation to the call's new session with `context.call_id` back from the handle |
| `in_bundle` | in | a memory bundle coming back |
| `in_sweep` | in | an operator-forced session sweep |
| `in_round_sweep` | in | the operator lane of the collector's round table: a round that ran out of iterations |
| `in_pack` | in | a durable `system.*` slot for the brain: `identity`, `identity_short`, `persona`, `handover` or `instructions`, and nothing else. **Paired**: see `pack_ack`. Since 4.4.0 |
| `in_pin` | in | a pin of another hive for the brain's window, `{pins: [{text, source, until?}], replace_sources?}`, handed to `./curator`'s own `in_pin` (`templates/curator/README.md`). Nothing answers it. Since GH #916 |
| `in_note` | in | notes of another hive for the brain's window, `{notes: [{id, source, text, scope, until?, priority?, item?, receipt?}]}`, handed to `./curator`'s own `in_note` (`templates/curator/README.md`), which shows the live ones as one block opening the newest message of the person. A shown `once` note with a `receipt` answers on `note_receipt` (with the curator's `note_once` "1", D58 note, GH #1477); every other note answers nothing. Since GH #1303 |
| `in_feed` | in | an order of another hive that something goes into this agent's running session now, without waiting for a turn's end: head `live` (the curator's handle of the session), `session_id`, `turn_id`, `section` (the orderer's name -- what the voice takes is its own matter and the parent's edge), `sender`, optionally `once` and `at_turn_end`; the body leaves as the feed's body, its field `mark` goes into the mark `feed`. Handed to `./curator`'s own `in_feed` (`templates/curator/README.md`, "A feed on order"); this composite turns the curator's `feed_in` on ("1"), so the order leaves at once as ONE `live_feed` on the exit every live feed takes, or is booked with its reason. Nothing answers it. Since D58 feed (GH #1481) |
| `note_receipt` | out | the curator's answer to the sender of a shown `once` note that carried a `receipt`, handed out from `./curator` unchanged: hop `note_source`, `note_id`, `receipt`, `session_id`, `turn_id`, `target`, `at`, `messages: []`. Where it goes is wired by whoever sends the notes. Since D58 note (GH #1477) |
| `pack_ack` | out | the receipt `in_pack` answers with, accepted and refused alike: `hop.pack_owner`, `hop.pack_slots`, `hop.error_code` (empty, `slot_unknown` or `pack_empty`), `hop.pack_unknown`. Since 4.4.0 |
| `in_model` | in | a model package for the brain: a **params-only** body (an empty `system` slot, no `messages`) the colony's `llm-registry` pushes. It goes straight to `./brain`, past the collector, and nothing answers it; since 6.0.0 a package whose `hop.subscriber` ends on `/curator/summarizer` goes to `./curator` instead (GH #889). See "The model door". Since 5.4.0 ([#855](https://github.com/mmeyerlein/meclaw/issues/855)) |
| `model_refused` | out | a model push the brain refused: its error, with `hop.refused_subscriber` (the brain's path) and `hop.refused_model`, instead of on `error`. Draw it back to the registry beside the push edge, or it dead-letters `no_route`. See "The model door". Since 5.4.2 ([#863](https://github.com/mmeyerlein/meclaw/issues/863)) |
| `partial` | out | a sentence of an answer while `./quick` or `./brain` still streams it (the `llm` lane `partial`, `docs/cell-types.md` § llm): hop `seq`, `final` false, `partial_of`, no `finish_reason`; the body's one assistant `text` is cumulative and a prefix of the `answer` that follows. It goes from the model STRAIGHT to this rim -- never through `./splitter`, `./dispatcher`, `./collector` or `./curator`, so no ledger, window or memory holds a half answer. Only a model whose `partial_unit` is on emits it (off as shipped). The parent draws it to the surface channel and nowhere else. Since GH [#1411](https://github.com/mmeyerlein/meclaw/issues/1411) |
| `schemas` | out | the tool names this agent declares it uses (`{"tools": [...]}`), for a tools hive's `in_schemas` door. It leaves on a TICK, not per turn. **Paired**: see `in_menu`. Since 4.5.0 |
| `in_menu` | in | their declarations coming back, plus the names that hive had nothing under. Since 4.5.0 |
| `in_export` | in | a demand for the session ledger as a versioned document. It crosses to `./session-keeper` unchanged and the keeper's own walk answers it. **Paired**: see `dump`. Since 4.5.0. Since #1659 it reaches `./curator` too, which writes its wall under its path (`talky/curator`, `talky-chat/curator`) beside the keeper's ledger (`templates/curator/README.md` § The wall travels) |
| `in_import` | in | one part of such a document, for a keeper that is already running. Same crossing, same hive, same pairing. Since 4.5.0. A part whose `hop.import_hive` ends in `/curator` goes to `./curator` instead (since #1659): one message for the whole wall, `hop.import_from` the run, only into an empty wall (`wall_not_empty` otherwise) |
| `export_done` | out | the keeper (since #1659 also the curator, for its wall) inside this composite wrote its whole session ledger itself and says where: `hop.seed_dir` (relative to the fence its store declares), `hop.export_hive`, `hop.export_of`, `hop.rows_written`. Carried out unchanged -- this level owns no part of the document. Since 5.0.0 ([#555](https://github.com/mmeyerlein/meclaw/issues/555)) |
| `dump` | out | the receipt of one applied import part (`hop.rows_written`, `hop.export_final == "1"` on the last). Since #555 that is all this lane carries. **Drain it with a PLAIN `hop.route == 'dump'` test** -- an edge that also tested a second hop key reads as no drain under the `required_drains` probe. Since 4.5.0 |
| `answer_check` | out | the sent answer for the checker the splitter's knob `answer_check` names: one message per named section after every answer, `hop.section`, `hop.turn_id`, `hop.section_written` (`"1"`/`"0"`), body `{messages: [], section, verify_answer}` -- also when the model wrote the section empty or not at all. Nothing travels while the knob is empty; set, wire it to the checker. With `answer_check_sources` `turn+recall` the body also carries `verify_turn` and `verify_recall` (`[{ref, text}]`), added by `./curator`, and `hop.answer_check_sources`; a failed read of the round says `hop.sources_error` `store_error` instead ([#1306](https://github.com/mmeyerlein/meclaw/issues/1306)). See "The sent answer reaches its declared checker" ([#1255](https://github.com/mmeyerlein/meclaw/issues/1255)) |
| `stamp` | out | the route stamp of every turn for a reader outside, raised by `./route` only with its knob `stamp_out` `"1"`: body `stamp` = `{turn_id, session_id, channel, audience_set, path, intent, choices, duration}` -- no text, no turn notes --, hop `turn_id`, `path`, `fallback` on a fallback stamp. Nothing travels while the knob is `"0"` (shipped). See "A product's own questions" ([#1304](https://github.com/mmeyerlein/meclaw/issues/1304)). Since #1279 also `screen` and `screen_form` when present; such a stamp leaves on `verdict` as well (the copy on `stamp` without `hop.verdict`) |
| `verdict` | out | the stamp for the presenter's `in_verdict`: the rim copy of a route stamp that carries `screen` or `screen_form` (`hop.verdict` `"1"`, the same stamp also leaves on `stamp`; with `./route`'s `judge_context` `"1"` every route stamp, so a clarify turn, topic `none` or an unsure topic closes as `no_topic` at the presenter), and with `./screen_judge`'s `enabled` `"1"` the second stamp of the same turn, `{stamp: {turn_id, audience_set, screen_form}}`, which leaves only here. Hop `turn_id`. The route's copy needs `stamp_out` `"1"`; the judge's second stamp needs only `enabled` and leaves with `stamp_out` `"0"` as well. Nothing travels with both off; see "Screen and partials". Since #1279 |
| `in_delta` | in | a partial of a voice call (lane `partial`): the cumulative text as `messages`, `hop.turn_id` `<session_id>#<n>`. To `./route` as `in_turn` with `context.delta` `"1"` and the curator's handle `context.live` (`hop.call_id` when `hop.engine` is `duplex`, else empty; D58 live); its stamp goes to `./curator` only. Nothing answers it. Since #1279 |
| `in_part` | in | a contribution to the section of a target, `{target, source, value, subject?, until?}` -- today the presenter's `part` (its topic table, source `presenter`) --, to `./curator`, which keeps it unread for every view of the target (`./route` reads the leaf `presenter` of its view and folds every leaf of a source `view_sources` does not name into the decide state, #1657). Nothing answers it. Since #1279; D58 judge (#1480) renamed it from `in_screen_topics` `{topics}` |
| `in_seed_ask` | in | the voice channel's ask for a live session's seed (`hop.call_id`, `engine`, `session_id`, `reason`, `renewal_n`); the edge MUST promote `context.audience_set`. To `./curator` with its handle `context.live` (`hop.call_id` when `hop.engine` is `duplex`, else empty; D58 live). Answered on `seed`. Since #1279 |
| `in_seed_line` | in | one line of the start window, `{live\|session_id, position: head\|tail, order?, lasts: session\|always, text}` (no kind since D58 judge #1480), held by `./curator` per place (a new line replaces only the one in its place) and put in its place into the next seed; a `session` line goes with that seed, an `always` line stays. Since #1279 |
| `seed` | out | the answer to `in_seed_ask`: `{messages: [{role, text}], est_tokens, judge}`, hop `live`, `session_id` and `renewal_n` as the ask named them, or `messages: []` with `hop.refused` `no_live` (an ask without a handle) or `no_round`, or with `hop.degraded` `store` when the ledger refused the read (the call opens without a seed, a held line waits for the next one); `./curator`'s rim sets `context.live`, and this composite's exit `context.call_id` from it, by which the voice cell finds the session. To the voice channel's `in_seed`. Since #1279 |
| `in_call_end` | in | the end of a voice call (the voice cell's final `usage`, `hop.call_id`, `hop.engine`, `hop.session_id`); the edge MUST promote `context.audience_set`. To `./curator` as its lane `in_live_end` with the handle `context.live` (as on `in_seed_ask`, D58 live), answered on `live_facts`. Since #1369. Since #1401 also to `./session-keeper`, which seals the open generation of `context.channel_node` at once (`close_reason` `call_ended`; a generation still owing its last answer closes on that answer). The edge that brings the call end in MUST promote `context.channel_node` as well -- the voice cell does not set it, and without it the keeper closes nothing before the night. Since #1509 talky hands the keeper the handle `context.live` as it hands the curator (from `hop.call_id` of a `duplex` call), so the keeper records the end of the live session and refuses its late turns with `live_ended` |
| `live_feed` | out | the curator's feed of a duplex session after a closed turn (`hop.section`), only with its knob `live_feed`; `context.call_id` set from the curator's handle on the way out; to the voice channel's `in_advise`. Since #1279 |
| `live_facts` | out | the answer to `in_call_end`: `{messages: [], live, session_id, seed_used, facts: [{source, id, text}], delegations: [{turn_id, text}]}`, `hop.live`/`hop.session_id` back and `context.call_id` set from the handle, `hop.refused` `no_round`/`no_live` or `hop.degraded` `store` with empty lists. Since #1369; named `call_facts` until D58 live (GH #1482), the curator's name passed on |
| `propose` | out | the curator's proposal out of a `clarify` question and its answer; to affinity's `in_propose`. Since #1279 |
| `opened` | out | a conversation began (GH #1305): ONE per session generation, out of `./session-keeper` when its stamp's knob `conversation_events` is `"1"` -- hop `session_id`, `channel`, `channel_node`, `audience_set`, `opened_at`, `turn_id`, body `messages: []`, no text. Off (the shipped `"0"`) nothing leaves |
| `closed` | out | a conversation ended (GH #1305): ONE per close, out of `./curator` right behind its `write` in the same emission when the curator writer's knob `conversation_events` is `"1"` -- hop `session_id`, `channel`, `channel_node`, `audience_set`, `opened_at`, `closed_at`, `reason` (`round`, `night`, `idle`), `turns_person`, `turns_assistant`, `last_turn_id`, `degraded` (`store` when the store refused the close's reads twice and no `write` left, the counts then 0), body `messages: []`, never a word. Off nothing leaves |
| `inner_silent` | out | an inner turn answered with silence (GH #1305): nothing went to the channel; hop `inner_source`, `turn_id`, body `messages: []`. Only when the dispatcher's knob `conversation_events` is `"1"`; off, the silence ends the round and a stderr line of the dispatcher is all that is said. The silence reaches the dispatcher because the edges into `./brain` and `./quick` set `hop.silence_ok` "1" for an inner turn (`context.inner_source`, which the round-trip exits `recall`, `errand` (D58 target: one route for either errand class) and `tool` keep, and every other exit clears), so the llm cell lets an answer without text through instead of `empty_answer` (GH #1320); a person's turn carries no such key |

### The sessions leave, and come back (`in_export` / `in_import`, GH #475)

The keeper inside this composite has carried a transfer lane since `session-keeper@2.1.0`,
and for one release nothing above it forwarded one. So the sessions -- the one table that
remembers which conversation belongs to which channel -- stayed behind on every rebuild,
and a member reborn from its own export greeted a person it had been talking to for a year
as a stranger. Three edges close that, and all three are pure transit:

```json
[
  { "from": ".", "to": "./session-keeper",
    "condition": "has(hop.route) && hop.route == 'in_export'" },
  { "from": ".", "to": "./session-keeper",
    "condition": "has(hop.route) && hop.route == 'in_import' && !(has(hop.import_hive) && hop.import_hive.endsWith('/curator'))" },
  { "from": "./session-keeper", "to": ".",
    "condition": "has(hop.route) && hop.route == 'dump'" }
]
```

**No modifier, deliberately.** The lane is named the same on both sides of every boundary
it crosses, so a `set_hop` here would rename a lane onto itself -- and worse, it would hide
the pairing from the drain probe that `required_drains` runs through the real edge
evaluator.

**This composite reads no part and judges none.** What may leave is the keeper's own walk;
the document format is the keeper's own (`meclaw-session-export/1`); the idempotency of a
repeated part is the keeper's own probe. What is added here is a door and an exit, which is
the whole of the finding.

**A refusal does not travel on `dump`.** The porter refuses on the keeper's `reject` lane,
which `./errors` already drains and normalises -- so an export that aborted mid-walk and a
brain that returned a 500 leave this composite on one lane, in one shape, and the parent
still drains one edge. Above this level, [`assistant`](../assistant/README.md) passes the
same lanes through and [`member`](../member/README.md) carries them out; since #555 the
keeper's own store writes the ledger and nothing on the way files anything. A member's
whole recipe is in [`../member/README.md`](../member/README.md) § *The export, and the cell
this level no longer owns*.

**The curator's wall travels beside the sessions (since [#1659](https://github.com/mmeyerlein/meclaw/issues/1659)).** Two more edges in and three out: `. -> ./curator` on `in_export`, and on an `in_import` whose `hop.import_hive` ends in `/curator` (the keeper's import edge excludes exactly that address, so one part reaches one store); `./curator -> .` on `export_done`, `dump` and a transfer's `reject` (`has(hop.port_run)`, renamed `error`), each excluding a model refusal (`!has(hop.refused_subscriber)`) like every other exit of the curator. A refused transfer does NOT go through `./errors`, which would rebuild its head: it leaves on `error` with `hop.reject_reason`, `hop.export_hive` (`talky/curator`, `talky-chat/curator`) and `hop.port_run`, the way `cogny` hands its own; `./curator -> ./errors` takes every other `reject` (`!has(hop.port_run)`). The set, its format and the empty-wall rule: [`../curator/README.md`](../curator/README.md) § *The wall travels*.

**`in_prune` and `prune` left with `6.0.0`**: the window they cut moved to `curator`,
whose ledger only appends ([#889](https://github.com/mmeyerlein/meclaw/issues/889)).

**The lane names are the contract, the cell names are not.** `session-keeper`,
`collector`, `curator`, `dispatcher` and `errors` are implementation: they may be renamed, split
or replaced in a version bump and no parent notices, because no parent addresses them.
A lane may not -- removing or renaming one is a breaking change to every caller, and it
gets a CHANGELOG Breaking entry and a new major version, not a patch. Which lanes exist
and what each is for is in `params.contract`, in the template itself.


Plus, per instance, the two **advisor lanes** to an agent core -- see below.

```json
{"from": "<surface>", "to": "./talky",
 "condition": "has(hop.user_id) && int(hop.user_id) == 12345",
 "modifier": {"set_hop": {"route": "'in_turn'"},
              "set_context": {"channel": "hop.chat_id",
                              "audience_set": "'[\"member:alex\",\"agent:scribe\"]'"}}},
{"from": "./talky", "to": "<reply sink>",
 "condition": "has(hop.route) && hop.route == 'answer' && !has(hop.round_capped) && !has(hop.degraded)"},
{"from": "./talky", "to": "<day archive or memory>",
 "condition": "has(hop.route) && hop.route == 'write'",
 "modifier": {"set_hop": {"route": "'in_batch'"}}},
{"from": "./talky", "to": "<drain or alarm>",
 "condition": "has(hop.route) && hop.route == 'error'"}
```

**The channel promotion is the parent's duty, and it is not optional.** Without
`set_context: {"channel": ...}` on the ingress edge every chat of the colony lands on
the channel `default` -- the right answer for a single-surface colony, the wrong one for
a bot with many chats. Whatever a surface calls "the same conversation partner" goes in
there: a Telegram/Slack `hop.chat_id`, a room, a phone number.

**The round belongs on the same edge.** One talky serves one round -- a change of the
participant set ends the generation and a new talky takes over (ADR-0002 E8) -- so the
ingress door is where `context.audience_set` is declared, as a JSON list in affinity
vocabulary. The keeper writes it onto the generation row at the open, the close carries it
back out on the write port, and a `memory-drain` on that port refuses a batch that has
none. Leave it out and the closed sessions of this talky do not reach a memory; nothing
anywhere on the path invents one (GH #273).

**Numbers on the hop need `int()`.** A proxy delivers JSON integers, CEL deserialises
them as `uint`, and a bare `hop.user_id == 12345` is silently **false** -- no error, no
log line. Every numeric condition on the ingress edge carries the cast.

**The reply lane carries three sorts.** A real answer; a round that hit
`max_iter`, marked `hop.round_capped == "1"` and -- since `collector@3.5.0` --
`hop.partial == "1"`, whose last turn is a **named partial answer** rather than the raw
end of the tool round ([#570](https://github.com/mmeyerlein/meclaw/issues/570)); and
-- since `collector@2.1.1` -- a turn that could not be assembled at all because the store
refused a read or a write, marked `hop.degraded == "1"` with `hop.store_error` and
`hop.store_operation` beside it
([#343](https://github.com/mmeyerlein/meclaw/issues/343)). The third sort carries **no**
`round_capped`, so a guard written against that key alone lets a failure through as a
real reply -- which is why the example edge above tests both.

**A real answer carries NEITHER key, and `!has()` is therefore the right test.**
`round_capped` and `partial` are written by the **seam** -- the message the assembler
builds for the brain, and the capped exit that leaves on `answer` instead of asking again.
A real answer does not come through the seam at all: it arrives on `in_answer` and leaves
on `answer` with nothing but the routing keys. So on the reply lane the three sorts read
as: a real answer has neither key, a capped round has `round_capped == "1"` **and**
`partial == "1"`, and a degraded turn has `degraded == "1"` and neither of the other two.

A paragraph here claimed the opposite from `talky@4.5.1` up to `4.6.0` -- that the
assembler stamps `round_capped` on every answer, so the guard had to read
`has(hop.round_capped) && hop.round_capped == '0'`. It does not, and that guard matches
nothing: measured against the shipped script, and against the two composite tests that
deliver a reply through this edge
(`talky_composite.rs`, `gh273_a_swept_close_reaches_the_memory.rs`), both of which use
`!has(hop.round_capped)`. Repaired with #570.

The composite does not decide which of the three a user sees: guard the reply edge with
`!has(hop.round_capped) && !has(hop.degraded)` and give each of the other two its own
edge (the error drain is the usual target for both) -- or let them through deliberately.
`hop.partial` is what tells the capped sort apart from a degraded one if you want to
render it rather than drain it: since `collector@3.5.0` it carries a readable sentence.

### Per-instance lanes (not lanes of this template)

**Tools stay outside.** The tool set is the per-agent choice, so the composite carries no
tool cells and no map of them. Wiring a tool is one edge pair:

```json
{"from": "./talky", "to": "./search",
 "condition": "has(hop.route) && hop.route == 'tool' && has(hop.tool_name) && hop.tool_name == 'web_search'"},
{"from": "./search", "to": "./talky",
 "modifier": {"set_hop": {"route": "'in_tool'"}}}
```

**Both halves of that condition matter.** `hop.route == 'tool'` is the lane -- it is what
tells a tool call apart from the `answer`, `write` and `error` traffic that leaves on the
same address -- and the `has()` guards are not decoration: an emission that carries no
`tool_name` at all makes an unguarded comparison **error** in CEL, which skips the edge
with a log line per lane per message. A tool name nobody answers to dead-letters and
stalls that round until the collector's idle window closes it (`round_idle_ms`).

### The tools the composite serves itself

**The model reads its own wall since `talky@6.1.0`**
([#893](https://github.com/mmeyerlein/meclaw/issues/893)): `history_search`, `history_read`
and `history_outline`. The wall is `curator`'s ledger, a store no cell outside that hive may
read, so the three are served inside it and never leave on the tool lane. One ordinary edge
takes every name that starts `history_` to the curator, one takes its answer to the collector:

```json
{"from": "./dispatcher", "to": "./curator",
 "condition": "has(hop.route) && hop.route == 'tool' && has(hop.tool_name) && hop.tool_name.startsWith('history_')",
 "modifier": {"set_hop": {"route": "'in_history_call'"}}}
{"from": "./curator", "to": "./collector",
 "condition": "!has(hop.refused_subscriber) && has(hop.route) && hop.route == 'tool_result'",
 "modifier": {"set_hop": {"route": "'in_tool'"}}}
```

The curator also declares the three, as a second answerer of the collector's menu question,
and `./collector`'s `params.tools` names them; a channel's `allow` list stays its whitelist,
so a channel that narrows the tools and wants these names them too. They take the place of
`thread_recall`, the collector's round-table lookup, retired with `talky@6.0.0`
([#889](https://github.com/mmeyerlein/meclaw/issues/889)). Every other name leaves on the exit
below -- `memory_recall` since `5.0.0` ([#552](https://github.com/mmeyerlein/meclaw/issues/552)).

**`code` belongs to the curator too** ([#1670](https://github.com/mmeyerlein/meclaw/issues/1670)). One ordinary
edge takes a call named `code` to `./curator` (`in_code_call`); the script's inner calls leave the curator on
`tool` with their flat operation name and the mark `hop.code_mark`, and `./curator -> .` moves the mark into
`context.code_mark` and hands them on like the dispatcher's tool exit, so the parent stamps them as `talky`: a
script may write only what talky may. Their results come back marked (`. -> ./curator` on `in_code_result`); the
door to the collector leaves a marked `in_tool` out. The answer of the `code` call reaches the collector as a
`tool_result` like a `history_*` answer, without the mark. While no model calls `code`, none of these edges fires.

**The tool exit stopped naming names.** `./dispatcher -> .` on `hop.route == 'tool'` is a
**guarded default edge** since `4.2.0` ([#283](https://github.com/mmeyerlein/meclaw/issues/283),
ruling Q1): it is consulted only when no ordinary edge out of `./dispatcher` fired for the
message. An ordinary edge on a reserved name silences the exit for itself
and no term of exclusion is written anywhere. A reserved name would cost one ordinary
edge and **no** change to the exit at all -- which is the whole difference between a default
edge and the negation chain it replaces. It is also what made `memory_recall` and
`thread_recall` cheap to give back: one edge deleted each, and the name leaves on the default
like every other tool.
Since `6.6.7` ([#1044](https://github.com/mmeyerlein/meclaw/issues/1044)) the exit stamps `hop.recall_input_soft` on a `memory_recall` from
the context that `./curator -> ./brain` lifts off the model call (the curator's usable window,
empty without a package; empty on every other tool), so a recall the model asks for itself is
sized like the pushed one -- still on the default, no edge more. Every exit of the composite
clears the key.

**Two properties keep that honest, and both are measured against this tree rather than
assumed.** The guard is not decoration: `./dispatcher` emits four sorts (`calls`, `result`,
`answer`, `tool`) and default suppression is **sender-wide**, so an unguarded default would
try to carry `calls`/`result`/`answer` outward whenever nothing ordinary happened to fire
for them. And there is **no unconditional tee**: `./dispatcher` has five out-edges here and
every ordinary one is conditioned on its own lane. If you add a tee of your own -- a logger,
a tap, a mirror, at `./talky/dispatcher` -- condition it on its own routes, or it silences
this default for every tool call and your tool cells go dark.

**The brain's seed went with it:** `brain/seed/system.jsonl` carried the `thread_recall`
schema and nothing else, and since `6.0.0` this composite ships no system state at all
([#889](https://github.com/mmeyerlein/meclaw/issues/889)).

### The sentence a memory-carrying persona has to contain

Whatever else an agent's identity says, one boundary is topology-invariant and belongs in
its instructions **verbatim**:

> What stands in this conversation window is your own knowledge, not something to look up.
> A question about what was just said you answer immediately, with no tool and no bridging
> sentence. The core / the memory is for what is **not** in the window.

Without it the front model asks memory for what it was handed a moment ago (#150, measured
in production): the answer is *correct*, so nothing looks broken — it just cost a bridging
sentence, a consult round trip and about six seconds instead of one and a half. The
instructions of a persona naturally enumerate what the core is FOR (deep thinking,
research, planning, long-term memory) and, without this sentence, never say what it is not
for. "What did I just tell you" reads, literally, as a memory question.

The same sentence is what keeps the boundary honest in the other direction: it names the
window as the model's own knowledge **and** the long-term store as the thing it must ask
for, so a question about an earlier day still leaves through the lane it should.

Seven more lanes, all of them the parent's decision since `6.0.0` -- the thread tool the
composite drew itself left with GH #889. Every one of them lives
**at the composite's own address**. `talky` declares `params.ports: []`, so a **runtime
mutation** may name no endpoint but `./talky`: an `add_edges` naming `./collector`,
`./session-keeper` or `./talky/dispatcher` is refused with `hive_port_boundary`, and the
last of those spellings would not even be this template's frame.

**The seal guards the mutation path, not the boot.** Only the `add_edges` of a mutation
diff is checked; the birth topology is deliberately out of scope (ruling 2026-08-15,
`crates/meclaw-colony/src/mutation/port_boundary.rs`) -- whoever writes a parent's
`params.graph` has the whole tree in front of them, and that is authorship, not a breach.
So a parent template *can* wire a cell straight at `./talky/dispatcher` at boot, and one
shipped test does exactly that. It has a consequence you have to carry: such an edge is an
ordinary out-edge of that sender, so it counts in the sender-wide suppression below. Do not
read the seal as a promise that nothing outside can ever reach a cell in here -- it is a
promise about what a later mutation, possibly written by a model, may reach into.

Which cell inside picks the lane up is
the door edges' business, exactly as it is for the four essential lanes:

| lane | endpoint | when |
|---|---|---|
| memory recall | `./talky` route `recall` out, lane `in_bundle` in | the per-turn leg only with `curator/push.memory_tier` set (the curator asks when the round opens, GH #1658; without it the curator hands the collector an empty leg itself); the same pair also serves the memory **tool** below |
| memory tool | **the parent's** -- since `5.0.0` `memory_recall` leaves on the ordinary tool exit and the parent routes it to a memory hive, which declares the schema and answers the call | GH #552. Up to `4.6.1` the composite answered the name itself and this row said "nothing to wire"; it does not any more. The `assistant` level ships the four edges (`templates/assistant/README.md`), and the recall pair above is the same road's other leg |
| forced sweep | `./talky` lane `in_sweep` | an operator or a second schedule |
| housekeeping | `./talky` lane `in_round_sweep` | a timer; the template never fires it itself. `in_prune` left with `6.0.0` (GH #889) |
| per-turn write | `./talky` route `turn_write` out | one message per turn into a memory hive's `in_episode` lane; on by default -- see below |
| memory lookup | **nothing to wire any more -- RETRACTED in `4.5.1`** (GH #530). The `ask_memory` errand is retired; a fast memory question is the `memory_recall` row two lines up, answered since `5.0.0` by the member's own memory hive | the row used to send that question to a core that has no memory leg. See *The one errand, and the memory question that is not one* |
| the sidecar | `./talky` on `hop.route == 'sidecar'`, distributed on `hop.section`: `section == 'memory'` to the memory hive's `in_remember` lane, **plus** its `reject` egress into the parent's own drain | one message per section of the block a turn's answer carried -- see "The sidecar". Since `talky@5.1.0` the port is `sidecar` and not `extraction`, and the memory annotation is one section on it (GH #605); before that the lane carried nothing else. Since `talky@4.1.0` it is a ROUTE and not a tool name: a parent still wired on `hop.tool_name == 'remember'` writes nothing |

### Per-turn episodes (`turn_write`)

The write port fires at the **close**. For a day archive that is right; for a memory it
means nothing said today is retrievable until the night sweep has run, so a question
about the last exchange is answered out of an empty store. The `turn_write` lane closes
that hole, and since GH #298 (ruling Q11) it is the **only** path from this conversation
into an episodes table -- which is why it is on by default.
Since `6.0.0` it leaves `./curator`'s writer, in the contract `collector@4.4.1` shipped
([#889](https://github.com/mmeyerlein/meclaw/issues/889)).

What leaves is **one message per turn**, never a batch: one `user`/`assistant` turn in
`messages[]`, with `hop.turn_id` = `<session_id>#<index>`, `hop.turn_index` and
`hop.happened_at` beside it. That is the shape a memory hive's `in_episode` lane reads, so
the route is wired straight at the hive -- no decomposer in between:

```json
{"from": "./talky", "to": "./memory/keep",
 "condition": "has(hop.route) && hop.route == 'turn_write'",
 "modifier": {"set_hop": {"route": "'in_episode'"},
              "set_context": {"session_id": "hop.session_id",
                              "turn_id": "hop.turn_id",
                              "happened_at": "hop.happened_at"}}}
```

**Whoever wires the parent, wires this.** A `talky` inside a shipped `member` gets
it for free since [#527](https://github.com/mmeyerlein/meclaw/issues/527) — the member
draws exactly this edge from its own `./assistants` container to its own `./memory-hive`,
and drew none until then, so every colony grown from the library emitted the lane into a
`hive_no_route` at the OS root. A hand-drawn topology still owes it, and the edge above is
the one to copy: **`turn_id` off the HOP**. `context.turn_id` is a round uuid, `hop.turn_id`
is the deterministic id `./curator`'s writer mints, and an edge that promotes the context key writes
episodes the inline bind can never find.

**The `write` route is not a second half of this.** It carries a closed session with its
`rounds` slot, for whoever archives a day; wiring it into the same memory would be a
second writer over turns this lane already wrote. The two documents are different on
purpose (GH #298) -- and whoever consumes `write` for something else (a day archive, the
memory hive's close pass) is untouched, because `turn_write` is a route of its own
precisely so that the close-only consumers stay close-only.

**Delivered twice is written once** -- moved to `curator` with the writer (GH #889),
and the `turn_id` is deterministic, so a repeat is recognisable downstream as well.

### The route stamp (`./route` and `./decide`, GH #1247)

Every turn is classified before the round is built. The keeper's `turn` goes to
`./route` **beside** `./collector` (two edges on the same condition, both restamped
`in_turn`), so the classification never holds the turn back. `./route` asks
`./decide` ONE call, and the answer leaves as ONE stamp on `./collector`'s lane
`in_route`:

```json
{"turn_id": "<channel turn>", "path": "simple", "p": 0.91, "intent": "question",
 "needs": ["tool"], "families": ["web"], "duration": 212}
```

Exactly these seven keys, in the body slot `stamp`; `hop.turn_id` and `hop.path` ride
beside it for an edge to test. The stamp is a **recommendation**: the curator decides
the round (R-WP-1). `path` is one of the classes in `./route`'s param `classes`, four as
shipped -- `talk`, `simple`, `complex`, `research` (R-WP-9) -- and `p` is the decider's
confidence in it. `needs` lists the names of `needs` (`tool`, `reasoning`, `research`; a set may add `memory`
for a question that needs what the person said earlier -- their people, their life, their past,
[#1435](https://github.com/mmeyerlein/meclaw/issues/1435))
and `families` the names of `families` (`web`, `history`: the tool families of this
composite's menu) the decider said yes to at `yes_threshold` or more -- the families at
`family_threshold` when a set gives it a number ("" as shipped: `yes_threshold`); the families are
the hint the curator scopes a quick round's tools by. A family a turn owes (`owed_families`,
[#1568](https://github.com/mmeyerlein/meclaw/issues/1568)) stands among them whatever the decider said: a turn with a
message of an origin the param names carries a duty, and the tool that fulfils it is offered; the
owed names ride out and back on the hop (`owed`, in context `route_owed`) like the moment of the ask. `intent` is one of `intents`, or
`""`. `duration` is how long the decider took, in ms: the moment of the ask rides on the
hop of the call (`asked_at`), into context on the way to `./decide` (`route_asked_at`)
and back onto the hop of the answer, so `./route` keeps no state.

**Unsure or broken is `talk`.** A chosen class below `threshold`, an error of the
decider (no model, a timeout, a refused credential) or a turn without text all stamp
`fallback_class` (`talk`) with `p` 0, no needs and no families, and say which it was in
`hop.fallback` (`unsure`, `error`, `no_text`; `late` only for a sharpened turn, below).
**A slow verdict is not cut here (GH #1562).** `./route` stamps every verdict when it
comes; the ONE bound of the wait is `route_wait_ms` of `./collector`. A stamp inside it
cuts the turn; a stamp past it reaches no part of the turn, which left without it -- the
collector marks the stamp a turn fired with, and only that one reaches a later seam of
the round or a delegation the turn opens -- and travels on to the guard as the rim copy
(`stamp_out`) alone, its choices and notes whole. The answer never waits for it.
`late_ms` is deprecated: still accepted, ignored, and a set that names it gets the stderr line `route: late_ms is ignored; route_wait_ms is the one bound` on every verdict. `unsure_families` `"1"` ([#1412](https://github.com/mmeyerlein/meclaw/issues/1412)) lets an
`unsure` stamp keep the families the decider said yes to -- they are their own yes/no questions, like
`choices` -- while its needs stay empty; off as shipped. `stamp_needs_yes` `"1"`
([#1466](https://github.com/mmeyerlein/meclaw/issues/1466)) adds an eighth key to a judged stamp,
`needs_yes` -- `{"memory": 0.05, "tool": 0.9}`, the yes-value of every asked need the decider
answered with a number, also below `yes_threshold`; a need it did not answer is absent, never 0.
`needs` and `p` cannot tell a need that was nearly named from one that surely is none (`p` is the
confidence of the path), and the curator's `recall_skip_sure` reads the yes-value of `memory`. A
fallback stamp and the rim copy never carry it; off as shipped, the seven keys. As shipped `./decide` has no model, so every turn is stamped `talk` until the model
registry's overlay or the installing set's `override_params` names one.

`./decide` is an `llm` cell on `provider: decisions`, the form of `presenter/decide`:
its model comes through the model door (`in_model` with `hop.subscriber` ending in
`/decide`, the brain's door lets that push pass), a refused push leaves as
`model_refused`, and its credential comes through the credential lane at `./decide`
(see *The credential connect point*). In `meclaw-os` the builder's `grow_level assistant`
announces each talky's `./decide` to the model registry as a subscriber with
`"protocol": "decisions"`, no start value and the cell's `requirement`, beside the push edge
onto this rim and the way back of a refusal ([#1559](https://github.com/mmeyerlein/meclaw/issues/1559)).
Its calibration comes with that push and nowhere else: a decider the registry never pushes to
answers every turn `decision_uncalibrated`, and the route takes its fallback. Another composite asks its own route question by
giving `./route` its own `classes`, `intents`, `needs` and `families`
(`override_params`).

**A product's own questions (`choices`, `stamp_out`, `context_turns`, GH #1304).** All three ship
off, and off the stamp and the decide call are the bytes above.

- `choices` -- `{<name>: {question, options: {<option>: describe}, fallback, threshold?, notes?}}`
  -- are asked in the SAME decide call as `path`, as `choices.<name>`. A choice needs two options
  or more and a `fallback` that is NOT one of them; the model is never offered it, and a choice
  that breaks either rule is not asked. Each choice falls back on its own: an unsure `path` keeps it,
  while an error or a choice below its own `threshold` (default: `threshold`)
  gives the fallback. The stamp then has nine keys: `choices{<name>: {value, p, source:
  model|fallback}}`, never empty, and `turn_notes`, the note under `notes` of every value the
  model chose (`id` and `source` `route.<name>`, `scope` `turn`, `priority` 0). The collector
  parks both with the route leg and carries the notes on every seam of the turn as
  `hop.turn_notes`; `./collector -> ./curator` lifts them into `context.turn_notes`, where the
  curator renders them right before the person's newest turn -- in that same turn, without a
  round trip. A late stamp carries no note: the round is already on its way. Only the `brain`
  way shows turn notes (the quick role's `notes_share` is 0, and a consult or research turn is
  first spoken to by the quick bridge), so a stamp with a note leaves on `notes_class` (`talk`
  as shipped) whatever path the decider named, with the `p` of the choice that set it and
  `hop.steered` naming the note (GH #1340). `notes_class` `""`, or a class `./route` does not
  ask, keeps the decider's path.
- `stamp_out` `"1"` sends the stamp out of the rim as well, on `stamp`, without the text and
  without the notes. `session_id`, `channel` and `audience_set` come from the context of the
  keeper's turn, so a reader knows the round. A turn without a round (no `audience_set`, or
  an empty one) raises no rim copy at all -- fail-closed, as the round is everywhere else;
  `[]` is a round, the person alone.
- `context_turns` above 0 lets the decider read the person's last turns of the running
  generation and round, in a block before the turn. `./route` first orders a view without a
  target from the curator (`view_ask` -> `in_view_ask`, answered as `view` -> `in_view`, D58
  [#1480](https://github.com/mmeyerlein/meclaw/issues/1480); the same round rule as
  `history_read`), sized by the curator as a share of the decide target's window
  (`./history`'s `view_share`, [#1526](https://github.com/mmeyerlein/meclaw/issues/1526); the
  view says its budget back as `budget_tokens`); the turn's text rides out and back in `context.route_state`. The read hop counts in
  the stamp's `duration`. At 0 there is no read hop.


**Screen and partials (#1279, [#1279](https://github.com/mmeyerlein/meclaw/issues/1279)).** All off as
shipped, and off every message is the bytes above. A switch here and in the section above
(`clarify`, `judge_context`, `stamp_out`, `./screen_judge`'s `enabled`) is on with JSON `true`,
`"1"`, `"true"` or `"on"` and off with anything else -- the presenter's rule
([#1370](https://github.com/mmeyerlein/meclaw/issues/1370)).

- With the person's how-questions in the view (the leaf `view_sources.hints` of the target's
  family, `affinity` in talky; the curator keeps them per person, [#1279](https://github.com/mmeyerlein/meclaw/issues/1279)),
  `./route` renders them in the decide state as `How this person meant earlier requests
  when asked`, one line per how-question, its answer and its class; no hints, no block.
  The hints count against the view's `budget_tokens` beside the turns the wall already put in
  the window, at the view's `chars_per_token` (#1526; none named: the estimate of three) (no budget named: no bound) ([#1363](https://github.com/mmeyerlein/meclaw/issues/1363)): the newest that fit stay
  whole, older ones go whole, and a cut ends the block on
  `...[cut: <k> of <n> hints shown, <t> of <total> tokens; budget of the window]`.
- `./route`'s `judge_context` `"1"` orders a view for the target its `view_target` names (with
  `context_turns` as `turns`, also at 0; D58 [#1480](https://github.com/mmeyerlein/meclaw/issues/1480))
  and folds it into the decide state before the turn: the view's messages (the earlier turns of
  both sides), the leaf `topic`, the screen line, and now and place from the leaf `frame`.
  `./decide` takes no window (provider `decisions`), so the route folds the view itself, byte for
  byte the text of before. talky sets `view_target` to `decide` on `./route` and
  `./screen_judge` alike -- one family for the judgement of the composite, where the presenter's
  screen topics (source `presenter`) and the person's how-questions (source `affinity`) arrive;
  `view_sources` names those two leaves. A cell ships no built-in target.
- Every OTHER leaf of the target's family -- the section of the deciders, a contribution on
  `in_part` of any source -- is folded too ([#1657](https://github.com/mmeyerlein/meclaw/issues/1657)):
  one fact line `- <source>: <text>` each under `Also known for this decision (oldest first):`,
  after the how-questions and before now and place. The view ask names the target alone; the
  curator reads what the target is from its catalog line (`provider` `decisions`, as `./decide`
  ships it), adds the topics for deciders -- contributions that name the class, not a target --
  and dates every leaf by its arrival. Oldest first by the leaf's `at` (RFC 3339);
  a leaf without one counts as older than every dated one, and equal ages go by source name -- one
  fixed order. The two leaves `view_sources` names keep their place and form, and a view without
  other leaves gives the bytes of before. The sum counts against the view's `budget_tokens` beside
  the turns and the hints, at the view's `chars_per_token` (no budget named: no bound): what does
  not fit falls whole, oldest first, and the block ends on
  `...[cut: <k> of <n> contributions shown, <t> of <total> tokens; budget of the window]`. No
  questions are added: the decisions wire's bound on questions (#1371) is untouched. No producer
  ships yet; a contribution ends with its `until` as before.
  When the screen leaf holds topics, the SAME decide call asks the screen question:
  `screen.topic` over every topic plus `none`, ONE `screen.lead` over the candidates of every topic
  with two or more and ONE `screen.further` over the candidates of every topic with one or more (plus
  `none`), each candidate as `<topic>/<key>` -- three questions however many topics stand, so the call
  stays within the decisions wire (#1371). The lead belongs to the chosen topic
  ([#1412](https://github.com/mmeyerlein/meclaw/issues/1412)): a lead of another topic gives way to the
  block of the chosen topic with the most weight in the lead's distribution (`p` per option, the first by
  name on equal weight); with no weight on any of its blocks the lead stays `""` and the presenter's
  standard leads. A further of another topic is none. A refused decide call stamps the fallback and says so on stderr. The stamp
  then carries `screen {topic, confidence, lead, further}` -- not on `none`, not under `threshold`,
  never on `clarify`; without candidates `lead` and `further` stay `""` and the presenter takes its
  standard.
- `./route`'s `clarify` `"1"` offers the class `clarify` (its description under `classes`, or a
  default one); `"0"` never asks it, even where `classes` names it.
- A product choice named `screen_form` also stands on the stamp and its rim copy as
  `stamp.screen_form`. A rim copy that carries `screen_form` or `screen` is marked
  `hop.verdict` `"1"` and leaves the rim twice: on `stamp` as before (without the hop key) and
  on `verdict`, the presenter's `in_verdict`. With `judge_context` `"1"` every rim stamp is
  marked so -- clarify, topic `none` and an unsure topic included --, because the presenter in
  its stamp mode closes a turn as `no_topic` only when a stamp arrives, else as `timeout`.
- Do not set both: a product choice `screen_form` and `./screen_judge`'s `enabled` `"1"` give
  the form twice (the first stamp from the decider, the second from the judge; the presenter
  keeps the later one).
- `./screen_judge`'s `enabled` `"1"` hears the keeper's turn beside `./route`, orders a view for
  its `view_target` (`context.judge_for` `screen_judge` takes the answer back to it, not to
  `./route`) and folds it as the route does, asks
  `./screen_model` once -- an `llm` cell whose answer is held to `{screen_form}` by
  `provider_extra.response_format` (json_schema, `active`, `accompanying`, `referring`, `none`), its
  model empty as shipped like `./decide`'s, with its own model door, refusal exit and credential
  connect point; its instructions tell each form by what the person asks for (to be shown
  something, about the world, about entries of their own, for nothing to look up), never by
  the length of the answer (#1417) -- and sends ONE stamp `{turn_id, audience_set, screen_form}` out of the rim on
  `verdict`, never on `stamp`.
  The route stamp never waits for it; an error, a refusal, an answer that is no form or a turn
  without a round sends nothing. Its own `context_turns` (4) sizes the read;
  the curator sizes its budget by the target's window (#1526).
- `in_delta` (a voice partial) reaches `./route` as `in_turn` with `context.delta` `"1"`: the wall
  is read as for a turn (`context_turns`, `judge_context`; the curator answers a delta from the
  round's newest rows, the call has no generation yet, #1369), then one decide call whose text
  rides out and back in `context.route_state` on its own decide pair, and the stamp leaves as `delta_stamp` -> `./curator` `in_delta_stamp` with `text_norm`
  and, since #1404, the partial's handle `live` (D58 live; set on the way in) and `session_id`
  (one space between words, lower case, trailing `.!?…,;:` and space cut) -- never the collector,
  never the rim. Every exit clears `context.delta` and `context.judge_for`.

**The lead decides the way (GH #1247; since GH #1474 the hive `./lead` beside the curator).** `./collector -> ./curator` names the main model, `hop.target` `brain`, the target of every call the lead names none for, and lifts the seam's `hop.path` into `context.path` (every edge out to `.` deletes it). The families of the folded menu, the only names `./dispatcher` unfolds (GH #1260), ride on the curator's model call as `hop.tools_folded`, beside them `hop.tools_hinted`; since GH #1671 the curator's `./policy` folds, and the model edges (`./curator -> ./brain`, `./quick`, ...) lift both into the context, every edge out to `.` deleting them. The lead's `path_routes` (set at `./lead`, with `departures`, `fallback`, `bridge_target`, `errand_tool` and `errand_family`; the template ships them empty) picks the way: `brain` (`talk`, the conversation model with its whole sidecar, GH #1260); `quick` (`simple`: the short window with the sidecar contract, the class's tools `quick_tools` callable and the stamp's other families as hints) reaches `./quick` (below); `consult` and `research` (`complex`, `research`) leave the composite as `consult` with `hop.consult_id` and the whole window, without a call of `./brain` -- the parent routes it to its backend like a `consult_cogny` call, and the answer comes back on `in_advice`. The collector ships `route_wait_ms` `0`, so no turn has a path and every call takes `brain` until an instance switches the wait on.

### The second judge (`./second_judge`, D54g GH #1506)

Off as shipped. The route stamp comes from a small, fast decider, and one bar (`threshold`,
0.6) decided whether its class stood. Measured on a live turn: a plain request was stamped
`clarify` with `p` 0.70 -- above the bar -- and the speaker asked the person back instead of
doing what was asked. A question back on a clear sentence tells the person they were not
understood. So `./route` acts only on what it is sure of, and a model that takes a window
decides the rest:

| param of `./route` | shipped | what it does |
|---|---|---|
| `sure` | `{}` | the bar of each steering statement, `{path, move, second}`; a statement without an entry stands at `threshold`. Under its bar a statement is not in the stamp. |
| `sharpen` | `[]` | the statements a second judge sharpens; read today: `path`. With `path` listed, `clarify` is never stamped by the first verdict, however sure -- not on a partial's stamp either, and `notes_class` never steers a stamp onto it: only the second judge's sure word does. |
| `second_judge` | `""` | the route the call to the second judge leaves on; this composite wires `second_judge` to `./second_judge`. `""`: nobody is asked, the unsure statement is dropped. |
| `second_wait_ms` | `5000` | the bound a sharpened turn waits for the second judge, from the moment the sharpening began. It is the one wait of a sharpened turn; `./second_judge` ships its operation timeout, the bound of its one call, under it (`4000`), so a judge that does not answer reports its error before the bound -- a set that gives the judge more time raises both and keeps the timeout under the bound. `0` or less: no bound of `./route`. |
| `route_wait_ms` | `0` | the ONE bound of the wait, the same param as `./collector`'s: it must equal collector/assemble `route_wait_ms`, and the set writes one value into both. `./route` sharpens a verdict only while `now - asked_at` is under it; a later verdict belongs to a turn that has left and is stamped at once, without view, second judge or route-hold notice (below). `0`: no bound, sharpened as before. |
| `moves` | `{}` | the moves the composition offers for HOW the speaker answers a turn, `{<name>: when it fits}`. With the list set the same decide call asks `move`, a choice over the list plus `none`; a move named at `sure.move` stands on the stamp as `move`. `./route` knows no move by name. |

The road of a sharpened turn, all of it on lanes of `./route` (it keeps no state: the first
verdict, the request and the two moments ride on the hop and back through
`context.route_first`, `route_state`, `route_asked_at` and `route_second_at`):

1. `in_decision`: the class is under `sure.path`, or it is `clarify`. No stamp leaves.
   `./route` orders a view of its own on `view_ask` -- the same request `{turns,
   budget_tokens, target?}` the first verdict's view is ordered with -- with `hop.first`
   (the decider's answers as JSON text). `context.judge_for` `second_judge` brings the
   answer back on `in_second_view`, not on `in_view`.
2. `in_second_view`: one call leaves on `second_judge` for `./second_judge`, an `llm` cell
   like `./screen_model` (model empty as shipped, its own model door, refusal exit and
   credential connect point): the view's `messages` and `system` as its window (the
   target's family as its two named leaves `{text}` and the other leaves of the deciders'
   section folded into one leaf `section` within the budget of the first decider's block,
   the family marked `$replace`, so the judge's lasting tree holds this view's alone and
   an ended contribution falls there too, GH #1657), the request as the last message, the question (the classes with the composition's descriptions and
   what the first verdict said) as `system.instructions`. Its answer is held to
   `{"path": {"choice", "p"}}` by `provider_extra.response_format`. With `moves` set
   the question lists the moves and `none` as well, and the answer may carry
   `"move": {"choice", "p"}` beside the class.
3. `in_second`: ONE stamp. The second verdict's class takes the place of the first one's;
   `clarify` only when the second judge names it at `sure.second`. Below that, on an error
   of `./second_judge` (its operation timeout included), an answer that is no JSON object or
   a class that is not offered, the stamp leaves without the statement: `fallback_class`,
   `hop.fallback` `unsure`. What the first verdict said beside the class (intent, needs,
   families, choices) stays; a move the second judge names takes the place of the first
   verdict's and is read at `sure.move` like it. There is no third judge.

No fallback asks back either: where `sharpen` names `path`, a `fallback_class` set to
`clarify` is not stamped -- an error, late, unsure or textless stamp carries the shipped
value `talk` instead, because only the second judge stamps the class that asks the
person back. Without `sharpen` the param stands as before.

The move: with `moves` set, the decide call of every turn carries one question more,
`move`, a choice over the composition's list plus `none` -- the same call, no second
one, and `none` is always offered, because a choice the model must make puts a manner
on every turn. A name of the list at `sure.move` stands on the stamp as `move`; `none`,
a name outside the list and everything under the bar leave the stamp without one, and
the speaker chooses as it always did. An unsure move alone never calls the second
judge: it has no consequence the speaker cannot carry itself. A move steers the
speaking and nothing else. `./collector` parks it with the stamp's leg and carries it
to the curate seam as `hop.move`; there the curator's `class_notes` may hold a note
under `<class>/<move>`, which stands in the window in place of the class's note
(`templates/curator/README.md`, *Class notes*). It picks no target, opens and closes no
tool and changes no way, and the question to `./lead` never carries it. The names and
the notes are the composition's: the installing set writes `moves` on `./route` and the
`<class>/<move>` entries on its curator node.

The wait (written turns): the collector's `route_wait_ms` is the one bound of the wait
(GH #1562), and `./route` carries the same value. A verdict that comes when
`now - asked_at` has reached it belongs to a turn that has left: `./route` sharpens
nothing for it -- no `view_ask`, no second judge, no route-hold notice -- and stamps it at
once as an unsure verdict without a second judge, its choices (the risk) and their notes
whole, `hop.fallback` `late`; the rim copy carries it to the guard, the collector drops it
for the fired turn. At `0` (shipped) `./route` has no bound and sharpens as before. From the second judge's `view_ask` on, the bound is `second_wait_ms`, counted from `hop.second_at`: a view
or an answer that reaches `./route` after it is not the turn's verdict, and the turn
closes with ONE stamp without the unsure statement, `hop.fallback` `late`. That
`view_ask` carries the bound as `hop.wait_ms`, and a second edge hands it to
`./collector` on `in_route` as a notice (no stamp; `state`, `first` and the two moments
taken off the hop, the start of the sharpening handed on as `hop.wait_from`): the
collector then holds the turn for its stamp until that start plus the bound -- one
wait, counted from one moment in both cells --, however old the window leg is against
`route_wait_ms`. The operation timeout of `./second_judge` (`external_timeout_ms`,
4000 as shipped) is no second wait: it bounds the judge's one call and stays under
`second_wait_ms` (5000), so a silent judge ends in an error (`hop.fallback` `unsure`)
before the bound; only a turn whose view or answer comes later closes as `late`. Only a composition with
`route_wait_ms` above 0 waits for a stamp at all; at 0 (shipped) the notice is parked
unread, like the stamp.

A partial (`context.delta` `"1"`) is never sharpened, and a sure first verdict that asks
nothing back never is; a partial's stamp drops the statement a whole turn would sharpen.
With `sure` or `sharpen` set every stamp carries `trail` `{first, p,
fallback, sharpened, second, second_ms}` -- names and numbers, never the request:
`first` and `second` stand only when they are classes the question offered, any other
answer of a model stands as `""`; the
collector carries it on the seam as `hop.trail` (the JSON text of the object), and the
curator's `route` mark takes it (`templates/curator/README.md`). The collector waits for a
stamp only with `route_wait_ms` above 0 (shipped 0): sharpening steers a turn only in a
composition that waits for the stamp.

### The quick voice (`./quick`, GH #1248)

**A second model cell behind the curator.** `./quick` is an `llm` cell beside `./brain`: the
curator sends it every call it routes `quick` -- a turn its stamp calls `simple`, the
speaker after a speakable tool result, and the bridge of a `complex` or `research` turn (see
`templates/curator/README.md` § *The curator decides the way*) -- and everything else to
`./brain`. Its edges are the brain's, once more: `./curator -> ./quick` on `quick`
(`restore_ttl`), `./quick -> ./splitter` on `stop`, `tool_calls` and `length`, the tap
`./quick -> ./curator` on `in_llm`, `./quick -> ./errors` on an error of a call that is no curator call or is a bridge (the error of every other quick call goes to the brain with the curator's `escalate` mark, reason `no_answer`, GH #1352) and a refused push out to
`.` as `model_refused`. The bridge's error edge leaves the curator's main calls to the curator as well, except a call of a delegated turn (`context.delegation_id`): its error also reaches `./errors`, exactly once, so the duplex cell that delegated the turn hears that it failed (GH #1536); for an `error` the curator still writes its wall row and `errand_outcome`. A push of the model registry addressed to `.../quick` takes its own door
(`. -> ./quick` on `in_model`); the brain's door lets it pass.

**A sibling for the side call (#1398).** `./quick` is a stateful `llm` cell and runs one call at a time, and a
call cannot be cancelled inside it. `./quick_bridge` is a copy of `./quick` (the same params: model, app id,
reasoning off, timeouts) that takes every call whose target is `quick_bridge` (`hop.target`, named by the lead's
`bridge_target` or `event_routes`), so such a call never waits behind the tool round on `./quick`. `./curator ->
./quick_bridge` comes in a person's and an inner turn's copy, with the same modifiers as the road onto `./quick`;
`./quick_bridge` carries `./quick`'s cut to the splitter, its tap, its error drain and its refused push. It has its
own model door (`. -> ./quick_bridge` on `in_model`), the brain's door lets it pass, and it stands in the credential
lanes beside `./quick` (below). talky ships `bridge_target` `*:quick`, so as shipped no call reaches it. The quick
voice's speculation (#1275, its cell `./quick_spec`, the lanes `in_spec_llm`, `in_spec_partial` and `spec_release`)
is gone since GH #1584.

**Born on the brain's start value, moved by a tier.** `./quick` carries `${ctx.model}` like
`./brain`, so a fresh composite speaks quick turns on the brain's model; the model registry moves
it to the row of the tier `quick` once the cell is subscribed there (`subscribe` with
`tier: quick` -- a tier is an operator statement, an announcement of the tree never sets one).
Its `params.requirement` says the same need in prose. Reasoning is off
(`reasoning: {"enabled": false}`): a spoken turn waits for hidden reasoning before its first
token. It says one short sentence beside every tool call it makes, so the person hears it while
the tool runs.

## The internal wiring, edge by edge

Seventy-five edges of round in this hive's `params.graph` (the seventy-fifth GH #1670's: the model's
`code` call `./dispatcher -> ./curator` on `in_code_call`; the seventy-fourth GH #1555's: a section of a heard turn's silent call (`context.call_kind` `sections`) that the policy's stamp `context.call_sections` names, `./splitter -> ./curator` on `in_section` -- the edge knows the section by the stamp, never by its name; the seventy-third GH #1658's: the keeper's turn
into `./curator` on `in_round_open`, beside its edge to the collector, the round's memory leg coming back as
`./curator -> ./collector` on `bundle` in place of the collector's own `recall`; the seventy-second D54g b3err's, GH #1536: the failed bridge call of a delegated turn `./quick_bridge -> ./errors`; the sixty-ninth to seventy-first GH #1526's: the
package line of `./decide`, the target of the judges' view, into `./curator` on `in_limits_row` (never to
`./route`), and the curator's two asks for it `./curator -> ./decide` on `catalog_ask`, one bound by
`hop.catalog_for` and one without a handle, as it asks the three model cells below, OR-583.grenzen.15; the
sixty-eighth D54g stamp's, GH #1506: the notice of a sharpened turn `./route -> ./collector` on `in_route`, the second judge's `view_ask` a second time, with `hop.wait_ms`; the sixty-fourth to sixty-seventh D54g stamp's, GH #1506: the second judge's view ask `./route -> ./curator` on `in_view_ask` with `hop.first`, the view back on `in_second_view`, the call `./route -> ./second_judge` and its answer on `in_second`; the sixty-third D58 moveout's, GH #1476:
the lead's orders to the curator `./lead -> ./curator` on `in_feed` -- the early interrupt of a crisis heard
on a partial, which the curator takes because this composite sets its `feed_in` "1"; the sixty-first and
sixty-second D58 lead's, GH #1474: the curator's two lanes to its lead `./curator -> ./lead` on
`lead_ask` and `lead_note`, and the verdict home `./lead -> ./curator` on `in_lead`; the fifty-eighth to sixtieth D58 target's: the
curator's ask without a handle (`catalog_ask` without `hop.catalog_for`) onto `./brain`, `./quick` and
`./quick_bridge`, which it sends when it holds no profile for the target of a call;
the fifty-fifth to fifty-seventh GH #1450's: the
curator's catalogue ask `./curator -> ./brain`, `./quick` and `./quick_bridge` on
`catalog_ask`, each bound to its cell by `hop.catalog_for`; the fifty-second to fifty-fourth GH #1449's: the
package lines of `./brain`, `./quick` and `./quick_bridge` into `./curator` on `in_catalog`;
the fifty-first GH #1440's: the
role's self summary `./brain -> ./curator` on `in_summary_self`; the forty-sixth to fiftieth #1398's:
the curator's two roads onto `./quick_bridge`, and the bridge's cut to `./splitter`, its tap into `./curator` and
its error drain into `./errors`; the thirty-eighth to forty-fifth #1279's:
a partial's own decide pair `./route -> ./decide` and back, its stamp `./route -> ./curator` on
`in_delta_stamp`, the keeper's turn into `./screen_judge`, its read of the curator's wall and the
answer, and its call of `./screen_model` and the answer; the thirty-third and thirty-fourth the
route stamp's read of the curator's wall and its answer, GH #1304, the thirty-fifth a check that
asks for its words on its way to `./curator`, GH #1306, the thirty-sixth and thirty-seventh the
inner turn's copies of the rounds into `./brain` and `./quick`, which set `hop.silence_ok`,
GH #1320; the speculation's edges of #1275, #1398 and GH #1415 went with GH #1584) -- plus the one hundred and five that ARE the
boundary (forty-five door edges from `.`, sixty leaving towards it, and those are the lanes
above; w3 wandtraeger (GH #1659) adds the curator's transfer doors `in_export` and `in_import` into `./curator` and its exits `export_done`, `dump` and a refused transfer as `error`; w3 codeweg (GH #1670) adds the door `in_code_result` into `./curator` (the result of an inner call of a `code` call, by its mark) and the exit of that inner call out of `./curator` on `tool`; w2 (GH #1353) adds the params door `in_params` -- one door edge per cell with a params overlay and per inner hive, ten, and the way back of their answers, sixteen; w1 fehlerwort (GH #1619) adds the exit `answer` out of `./errors`, the one sentence of a failed model call; GH #1528 (d58-3 ballast) adds the ballast judge's model door `in_model` into `./curator`; D54g stamp (GH #1506) adds the second judge's model door `in_model` into `./second_judge` and its refused push; D58 note (GH #1477) adds the exit `note_receipt` out of `./curator`; D58 feed (GH #1481) adds the door `in_feed` into `./curator`; d54s abbruch (GH #1587) adds the door `in_delegation_cancel` into `./curator`; #1398 adds the sibling's model door `in_model` into `./quick_bridge`
and its refused push; #1411 adds the `partial` exits of `./brain` and `./quick`; #1369 adds the door `in_call_end` into `./curator` and the exit `call_facts` out of it, #1401 the same door into `./session-keeper`; #1279 adds five doors -- `in_delta` into `./route`, `in_screen_topics` (since D58 judge #1480 `in_part`), `in_seed_ask` and
`in_seed_line` into `./curator`, the screen model's door `in_model` into `./screen_model` -- and six
exits -- `seed`, `live_feed` and `propose` out of `./curator`, `verdict` out of `./route` (a rim stamp
that carries the screen) and out of `./screen_judge` (the second stamp), and the screen model's refused push; the thirteenth is the brief leg's request, GH #834, the fourteenth a refused model
push, GH #863, and twelve of them leave `./curator` -- `write`, `turn_write`, `pack_ack` and
its summarizer's `model_refused` since 6.0.0, GH #889, `sidecar` for the `memory` section it
passes on unchanged, GH #892, and for a gap's find spoken as `fact` in a duplex call, the
memory ask, the collector's and a gap's own, GH #895, and the answer to a stats question,
`stats`, GH #926, the things its `things` section saw and a candidate's receipt, `thing_seen`
and `candidate_ack`, GH #949, and the answer to an app's ledger read, `read`, GH #949, and the errand of a turn stamped
`complex` or `research`, `consult`, GH #1247, and the twenty-first a refused model
push of `./decide`, GH #1247, and the twenty-second one of `./quick`, GH #1248, and the twenty-third
the sent answer for its declared checker, `answer_check` out of `./splitter`, GH #1255, the
twenty-fourth the route stamp for a reader outside, `stamp` out of `./route`, GH #1304, and the
twenty-fifth the same check with the words it answered, `answer_check` out of `./curator`, GH #1306,
the twenty-sixth a conversation's beginning, `opened` out of `./session-keeper`, GH #1305, and the
twenty-seventh an inner turn answered with silence, `inner_silent` out of `./collector`, GH #1305 (a
conversation's end, `closed`, rides the `write` exit of `./curator`);
the sixth door is the mutation
receipt, GH #553, the seventh is the `in_menu` fan that reaches `./schemas` beside the
collector, GH #783, the eighth is the model door straight into `./brain`, GH #855, the ninth
the pack door and the tenth the summarizer's model door, both into `./curator`, GH #889, the
eleventh a gap's bundle into `./curator`, GH #895, the twelfth the renewed duplex call,
`in_renewed` into `./curator`, GH #896, the thirteenth door another hive's pin,
`in_pin` into `./curator`, GH #916, the fourteenth door an observer's stats question,
`in_stats` into `./curator`, GH #926, the fifteenth a push candidate, `in_candidate` into
`./curator`, GH #949, the sixteenth an app's ledger read, `in_read` into `./curator`, GH #949, and the seventeenth
the decider's model door into `./decide`, GH #1247, and the eighteenth the quick voice's model door into `./quick`, GH #1248, and the nineteenth another hive's notes, `in_note` into `./curator`, GH #1303, and the twentieth an inner turn, `in_turn` with `kind` `inner` into `./session-keeper` on its own channel `inner:<source>`, GH #1305).
The two halves are the whole of this file, counted from it. Every one of the forty-two names a
sub-unit **by its path**: three of the fifteen nodes below are sealed hives, so the address is
the hive and the lane in the third column is what the door behind it reads; what those three
draw INSIDE themselves is theirs and is not counted here. Read it as the round it is:

```
session-keeper --(turn, session_id -> context)-->  collector   in_turn
session-keeper --(turn, session_id -> context)-->  route       in_turn   <- beside the collector, GH #1247
route --(decide, asked_at -> context.route_asked_at)--> decide          <- one call per turn, GH #1247
decide --(!credential_request, !refused_subscriber)--> route  in_decision  <- asked_at back on the hop; the state too when route sent it out, #1506
route --(stamp)----------------> collector  in_route   <- THE ROUTE STAMP, GH #1247
route --(view_ask, !has(first), asked_at + state -> context)--> curator  in_view_ask  <- context_turns above 0 or judge_context, D58 #1480
curator --(view, !refused_subscriber, !judge_for)--> route  in_view  <- the view, the state back on the hop
route --(view_ask, has(first), judge_for + asked_at + state + first + second_at -> context)--> curator  in_view_ask  <- the second judge's view, #1506
route --(view_ask, has(first) && has(wait_ms), second_at -> wait_from)--> collector  in_route  <- the notice: this turn's stamp is being sharpened, #1506
curator --(view, judge_for 'second_judge')--> route  in_second_view  <- #1506
route --(second_judge, asked_at + first + second_at -> context)--> second_judge   <- one structured call, #1506
second_judge --(!credential_request, !refused_subscriber)--> route  in_second  <- #1506
route --(decide, has(state) -> context.route_state)--> decide   <- a partial's call, #1279
decide --(context.delta '1')--> route  in_decision  <- the partial's text back on the hop, #1279
route --(delta_stamp)----------> curator  in_delta_stamp  <- a partial's stamp, #1279
session-keeper --(turn, session_id -> context)-->  screen_judge  in_turn  <- beside route, #1279
screen_judge --(view_ask, judge_for + state -> context)--> curator  in_view_ask  <- #1279, D58 #1480
curator --(view, judge_for 'screen_judge')--> screen_judge  in_view  <- #1279, D58 #1480
screen_judge --(screen_model)--> screen_model   <- one structured call, #1279
screen_model --(!credential_request, !refused_subscriber)--> screen_judge  in_verdict  <- #1279
session-keeper --(close, session_id + channel + audience_set -> context)->  curator   in_close

collector ==(curate, int(hop.iter) < 12, restore_ttl)==> curator  in_curate  <- the whole round, GH #889/#919
curator ==(brain, int(hop.iter) < 12, restore_ttl)==>  brain      <- THE SEAM, GH #1247
curator ==(quick, int(hop.iter) < 12, restore_ttl)==>  quick      <- the short window, on a model cell of its own, GH #1248
curator ==(model_call, hop.target 'quick_bridge', int(hop.iter) < 12, restore_ttl)==>  quick_bridge  <- the side call on a cell of its own, #1398
collector --(menu)--------------> curator    in_slots   <- the answered tool menu, GH #464
collector --(schemas)-----------> curator    in_schemas <- the curator answers the menu too, GH #892
curator --(tool_schemas, !refused_subscriber)--> collector  in_menu  <- tool_answerer 'curator', GH #892
session-keeper --(turn)--------> curator    in_round_open  <- the round opens beside in_turn, the curator asks, GH #1658
curator --(bundle, !refused_subscriber)--> collector  in_bundle  <- the empty leg of a round it does not ask, turn_id := hop.turn_id, GH #1658
brain --(any answer, !refused_subscriber, no self summary)--> curator  in_llm   <- the tap, GH #889
brain --(any answer or refusal, context.summarize '1')--> curator  in_summary_self  <- the curator's self summary, never spoken, GH #1440
quick --(any answer, !refused_subscriber)--> curator  in_llm   <- the quick voice's tap, GH #1248
quick_bridge --(any answer, !refused_subscriber)--> curator  in_llm  <- the bridge's tap, #1398
brain | quick | quick_bridge --(package, !finish_reason)--> curator  in_catalog  <- the model's package line, on a push or a question, #1449
decide --(package, !finish_reason)--> curator  in_limits_row  <- its package line sizes only its view, #1526
   .      --(in_pack)-----------> curator    <- THE DOOR IN THE WALL, GH #458
   .      --(in_pin)------------> curator    <- another hive's pin, GH #916
   .      --(in_note)-----------> curator    <- another hive's notes, GH #1303
   .      --(in_feed)-----------> curator    <- an order to feed a running session now, D58 feed (GH #1481)
   .      --(in_stats)----------> curator    <- an observer's question, GH #926
   .      --(in_model)----------> brain      <- THE MODEL DOOR, past the collector, GH #855
   .      --(in_model, subscriber ends /curator/summarizer)--> curator   <- GH #889
   .      --(in_model, subscriber ends /decide)--> decide   <- the decider's model door, GH #1247
   .      --(in_model, subscriber ends /quick)--> quick     <- the quick voice's model door, GH #1248
   .      --(in_model, subscriber ends /quick_bridge)--> quick_bridge  <- the sibling's door, #1398
   .      --(in_model, subscriber ends /screen_model)--> screen_model  <- the screen model's door, #1279
   .      --(in_model, subscriber ends /second_judge)--> second_judge  <- the second judge's door, #1506
   .      --(in_delta)----------> route   in_turn, context.delta '1'  <- a voice partial, #1279
   .      --(in_part | in_seed_ask | in_seed_line)--> curator  <- #1279, in_part D58 judge #1480
   .      --(in_bundle, context.gap_ask)--> curator  in_gap_bundle  <- a gap's find, never the collector's, GH #895
schemas --(operation == schemas)-> collector  in_menu   <- this agent's own sidecar offer, GH #783
brain --(stop | tool_calls | length)--> splitter  <- the sidecar cut, GH #379; length since 5.4.0, GH #843
quick --(stop | tool_calls | length)--> splitter  <- the same cut for the quick voice, GH #1248
quick_bridge --(stop | tool_calls | length)--> splitter  <- and for its bridge, #1398
splitter --(stop | tool_calls)---> dispatcher
splitter --(length)--------------> collector    in_answer   <- a cut answer, its sidecar cut too
splitter --(sidecar: window | gap | memory | things, or sidecar_verify)--> curator  in_section  <- the curator's sections, GH #892; a section to check, GH #1079
splitter --(sidecar, any other)-->  .        <- one per section, out of the sidecar port
splitter --(sidecar, a silent call, section in context.call_sections)--> curator  in_section  <- the sections the policy's stamp names, GH #1555; the two above refuse a silent call
splitter --(answer_check, answer_check_sources set)--> curator  in_answer_check  <- the check asks for its turn's words, GH #1306; a silent call's check only when context.call_check names its section (GH #1555 knob 2)
brain --(error | content_filter, !refused_subscriber)-> errors   failed_cell := 'brain'  <- the drain's error_source, #1536
quick --(error | content_filter, !refused_subscriber)-> errors   failed_cell := 'quick'
quick_bridge --(error | content_filter, !refused_subscriber)-> errors   failed_cell := 'quick_bridge'
quick_bridge --(error | content_filter, !refused_subscriber, delegation_id, a main call of the curator, !tool round)-> errors   failed_cell := 'quick_bridge'  <- a delegated turn hears its failure, #1536
brain --(partial, !finish_reason)---> .   <- a sentence while the model streams, GH #1411
quick --(partial, !finish_reason)-> .   <- the same for the quick voice
brain --(has(refused_subscriber))--> .   route := 'model_refused'  <- a refused push, GH #863
session-keeper --(reject)--------> errors    <- the session store refused a step
curator --(reject, !refused_subscriber, !port_run)--> errors  <- a quote that is not in its source, GH #1079
errors --(error)--> .                  <- the one normalised report, MUST be wired
errors --(answer)--> .                 <- error_reply set: the person's one sentence for a failed model call, GH #1619
curator --(turn_write, !refused_subscriber)--> session-keeper  in_answered  <- the answer receipt: a sealed generation closes after its last answer stands on the wall, GH #953

dispatcher --(calls)---> collector   in_calls    dispatcher ==(tool, DEFAULT)==> [your tools]
dispatcher --(result)--> collector   in_tool
dispatcher --(answer)--> collector   in_answer
dispatcher --(tool, history_*)--> curator    in_history_call   <- the model's own wall, GH #893
curator --(tool_result)----------> collector  in_tool
dispatcher --(tool, code)--------> curator    in_code_call      <- the model's script, GH #1670
curator --(tool, code_mark)------> .          context.code_mark <- an inner call, stamped as talky by the parent, GH #1670
. --(in_tool, context.code_mark)--> curator   in_code_result    <- its result, never the collector's, GH #1670
curator --(consult|research)----> collector  in_depart   <- the departure of the curator's consult, so its answer finds the turn, GH #1247
curator --(lead_ask | lead_note, !refused_subscriber)--> lead  <- the question of each call, the notes, GH #1474
lead --(lead_verdict)--> curator  in_lead   drops cur_origin   <- the verdict of each call, GH #1474
lead --(in_feed)------> curator  in_feed   drops cur_origin   <- the lead's orders (the early interrupt), D58 moveout GH #1476

curator --(write)------------>  .            <- the close batch, out of the write port
curator --(pack_ack)--------->  .            <- the pack receipt, GH #458
curator --(answer_check)----->  .            <- the check with verify_turn and verify_recall, GH #1306
curator --(consult|research)-->  .   route := 'consult'  <- a complex turn straight to the backend, GH #1247
curator --(model_refused)---->  .            <- the summarizer's refused push, GH #889
curator --(stats)------------>  .            <- the answer to it, GH #926
curator --(sidecar)---------->  .            <- the memory section, unchanged, GH #892; a gap's find as `fact` in a duplex call, GH #895; a checked section, GH #1079
curator --(recall)----------->  .            <- the memory ask; a gap's own lifts gap_ask into context, GH #895
curator --(export_done|dump)-->  .            <- the wall's transfer receipts, GH #1659
curator --(reject, port_run)-->  .   route := 'error'  <- a refused wall transfer with its reason, GH #1659
collector --(schemas)--------->  .            <- what tools this agent declares, GH #464
collector --(brief)----------->  .            <- the counterpart's brief, GH #834
decide --(has(refused_subscriber))--> .   route := 'model_refused'  <- the decider's refused push, GH #1247
quick --(has(refused_subscriber))--> .   route := 'model_refused'  <- the quick voice's refused push, GH #1248
quick_bridge --(has(refused_subscriber))--> .   route := 'model_refused'  <- the sibling's refused push, #1398
screen_model --(has(refused_subscriber))--> .   route := 'model_refused'  <- #1279
second_judge --(has(refused_subscriber))--> .   route := 'model_refused'  <- #1506
screen_judge --(verdict)------->  .            <- the second stamp, screen_form only, #1279
route --(stamp_out, has(verdict))--> .   route := 'verdict'  <- a rim stamp with the screen, for the presenter, #1279
curator --(seed | live_feed | propose)-->  .   <- #1279

[sealed]  session-keeper  collector  curator  lead   [plain]  brain  quick  quick_bridge  schemas  splitter  dispatcher  errors  route  decide  screen_judge  screen_model  second_judge
```

**A self summary is never spoken (GH #1440).** With the curator's `summarizer_self` `1` a rebuild sends the brain one call with `hop.summarize` `1`. `./curator -> ./brain` lifts `summarize`, `summary_call` and `summary_token` into the context (empty on every other call); every edge out of `./brain` -- to the splitter, the partial exit, the tap, the errors and the refusal exit -- is closed to a context with `summarize` `1`, and the answer or refusal of such a call goes to the curator on `in_summary_self` alone, the three keys dropped. Every exit's `delete_context` drops them as well, so no next turn carries them. The quick voice and its sibling are not touched.

**The edges inside the sealed sub-units are not drawn here, and that is the point.** A sealed sub-unit takes its
lane at its own `{"from": "."}` door edges and distributes behind them -- `session-keeper`
alone brings eighteen edges, `collector` five, `curator` its own
([`../curator/README.md`](../curator/README.md)), `lead` four ([`../lead/README.md`](../lead/README.md)) -- and none of that is
visible to, or wireable by, the hive above. What the edges above state is the
whole of talky's own topology.

**The one `==` in the fan-out block is the default edge.** `dispatcher --(tool)--> [your
tools]` is consulted only when no ordinary edge out of `./dispatcher` fired for the message;
since `6.0.0` no ordinary edge claims a tool name (GH #889).

**The loopback bound is an edge literal, on purpose.** `int(hop.iter) < 12` is a safety
belt, not the policy: the round is bounded by `max_iter` (default 8), which
ends a runaway round with a message on the `answer` lane instead of a silence. The edge
number only has to be larger. Env substitution does not reach edge conditions -- a
`${VAR}` there would be registered verbatim and fail to parse as CEL -- so raising it is
a mutation: `remove_edges` first, `add_edges` second, in **two** mutations. A remove and
an add of the same endpoints in ONE diff match over the post-state and take the new edge
with them.

**`restore_ttl` sits on two edges of the seam, each once per round.** `iter` counts brain
answers, and a bundle of fifteen calls is one answer, one iteration: the edge into the brain
restores once and the `curate` edge restores once, both under the same bound. The substrate refuses
a restoring edge without a condition, because the iteration bound is then the only thing
left stopping the loop.

**The seam starts at the collector (GH #919).** Since #889 the curator stands between the
collector and the brain, and its intake, policy and handover spend about twenty routing
decisions of ledger round trips on every round. The `curate` edge restores the budget too,
under the same bound: otherwise the curator pays out of whatever the legs before it left.
Measured on the shipped road: the memory's recall leg costs 26 decisions, a turn with an
audience reached the curator with 20 left and crossed into the brain at 1, and one level
more above the generation dead-lettered it `ttl_expired` inside the curator.

### The door in the wall (`in_pack`, GH #458)

**Moved to `curator`** ([#889](https://github.com/mmeyerlein/meclaw/issues/889)): since
`6.0.0` the pack enters `./curator`, which holds what the closed list allows -- `identity`,
`identity_short`, `persona`, `handover`, `instructions` -- in its ledger and hands it to the brain with the next
call; the lane, its receipt and the edge that opens it are unchanged at this rim.

**`in_pack` and `pack_ack` are one decision**, paired in `params.required_drains`. The
receipt answers unconditionally, because from the sending side a push that landed and a
push that reached nothing are the same silence otherwise.

```json
{"from": "<member>/affinity", "to": "./talky",
 "condition": "has(hop.route) && hop.route == 'answer' && hop.subscriber == './talky'",
 "modifier": {"set_hop": {"route": "'in_pack'"}}},
{"from": "./talky", "to": "<log or drain>",
 "condition": "has(hop.route) && hop.route == 'pack_ack'"}
```

This pair delivers but books nothing: affinity counts a pack as delivered only when the door
edge also promotes `pack_sub` and `pack_hash` into context and the receipt comes back into
affinity's `in_pack_ack` (GH #877) -- the builder's corridor draws both (`templates/affinity/README.md`
§ Wiring `out_push`); a receipt into a log or drain leaves affinity sending the pack again on its
retry schedule.

The source is the affinity **hive** path and not `<...>/affinity/push`: affinity's
`params.ports` is empty too, so the hive path is its only endpoint and an edge reaching
into `./push` is refused by the same rule that protects `./brain` here.

**Drawing that first edge is a formal act.** It is a mutation like any other -- through
`tools/build-apply`, the operator, `submit`, the gate and the broker -- and the gate recognises
it by its form: an `add_edges` entry whose `modifier.set_hop.route` is `'in_pack'` opens
a door into somebody's prompt, so the gate checks that the door is the requester's **own**
(the target is the requester's hive, the source is an `affinity`) and the broker answers
the separate question of whether this identity may subscribe at all, under the capability
`affinity.subscribe`. Which side checks what is the contract between the two templates:
a policy row cannot compare two fields of one request against each other, so the FORM
cannot live there, and a capability that could be granted for "any `in_pack` edge" would
let one agent open a door into another agent's prompt.

#### The sentence a subscribing agent's instructions have to contain

The composite ships no persona and no instructions -- since `6.0.0` no brain seed at all
(GH #889). So the brief that makes an agent subscribe belongs to the **instance**, verbatim,
beside the memory sentence above:

> Your identity is not written here. It is a record your member keeps, and it reaches
> this prompt as `system.identity` only once you have subscribed to it. Subscribe once,
> at first boot, and never again: one mutation drawing the push edge from the record into
> your own `in_pack` lane, then one `subscribe` naming yourself. If you have no tool that
> submits a mutation, you cannot subscribe and this paragraph is not about you.

The last sentence is not padding. A talky is instantiated in trees that wire no operator
stack at all, and an instruction that told such a model to do something it has no lane for
would buy a tool call into a void once per boot, forever.

**The order is edge first, row second**, and it is chosen so that the half-finished state
is the harmless one: an edge with no active subscription behind it carries nothing, because
`affinity`'s push selects on `status = 'active'` and never sees the subscriber. A row with
no edge behind it is the opposite -- accepted, written and silently undeliverable, which is
the failure [#289](https://github.com/mmeyerlein/meclaw/issues/289) named and could not
refuse. Nobody mints a token for either half: `hop.subscriber` carries the subscription
row's own `cell_path`, so the subscriber's address **is** the token and both halves can
name it before either has run.

### The model door (`in_model`, GH #855)

**A model package reaches the brain through `in_model` and nothing else.** The seal that
keeps `./brain` out of reach (`hive_port_boundary`) keeps the colony's own model registry out
too, and until 5.4.0 that was complete: `llm-registry` could resolve a package for this
brain and had no edge to send it along. `in_model` is the one door for it, and it is drawn
from `.` straight to `./brain`:

```json
{"from": ".", "to": "./brain", "condition": "has(hop.route) && hop.route == 'in_model'"}
```

Since `6.0.0` a second edge on the same lane reaches `./curator` when `hop.subscriber` ends on
`/curator/summarizer` (GH #889).

**Past the collector, on purpose.** What travels here is a params-only body --
`{"system": {}, "params": {"model": ..., "model_prompt": ..., "$reset": [...]}}`, an empty
`system` slot and no `messages` -- which the `llm` cell merges into its live params, persists in its own `cell.db`
and answers with nothing (`docs/cell-types.md` § `llm`). It is not a turn: the collector
would have nothing to assemble, nothing to stamp and nothing to wait for, and a lane
through it would be a round with no answer. So the door skips it, the brain stays silent,
and there is no receipt and no drain to pair.

**A conversation cannot change the model it talks to.** The brain takes package keys from a
params-only message only; a `params` slot riding beside turns is ignored with a stderr line
(GH #853). So the door is the whole of the way in, and the edge onto it is drawn once, by
whoever grows the generation -- in `meclaw-os` the builder's `grow_level assistant`, from the
registry's `update` lane, restamped `in_model` and addressed by `hop.subscriber` (the brain's
cell path). `templates/llm-registry/README.md` has the precedence, the package and the ops.

**The brain says what it needs, in prose** (since 5.4.1, [#858](https://github.com/mmeyerlein/meclaw/issues/858)).
`./brain` carries `params.requirement`: a voice that answers a person turn by turn and must start
within seconds, reads a context of some thousands to some tens of thousands of tokens, calls
tools reliably, hands the deep work to a reasoning core and runs on every turn, so the price per
call stays low -- and no model name. A registry translates it against its catalogue once per
change and keeps the result; the builder's `grow_level assistant` announces it with the brain.
The param is immutable and inert without a registry: the brain runs its start value.

**A refused push goes back** (since 5.4.2, [#863](https://github.com/mmeyerlein/meclaw/issues/863)). A push the brain refuses -- a `base_url` outside its
`base_url_allow`, a timeout its backstop does not clear -- is no conversation's error, and before 5.4.2 it reached `./errors` as one. The refusal of a push
addressed to the cell itself carries two header keys of its own, `hop.refused_subscriber` (the
cell's path) and `hop.refused_model` (the model the push named); every other out-edge of the
cell excludes it, and one way back per cell leaves the hive with it as `model_refused`:

```json
{"from": "./brain", "to": ".", "condition": "has(hop.refused_subscriber)",
 "modifier": {"set_hop": {"route": "'model_refused'"}, "delete_context": ["tool_answerer"]}}
```

In `meclaw-os` the builder draws the way back beside the push edge (`grow_level`, one edge from
this composite to the container), and the shell carries it on to its registry's `in_refused`
lane, where `show` names the refusal until the next push or a `reset`
(`templates/llm-registry/README.md` § A refused push). Without that edge the refusal dead-letters
`no_route`, loudly. A refusal of anything else -- an operator's push without an address, a push
addressed to another cell -- keeps the shape it had and the edge it always took: the forward that
caused the second is the defect.

### The menu is asked for, not typed (`schemas` / `in_menu`, GH #464)

Until 4.5.0 a talky's tool declarations were a list somebody had written into its brain's
`system.tools`, or into the collector's `tool_menu`. Adding a tool to a colony meant editing
that list in every agent that might use it, and no agent could offer a model anything nobody
had typed.

**What the composite owns is the DECLARATION.** `./collector`'s `params.tools` names the
tools this agent uses -- shipped as `["web_search", "web_fetch"]` plus the three `history_*`
names its own curator answers, `["*"]` for everything a tools hive has -- and the schemas
behind those names are asked for:

```json
{"add_nodes": [{"name": "scribe", "template": "talky@9.0.3",
                "override_params": {"collector/assemble": {"tools": ["web_search", "bash"]}}}]}
```

**The lane pair, and it is a pair.** `schemas` leaves the composite with `{"tools": [...]}`
as its whole body; `in_menu` brings `schemas[]` and the names the hive did not have back.
Drawn against a `tools` hive standing beside this one, that is two edges and never one --
the same shape as the tool lanes, and refused half-drawn by that hive's own
`params.required_drains`:

```json
[
  { "from": "./talky", "to": "./tools",
    "condition": "has(hop.route) && hop.route == 'schemas'",
    "modifier": { "set_hop": { "route": "'in_schemas'" } } },
  { "from": "./tools", "to": "./talky",
    "condition": "has(hop.route) && hop.route == 'tool_schemas'",
    "modifier": { "set_hop": { "route": "'in_menu'" } } }
]
```

**What arrives is durable, and that is why it has a lane of its own.** The collector wraps
each declaration in the provider envelope -- the hive answers provider-neutral on purpose,
because a hive that wrapped would have to be told which provider its caller talks to -- and
hands the result on `menu` to `./curator`, which writes it into `./brain` as `system.tools`
with the next call (since 6.0.0, GH #889). An `llm` cell
upserts `system.*` per slot path into its own `cell.db`, so the menu costs **one write per
change and nothing per turn**. It is the same door `in_pack` uses, and it
is durable for the same reason.

**The ask is not a birth, and since `5.0.0` it is not a tick either.** The substrate hands a
cell no message at spawn, so nothing can ask at boot by itself: what asks is the MUTATION
RECEIPT. This composite declares `mutation_committed` at its own rim -- the lane keeps ONE
name from the mutation door down to the collector, which is what lets every level in between
declare it and be a mandatory hop for it -- and carries it inwards with one edge of its own,
`. -> ./collector`. The boot receipt is the first one,
so an agent has its menu before its first turn, and a tool ADDED to the hive later reaches this
agent with the receipt of the very mutation that added it. Until `5.0.0` a `timer` inside the
collector (`./collector/menu-clock`, `MENU_CRON`) did it every five minutes
([#553](https://github.com/mmeyerlein/meclaw/issues/553)).

**A name nobody has is named.** It comes back in `hop.menu_unknown` and as a warn line in
`log.jsonl`; a declaration pointing at nothing is a defect in this agent's own template, and
the value of declaring is that it is visible. The typed `tool_menu` override left the
collector with `6.0.0` (GH #889).

**Since `3.4.0` the collector MERGES the answers of several answerers**
([#529](https://github.com/mmeyerlein/meclaw/issues/529)). One tick asks every answerer
the tree wires at once, and each reply says who sent it in `context.tool_answerer` -- the
mirror of the `context.tool_caller` the request already carries. The collector keeps each
answerer's last submenu as one row of its own store, keyed by that name, and on every reply
writes the UNION of the rows, with `$replace`. Before the
merge one answer *was* the menu, which is right while exactly one thing answers and is the
whole defect the moment two do: the second reply would not join the first, it would delete
it, and the two would take the menu away from each other on every tick forever. **A reply
with no `tool_answerer` counts as the default answerer**, so a tree wired the old way
behaves exactly as it did.

`hop.menu_unknown` moved with it: it is computed against the MERGED menu, so a name one
answerer has nothing under is not a finding when another answerer delivers it.

**Outside itself this composite still asks exactly one answerer, and that is deliberate.** Standalone, a
talky has a tools hive beside it and nothing else that could serve a tool name, so its
shipped declaration is its two search tools -- plus the three `history_*` names its own
curator answers inside, where no parent can reach (GH #893). The declared list grows **one level up**: in
[`../assistant/README.md`](../assistant/README.md) the level adds `consult_cogny` to it and
draws the `schemas` / `in_menu` pair a second time, out to the reasoning core -- because
`consult_cogny` is not a tool of any hive, it is an errand that LEVEL routes, so only the
side that answers it can declare it. That is the level's decision for the same reason the
model is (GH #516), and neither the list nor the second pair belongs in this template.

The full account of the mechanism lives in
[`templates/collector/README.md`](../collector/README.md) § *The menu is asked for*, and the
answering side in [`templates/tools/README.md`](../tools/README.md) § *Asking for the
declarations*.

### The sections this agent offers its own model (`./schemas`, GH #783)

A tool declaration and a sidecar section are two answers to the same question -- what does
this agent get to ask its model for -- and since GH #606 the collector merges both halves
off the same lane. So the sections this composite asks for are declared the way a tool is:
by a cell, beside the agent that consumes them. `./schemas` is that cell, and it declares
**no tool at all** -- the tools of a talky are the parent's, and what this cell has to say
is the other half of the question.

**Three sections, all optional**, and they exist for the occasion on which this agent is
not the one speaking. On a duplex voice call a voice model talks to the caller on its own
timeline and this agent ADVISES it, so what leaves the brain is not a reply:

| section | what it is | how it is consumed |
|---|---|---|
| `fact` | what the caller should HEAR next, as one or two plain sentences | the voice model paraphrases it aloud |
| `context` | what the voice model should KNOW silently -- recall, profile, application state | never spoken on its own |
| `correction` | a rule for the REST of the call: a guardrail, a redirect | it changes the model's behaviour until the call ends |

**Outside that mode the three stay empty, and the offers say so themselves.** Every one of
the instructions carries `in advise mode only`; the mode itself is a slot of
`system.instructions` and the model reads both. A section is offered ONCE, at composition
time, and the same block contract stands in the brain for every turn the agent takes --
switching one on and off per turn would need a second mechanism nothing in the block could
read, and a section marked required while it is empty on most turns is a contract a model
learns to break. `correction` is the one to spend sparingly: nothing on the model's
timeline expires one.

**It rides the `in_menu` fan, and it answers as an answerer of its own.** The composite's
door edge for that lane reaches `./schemas` beside `./collector`, and the edge back stamps
`context.tool_answerer` with `talky`: without a name of its own this cell and the tools
hive would delete each other's row from the collector's menu table on every tick, which is
the defect GH #529 was built for. It follows that the offer travels on an ANSWER -- a tree
that wires no menu answerer at all asks nothing, hears nothing, and its brain carries the
block contract it carried before.

### The advisor lanes (GH #28, R-CG-3)

An agent core (`cogny`) is a **sibling hive** of the talkies, not a cell inside one: one
core, N channel voices. It is reached like a tool and answers like an event, so the
connection is two edges plus one knob.

```json
"override_params": {"talky/dispatcher": {"handoff_tools": ["consult_cogny"]}}
```

A consult is a **handoff**, not merely async: the advisor's answer comes back as its own
turn on `in_advice`, so the round the call leaves behind is over even when the model sent
no sentence beside it. Naming a tool in the handoff list declares it async as well -- the
dispatcher unions the two ([#372](https://github.com/mmeyerlein/meclaw/issues/372)).

```json
{"from": "./talky", "to": "/front/cogny",
 "condition": "has(hop.tool_name) && hop.tool_name == 'consult_cogny'",
 "modifier": {"set_hop": {"route": "'in_turn'"},
              "set_context": {"consult_id": "hop.consult_id", "col_phase": "''"},
              "restore_ttl": true}},
{"from": "/front/cogny", "to": "./talky",
 "condition": "has(hop.route) && hop.route == 'answer'",
 "modifier": {"set_hop": {"route": "'in_advice'"},
              "set_context": {"col_phase": "''"},
              "restore_ttl": true}}
```

Four things in that pair are load-bearing:

- **`col_phase` must be cleared.** Both messages leave *another* collector's chain and
  carry whatever step that chain was in. A collector's `in_turn` / `in_advice` refuses a
  message that arrives mid-assembly, so the port edge resets the key. Everything else in
  the context rides along on purpose -- `session_id` above all, which is what keeps one
  consultation inside the channel's own session.
- **`consult_id` becomes context**, because the hop is single-hop and the correlation has
  to survive the core's whole chain and come home with the answer.
- **`restore_ttl` on both**, with the condition they already carry: an errand is a fresh
  journey, not the tail of the turn that started it.
- **The errand arrives as a `tool_call` turn.** Its text is the raw arguments the model
  wrote, and the core's collector files that as the turn: the talky IS the core's user.

What the parent does *not* wire: nothing else. The turn ends with the interim answer the
dispatcher already sent to the channel, and the returning advice starts a fresh talky
round that verbalises it in the channel's own voice. A parent that lets the core ask back
draws one pair more, as the shipped `assistant` does since
[#894](https://github.com/mmeyerlein/meclaw/issues/894): the core's `ask` lane onto this
talky's `in_advice`, and this talky's `reply_to_consult` call -- a handoff beside
`consult_cogny` -- onto the core's `in_turn` (`templates/assistant/README.md` § The
consult edges).

**The duration estimate (GH #123, observe-only).** Put the hints in the brain's own
instructions and let the model fill `arguments.eta` in the same call it already makes:

```
consult_cogny(question, context, eta): eta is a coarse guess at how long the
answer will take -- "about ten seconds" for a short one, "half a minute" for
real reasoning, "a minute or more" once a web search is involved. Say what you
are doing in the same reply; that sentence reaches the user immediately.
```

Those three phrasings are **measured, not chosen** (GH #124). Read out of a running
colony's own message log with [`scripts/trace_latency.py`](../../scripts/trace_latency.py),
the lookup lane sits around ten seconds and the thinking lane spreads much wider, with
its single largest gap being the core model's own turn. The earlier wording -- "seconds"
for a lookup, "a minute" for a search -- was a guess, and it was optimistic in the
direction that costs trust: a user told "seconds" who waits eleven of them has been
misled by the system, not by the model.

Measure your own deployment before you copy these words. The tool needs nothing but the
colony root, costs nothing, and takes a second:

```
scripts/trace_latency.py <colony-root> --lane brain_fast --lane brain --breakdown
```

The estimate still rides out as `hop.consult_eta` and **nothing reads it**. Consuming it
-- routing by expected class rather than by tool name -- is the open half of #124.

**RETRACTED: the second errand name `ask_memory`** (GH #124, cogny 1.1.0 --
retired in [#530](https://github.com/mmeyerlein/meclaw/issues/530)). Up to `4.5.0` the
advisor lane carried TWO errand tools and the core's ingress edge turned the model's
choice between them into `context.consult_class` -- `'consult'` for `consult_cogny`,
`'lookup'` for `ask_memory` -- which is how the core picked its fast brain. **That edge is
gone, that name is gone, and this is a retraction and not a rewording:** an instance whose
charter still offers `ask_memory` offers a tool no edge carries, and the call is delivered
nowhere.

Why it had to go rather than be renamed: the lookup class assumed the core could answer a
memory question, and at the time it was drawn **the core had no memory leg at all** --
`cogny` ships `memory_tier` empty, so nothing assembled a bundle for a turn of the core,
and an `ask_memory` errand reached a brain that answered a question about memory without
one. The surface HAS one, one hop away: its curator asks the ambient recall when a round opens, and
since `5.0.0` the deliberate `memory_recall` call reaches the member's own memory hive,
which declares the tool and answers it -- one hop out of this composite and back.

**And the boundary outlives that reason.** Even where a tree wires the core a memory leg
of its own, a lookup routed through the core is a whole extra TURN -- the errand leaves,
the round it left behind ends, and the answer comes home later to be said again in the
surface's voice -- against one tool call answered inside the round the person is waiting
in. The class boundary is that difference, not the question's subject matter.

**The one errand, and the memory question that is not one.** So the boundary is no longer
a name the model picks between two errands; it is the line between two MECHANISMS, and
only one of them leaves this composite:

| the question | who answers it | how it comes back |
|---|---|---|
| a fast memory question -- one lookup, a flat tier, a second or two | **the member's memory**, through the `memory_recall` tool it declares and answers (GH #78 / GH #552) | inside the same round, as a tool result |
| synthesis, a time series, anything multi-step or research-shaped | **the core**, through `consult_cogny` | as its own later turn on `in_advice` |

**The errand takes `question` AND `context`, both required, and the asking side filters
NOTHING.** It does not drop what it believes it has already sent. The answering side
curates -- it is the side that knows what its own window holds -- and a filter on the
asking side would be a second curator working with less information, which is the shape
that loses the one paragraph the answer needed.

**`session_id` travels as persistent context and MUST NOT be promoted on the edge.** The
keeper stamped it on the context at the start of the turn, `context` is persistent while
`hop` is single-hop ([#521](https://github.com/mmeyerlein/meclaw/issues/521)), and nothing
between there and the core deletes it -- so it is already on the errand. Writing
`"session_id": "hop.session_id"` into the edge modifier does not merely repeat it: a
dispatcher's tool emission carries no `hop.session_id`, the modifier FAILS, and **a failed
modifier skips the edge** -- which silently kills every consult the agent ever makes.

**The charter paragraph, to copy.** This is the level's own promise about the errand, not
talky's, so it belongs in the instance's `instructions.reply` slot. Copy it as it stands
and change only the tool names your tree actually wires:

```text
You have a reasoning core beside you. Ask it with consult_cogny(question,
context) -- both arguments are required. `question` is what you want answered.
`context` is what the core needs in order to answer it: who is asking, what was
already said, what you already know. Do not leave anything out because you think
you sent it before -- you did not, and the core cannot ask.

The answer does not come back inside this reply. It arrives later, as its own
turn, and you will say it then in your own voice. So say in THIS reply what you
are doing and roughly how long it will take.

Do NOT use consult_cogny for a plain memory question. "What is my mother's
name", "what did we decide about the invoice", "what do we know about X" -- ask
memory_recall yourself; it answers in this same round, in about a second, out of
your own memory. Send consult_cogny the questions that need thinking: a
synthesis, a comparison over time, anything that takes several steps or has to
be looked up outside.
```

Everything the core does with the errand -- what it assembles, which brain it runs and how
the answer leaves -- is in [`../cogny/README.md`](../cogny/README.md).

### The sidecar (inline extraction)

The lanes above ASK the memory. This one is WRITTEN TO, and it is the only lane on
which the brain does two jobs in one call: it answers, and in the same response it emits
what the turn carried for somebody else -- the durable memory first, and since GH #605
any other section a receiver has offered. That saves a second inference over the whole window
-- but the reason to do it is freshness, not tokens: a fact extracted at night cannot
answer a question asked this afternoon.

What a `memory` section carries is the memory hive's contract (`memory-hive/inline-contract.md`),
not this template's: a fact names subject, predicate, claim, quote, `fact_kind`, `valid_from` and
`source`, optionally `stance`/`via` and, since [#1456](https://github.com/mmeyerlein/meclaw/issues/1456),
the closed class `wellbeing: true` for a fact that says how the person is doing right now -- the
key `assistant/followup` reads (since [#1479](https://github.com/mmeyerlein/meclaw/issues/1479); the
curator kept a wellbeing line before), set by the model, never inferred from a predicate.

**This used to be a TOOL, and that instruction is retracted rather than reworded**
(owner ruling 2026-08-24 on [#373](https://github.com/mmeyerlein/meclaw/issues/373),
built in [#379](https://github.com/mmeyerlein/meclaw/issues/379)). The block asked the
model to `call remember` after its answer; measured across seven model families, the best
case carried the call on 44 % of turns and most were far below that -- and a completion
that mixed a sentence with an asynchronous call stranded its own round
([#378](https://github.com/mmeyerlein/meclaw/issues/378), still open as a substrate item).
The same rules delivered as a fenced block INSIDE the answer were adopted on 12 of 12
turns by every one of five models, with zero malformed blocks. So since `talky@4.1.0` the
model writes the annotation into its own text, and a cell takes it back out again.

**The splitter, in one line.** `./splitter` sits between `./brain` and `./dispatcher` on
the answer path. A completion whose text carries a ```` ```sidecar ```` block leaves it as
the answer with the block cut out, on to the dispatcher exactly as before, plus **ONE
MESSAGE PER SECTION** on lane `sidecar`, out of the composite -- the curator's own sections
(`window`, `gap`) stay with the curator, and `memory` leaves through it unchanged
([#892](https://github.com/mmeyerlein/meclaw/issues/892)). Everything else passes
untouched -- a round with tool calls belongs to the dispatcher whole, and **without a
block contract in the brain's instructions the splitter is a pure pass-through** -- with
one exception since [#894](https://github.com/mmeyerlein/meclaw/issues/894): the curator's
short block ids -- `[#<12 hex>]`, the bare `#<12 hex>` a history tool answers with (up to the
sixteen digits of an ambiguous id's `candidates`), the full sixty-four-digit block id of a
`history_read` answer, and the window's forms of a released, shortened or expired block; a
free-standing run counts only with a letter a-f in it, so a step number, a colour or an order
number stays; since [#1345](https://github.com/mmeyerlein/meclaw/issues/1345) also a twelve-to-sixteen digit run with a letter a-f alone in
square brackets behind at most one marker character -- the footnote mark `[^<12 hex>]` a model
writes for a quoted id -- and a footnote definition line for one, as a whole line, while `[^1]`
and a link text stay -- come out of the prose of every text turn and out of every
string of a section that leaves the composite (a duplex voice speaks `fact`, `context` and
`correction` aloud), because every answer the brain writes reaches its channel through this
cell and an internal id never leaves the colony. The sections routed to the curator keep
theirs -- the splitter knows no section, so the composite names them in its knob
`id_sections` (`["window", "gap", "memory"]`, held to the `./splitter -> ./curator` edge by a
lock) -- and so do the block as written and a tool call's arguments; text without an id
leaves byte for byte. The digest of a round capped at `max_iter` does not come through here:
the collector writes it and takes the ids out itself.

**The block rides beside the answer, not in it** (`5.4.3`,
[#871](https://github.com/mmeyerlein/meclaw/issues/871)). The answer half carries the cut
block as its own body slot, `sidecar_raw`: the block exactly as the model wrote it, fence
included, and only when it was readable -- a malformed block is cut and dropped. The
dispatcher passes the slot on with the answer (since dispatcher 1.2.2), and the collector kept
it beside the answer and showed it with that answer in every later window
(collector 4.4.1, "An earlier answer keeps its block"); since `6.0.0` `./curator` does, within
a tenth of the window (GH #889; the knob `sidecar_max_chars` is gone since GH #1085). Before, the window held each
earlier answer without its block, and a model that saw its own answers without one stopped
writing it: measured on a running colony's turns, 38 % of the turns with an earlier answer
in view carried the block, and 98 % once the window showed it. No channel ever receives the
slot: the `answer` leaving the collector carries `messages` only. The splitter's contract
moves to 1.0.3.

**A sentence beside a tool call shows a block too** (`5.4.3`,
[#871](https://github.com/mmeyerlein/meclaw/issues/871)). The text a model writes next to a
consult call leaves through the dispatcher's interim path and stands in the window when the
consult comes back -- often as the only earlier answer there. The round itself still passes
untouched, so that sentence used to stand bare, and on a consult's return the replayed model
wrote the block in 9 of 20 answers. Now a round whose text carries no block leaves with the
knob `nothing_block` -- the memory contract's own form of a turn that carried nothing, one
JSON object -- fenced as ```` ```sidecar ```` on `sidecar_raw`: 14 of 20 in the same
replay. It is shown to the model only; no section lane and no channel receives it, because
nobody annotated that turn. A block the model did write beside the call stays in the text
where it wrote it, and none is laid over it. Empty, the knob shows nothing, as before.
Since `6.6.8` ([#1036](https://github.com/mmeyerlein/meclaw/issues/1036)) the splitter (its contract 1.0.4) also cuts the block out
of the sentence beside a tool call, which leaves as an interim answer for every channel and app
of the turn, and hands a readable block on beside the round as `sidecar_raw`; the round's calls
and the order of its turns stay as they came. No lane moved, so it is the third digit.
Since `6.7.0` ([#1079](https://github.com/mmeyerlein/meclaw/issues/1079)) the splitter takes the knob
`sidecar_verify` (default `{}`, byte-identical output): a section it names leaves through
`./curator`, which checks its quoted fields word for word against the turns of
the round, plus their recall or the answer, and an item that fails leaves on `error` with
`error_source: sidecar_verify` and its `reject_reason`, never with the quoted text. A new knob, so
it is the second digit.

**Quotes are checked word for word** (`sidecar_verify`,
[#1079](https://github.com/mmeyerlein/meclaw/issues/1079)). A section leaves this composite as
`{route, section, turn_id}` with an empty `messages`, so the words of the turn it annotates
never leave it -- and a receiver that wants to know whether a quoted field is what the person
said cannot look them up. The check therefore runs here, where the words are. The splitter's
knob `sidecar_verify` names, per section, the fields to check and their source:
`{"<section>": {"<field>": "turn" | "turn+recall" | "answer" | "source", "mode": "drop" |
"mark", "items": "<array field>"}}`. `turn` is the turns this round answers -- the person's and
a peer's, each on its own; `turn+recall` adds the memory bundle of the round; `answer` is the
answer as its reader gets it; `source` ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225))
is the rows of the source the item names in its own `source` field: `person` (the person's
rows of the round and of the person's episode the round answers, so an advice, a delegation or
a round an app or a timer started still checks a quote of the person), `peer:<ref>` (that
participant's rows), or `agent:<name>` -- `self` for the model's own answer, `cogny` for the
reasoning core's advice, `voice` for a delegation, `app:<id>` and `timer:<id>` for the rows
their frames `[app <id>]` and `[timer <id>]` mark. The `memory` section asks every fact and its
topic for that field (the offer of the memory hive), and the memory hive files a fact under
exactly the source it names. An item with no source is refused as `source_missing`, one with a
form the check does not know as `source_unknown`, a quote not in the rows of the named source
as `quote_not_in_source` -- never moved to another source. The splitter stamps the section's
rule on `hop.sidecar_verify` (and, for an `answer` or `source` field, hands the answer text
along as `verify_answer`), the
`./splitter -> ./curator` edge takes every stamped section, and `./curator` checks a section its
`sections` registers (GH #1473; a stamped section nobody registered is dropped and named, the
talky registers `memory`) -- each item of the section's array (`items`, else its first list): both sides casefolded, NFC, curly quotes and
dashes folded, whitespace collapsed, punctuation at the edges stripped, then the quote has to
stand in one source at word boundaries -- under three words only as a whole source, and no fuzzy
match counts. A passing item gains `"verified": [<fields>]`; a failing one is dropped, or with
`"mode": "mark"` kept with `"failed": [{"field", "reason"}]` -- the memory hive files such a fact
nowhere and receipts it as `verify_failed`. The section leaves on its registered lane
(`sidecar` for `memory`) as before, without the rule and the answer text, even when no item survived -- "annotated,
nothing proven" is not "not annotated". Every failed item leaves as one report on `error`
(`hop.error_source` `sidecar_verify`, `hop.reject_reason` `quote_missing`,
`quote_not_in_source`, `source_missing`, `source_unknown` or `store_error`, `hop.section`, `hop.field`, `hop.session_id`, `hop.turn_id`,
`hop.episode_turn_id`) and never with the item's words: a class is all a count needs. The
answer path does not wait for any of it -- the check runs on the section, beside the answer.
`verified` and `failed` are the check's stamp and nobody else's: once the knob is set, the
splitter takes a model's own `verified`/`failed` off every section payload and off the objects of
its arrays, named by the knob or not, so a reader that trusts the stamp never trusts the model.
The knob ships one rule ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)):
`{"memory": {"items": "facts", "quote": "source"}}` -- every fact of the `memory` section is
checked at the source it names, because this composite is where the attribution is made; a
tree that sets the knob replaces the rule, and `{}` switches the check off. Empty, the knob
stamps nothing, strips nothing, and every section goes the way it went before.

**The sent answer reaches its declared checker** (`answer_check`,
[#1255](https://github.com/mmeyerlein/meclaw/issues/1255)). A checker of what an answer claims
-- a conscience reading the section `claims` -- was fed by the model's block alone, and a model
at low reasoning effort writes none: in a running member 12 of 67 spoken turns were unfaithful,
8 of them free answers with no claim beside them, and the checker saw none of the 8. So the
splitter hands the answer on itself. Its knob `answer_check` (an array or one comma-separated
string, default `[]`) names the sections whose checker may read the answer; for each, on every
answer (`stop` and `length`), ONE message leaves the composite on the lane `answer_check`: hop
`{route, section, turn_id, section_written}`, body `{"messages": [], "section": "<name>",
"verify_answer": "<the answer>"}` -- the answer as its reader got it, the block cut and the short
ids out. It comes whether the model wrote the section, wrote it empty or left it out:
`section_written` is `"1"` when the section also left on `sidecar` from the same answer (and so
reaches its reader on its own way, through `./curator` when `sidecar_verify` names it, possibly
after this message), and `"0"` when it did not -- no block, an unreadable one, a block without
the section, or a section with nothing a section can carry. The message is the last of its split,
after the answer half and the sections, so the answer path never waits for it; a tool round and
an answer with no text send none. Only the lane carries the text out: no section on `sidecar`
does, and a section the knob does not name gets no message. A member binds its checker with two
lines -- `override_params` on `splitter.params.answer_check` and an edge from this composite's
path on `hop.route == 'answer_check' && hop.section == '<name>'` to the checker; set without that
edge, every answer dead-letters one message. Inside an [`assistant`](../assistant/README.md) the
override path is `talky/splitter` (and `talky-chat/splitter`) and the edge starts at the
assistant's path: its rim carries the lane on from both surfaces. Empty, nothing travels and the splitter's output is
byte for byte the output without the knob.

**The check carries the words it answered** (`answer_check_sources`,
[#1306](https://github.com/mmeyerlein/meclaw/issues/1306)). The answer alone gives a checker
nothing to check it against: not a word of the person and not the recall the model read. Those
words stand on `./curator`'s wall, where `sidecar_verify` `turn+recall` reads them. The
splitter's knob `answer_check_sources` (default `""`, or `turn+recall`) stamps its value on
every `answer_check` as `hop.answer_check_sources`; such a check goes `./splitter -> ./curator`
on `in_answer_check` instead of out of the rim, and `./curator` hands it on on `answer_check`
with two more body slots: `verify_turn`, the words of the turn's participants (its `user` and
`peer` rows, in the order the round wrote them, one per line), and `verify_recall`, the recall
answers that stood in the window of this answer as `[{ref, text}]` (a gap's find the push handed in as a `memory_recall`
pair counts like any recall) -- `ref` the short block id `#<12 hex>` the model's window shows the
block under, colony-internal like every short id, `text` the answer, never its question. The
words are the turn's own rows; the recall is what the model saw: the round's recall rows the
window plan shows (over its cover, or kept), an earlier turn's included while it stands in the
window, nothing that reached the wall after the answer (the result of the tool round whose
interim answer is checked, the next turn's recall). Both go through the same audience gate as every read of the wall: another round's rows
never stand in it, and a turn the wall holds nothing of gives `""` and `[]`. A read that failed leaves the check with
`hop.sources_error` `store_error` and neither slot -- never an empty source that reads like
silence. No section on `sidecar` carries either slot. Inside an `assistant` the override path is
`talky/splitter` (and `talky-chat/splitter`) as for `answer_check`; the lane and the member's
edge stay the same. Empty, or a value the knob does not know (said on stderr), nothing is
stamped and the output is byte for byte the output without the knob.

**One fence, sections, and a cell that knows none of them**
([#604](https://github.com/mmeyerlein/meclaw/issues/604), built in
[#605](https://github.com/mmeyerlein/meclaw/issues/605)). The block carries ONE JSON
object and one top-level key per section. The splitter reads the object, and for every
top-level key it emits a message on route `sidecar` with `hop.section` set to that key and
the body `{"messages": [], "section": "<key>", "payload": <the section object>}`. It looks
no section up, validates none against a schema and routes none anywhere: **the edges
downstream distribute on `hop.section`**, so a section this composite has never heard of
travels without a line of code changing here.

**A section names the episode of its turn** (`6.4.1`,
[#941](https://github.com/mmeyerlein/meclaw/issues/941)). Every section carries
`context.session_id` and `context.episode_turn_id`: the id the person's episode of that
turn has in the memory, `<session_id>#<tag>-<index>`, exactly as `turn_write` hands it on.
`./curator` names it on the model call and the `./curator -> ./brain` edge promotes it: the
person's row the call wrote, else the person's latest episode of that round in the session,
so the answer after a tool round or a consult's advice names the turn it answers -- the
latest of the round, so where turns overlap or several people speak in one round, that answer
names the latest person's episode of the round; a session without a person's turn carries it
empty. A consulted `cogny` writes no episodes (`turn_write: "0"`) and stamps no id of its own:
its sections carry the value of the turn that consulted it.
`context.turn_id` is the round's uuid and names no episode. A reader that marks the episode
(the memory hive's `in_affect`, `session_id` + `turn_id`) takes both off the section and
builds nothing itself.

**A section body is an object or a sentence** (`5.2.1`,
[#799](https://github.com/mmeyerlein/meclaw/issues/799)). The two halves of the block
contract asked a model for two different things: the section heading is rendered out of the
schema whoever offered it wrote, and every section `./schemas` offers is a
`{"type": "string"}` -- so `{"fact": "Der Termin ist Dienstag."}` is what a model writing
from the heading produces, and until `5.2.1` that section was dropped. It is the second way
into the silence [#797](https://github.com/mmeyerlein/meclaw/issues/797) closed at the other
end of the same seam: the caller hears a holding sentence and then nothing. So a bare,
non-empty string is a section body now. It travels **wrapped** -- `{"payload": "<string>"}`
-- and not repaired: the wrapper is the body slot the lane declares, and the string inside it
is the one the model wrote, byte for byte. An object still travels exactly as it was written;
**the object form is accepted and no longer advertised.** A top-level key whose value is
neither -- a list, a number, an empty or blank string -- is dropped by name, and
`hop.sidecar_dropped` on the answer half lists them, comma-separated. The blank string is
refused HERE because the receiver refuses it THERE: a section with no words ends as a named
refusal at the far end, not as an advice. Since [#1598](https://github.com/mmeyerlein/meclaw/issues/1598)
the same holds for an OBJECT with no words in it -- `{}`, or one whose every field is null
or a blank string: it is dropped by name too (a list, even an empty one, is a statement and leaves), so an empty section never reaches a lane nobody listens on.

**The legacy fence still reads.** A ```` ```memory ```` block is the single-section form
this cell shipped first, and it becomes the section `memory` with the whole block as its
payload. So does a bare ```` ```json ```` fence or a naked trailing object carrying the
memory payload -- the tolerance the harness grades with. Since `5.4.3` a naked object in the
section form, `{"memory": {...}}`, is read as that section and cut whole: the scan used to
stop at the inner object, flag it malformed and leave `{"memory":` in the answer a reader
saw ([#871](https://github.com/mmeyerlein/meclaw/issues/871), the leak class of
[#534](https://github.com/mmeyerlein/meclaw/issues/534)). Until `talky@5.1.0` the port was
called `extraction` and carried exactly one thing, the raw block as the text of a single
turn; a parent still wired on `hop.route == 'extraction'` writes nothing.

**A block it cannot read leaves the answer too, and that is a retraction**
([#534](https://github.com/mmeyerlein/meclaw/issues/534)). Until then an unreadable block
was left INSIDE the answer and only flagged: half-cutting a block nobody can read, the
reasoning went, corrupts the answer for the sake of a write that cannot happen anyway. It
was measured wrong in a running colony -- a model that had annotated the turn before it
correctly dropped one closing brace, and the raw JSON travelled through the dispatcher and
out to the chat window. There is no half cut to fear: the parser has already located the
span, and the prose either side of it is the same prose whether or not the JSON in the
middle parses. So **`found` decides the cut and READABLE decides the lane** -- an unreadable
block comes out of the answer, `hop.sidecar == "malformed"` records that one was seen, and
NOTHING goes out on `sidecar`, because a block nobody can read is not an annotation
and repairing it would hand the store this cell's invention instead of the model's. An
opener with no closer is cut the same way, to the end of the text: cutting only the JSON
would leave the bare fence line standing, which is the same leak one character smaller. Which is why the prompt is
delivered by this composite and not by whoever writes an identity: `./collector` carries
the shipped block and writes it into the brain on every assembly (#525). Its own
`description` carries the rest; the grammar it cuts with is the one the harness measured
the wording with.

**It is the write path, not a write leg beside one.** Per-turn extraction
([#298](https://github.com/mmeyerlein/meclaw/issues/298)) removed the batched extractor
that used to read the same turns a second time, so what this tool does not emit, nothing
emits mid-conversation: the night is the reader behind it, and the close pass at the end of
the session is the second one -- that lane lands later in wave 5
([#300](https://github.com/mmeyerlein/meclaw/issues/300)), and until it does a turn nobody
annotated is read by nobody. That is why the annotation is an
**obligation on every turn** rather than an opportunity on the interesting ones -- a turn
nobody annotated is a turn nobody extracts, and the shipped contract block says so in its
first line.

```json
{"from": "./talky", "to": "/front/memory",
 "condition": "has(hop.route) && hop.route == 'sidecar' && has(hop.section) && hop.section == 'memory'",
 "modifier": {"set_hop": {"route": "'in_remember'"}}},
{"from": "/front/memory", "to": "<drain or alarm>",
 "condition": "has(hop.route) && hop.route == 'reject'"}
```

**Two edges, never one.** The first carries the annotation into the memory hive's `in_remember`
lane -- the hive seals its scope the same way this one does, so the address is the hive
and the lane is what the door behind it reads; the door stamps `store_origin` and
`mem_phase` itself, and what the lane does require of the caller (the block's provenance,
#244) is in [`../memory-hive/README.md`](../memory-hive/README.md) § Lanes. The second is
the hive's `reject` egress, and a hive egress nobody drains is an unrouted dead end -- a
block the hive discarded would vanish without a line anywhere, and the memory it was meant
to write would silently never exist.

**The reject goes to the parent's own drain, not back in here.** `./errors` is inside this
composite's seal and is not an address a parent may name (`hive_port_boundary`), and
`./talky` is an address that would take it nowhere: `reject` is not one of the lanes
`params.contract` accepts, so it matches no door edge and dead-letters as `HiveNoRoute`.
Send it wherever the `error` port already goes -- the parent drains one place, which was
the point of that port.

**The annotation costs the turn nothing, and it never was the round's business.** It leaves
on its own lane while the answer travels the dispatcher, so no fan-in expectation is opened
and no idle window is waited out. This is the part the sidecar made simple rather than
merely correct: there is no call to classify, no async list to remember to fill in, and no
completion that carries a sentence beside an asynchronous call -- which was the shape that
stranded rounds ([#378](https://github.com/mmeyerlein/meclaw/issues/378)).

**The session travels by itself, and it is load-bearing.** The seam edge promotes
`hop.session_id` into the context long before the answer exists, so the annotation arrives
at the hive carrying the conversation it was written in. That is what the hive binds the
block to -- the front model names no episode, because an episode id is a uuid the hive
mints and no model has ever seen one. An annotation that reaches the port without a
session in its context is rejected, by design.

#### The retracted tool form (historical)

Everything below this line describes how the lane worked until `talky@4.1.0`. It is kept
because the measurement harness can still run that arm
(`workshop/evals/conversation-guide/run_guide.py --annotation tool`) and because a colony
that has not been rewired yet still looks like this. **Do not wire it into anything new.**
The parent edge was `hop.tool_name == 'remember'` instead of the `sidecar` route above,
and the brain carried a `remember` tool named in `async_tools` (never in
`handoff_tools`: a memory write answers nothing and never comes back, so the
model still owed the turn a sentence, and putting it in the handoff list brought back the
silence [#372](https://github.com/mmeyerlein/meclaw/issues/372) had fixed).

**The schema it carried, for the brain's `system.tools`.** Like every tool schema it is
instance state (`brain/seed/system.jsonl` or a system update), never template:

```json
{"type": "function", "function": {
  "name": "remember",
  "description": "<the contract block -- see below>",
  "parameters": {
    "type": "object",
    "properties": {
      "nothing_new": {"type": "boolean",
                      "description": "true when the turn carried no world state"},
      "facts": {"type": "array", "items": {
        "type": "object",
        "properties": {
          "subject": {"type": "string"},
          "predicate": {"type": "string",
                        "description": "snake_case English key, lower case, no spaces"},
          "claim": {"type": "string"},
          "fact_kind": {"type": "string", "enum": ["world", "experience", "foresight"]},
          "valid_from": {"type": "string"},
          "confidence": {"type": "integer", "minimum": 0, "maximum": 100}},
        "required": ["subject", "predicate", "claim", "fact_kind"]}},
      "topic": {"type": "object",
        "properties": {
          "movement": {"type": "string", "enum": ["start", "continue", "end"]},
          "name": {"type": "string"}},
        "required": ["movement"]}},
    "required": ["facts", "topic"]}}}
```

**Both parts are required, and that is the schema half of the obligation
([#299](https://github.com/mmeyerlein/meclaw/issues/299)).** `facts` is the delta of world
state the turn carried, `topic` is where the conversation stands -- a topic is not a fact
(it has no subject and no predicate), so it gets a part of its own rather than an axis
about the conversation next to the axes about the world. A turn that carried nothing
answers with an empty `facts` list, `movement: "continue"` and `nothing_new: true`; the
hive books that turn as *annotated and empty* instead of leaving it in the queue as one
nobody ever looked at. `nothing_new` is deliberately NOT required: the ingress reads it as
a flag that is either true or absent, and a `false` demanded on every content call would
be a field to get right on the turns where it means nothing. `name` is optional inside
`topic` for the same shape reason -- a `continue` writes no row, so it needs none.

**What is NOT in the schema is the point.** There is no `episode_id`, because the model
cannot know one and an invented id would file the facts against the wrong turn. And there
is no `valid_until`, because a validity a model derives from the range a QUESTION asked
about closes the fact on arrival -- invisible to the as-of leg, visible to keyword and
semantic, which is worse than a duplicate. Both were measured in a running colony. A
field a schema does not offer is a field constrained decoding cannot produce; the hive
enforces the same two rules again at its end, because it does not own the persona.

**The block IS the contract, and this composite DELIVERS it** (#525, reshaped by
[#606](https://github.com/mmeyerlein/meclaw/issues/606)). The authority is
`templates/memory-hive/inline-contract.md`; what puts it in front of a model is
`./collector`, because the knob `sidecar` is switched on in this composite's own
`collector/config.json` (`override_params` on `assemble`; the default is off, and `cogny`
switches it on too since it grew a splitter, GH #892). *That the collector HOLDS the text and writes it on
every assembly is retracted, not quietly reworded*: the text belongs to whoever reads what
it produces, so the memory hive offers it on `sidecar[]` of its `schemas` answer, the
collector merges the offers of everyone it asked the way it already merges a tool menu
(GH #529), and the composed block is written to `system.instructions.sidecar` on the MENU
message — the same durability class as `system.tools`, one write per change instead of one
per turn. Nothing has to be pasted anywhere, and that is the repair: the
instruction used to be *paste the fenced block into the brain's instructions*, nothing
shipped executed it, and a colony ran the splitter, this lane, the hive's ingress and both
required drains for weeks with `episodes` growing and `facts` standing still. A promise of
a TEMPLATE kept inside a person's charter is a promise every hand-written charter drops.

The block is short on purpose: it is carried on every single turn, so its length is paid
for once per call. The file stays the authority -- one drift lock
(`crates/meclaw-cells/tests/misc_3/gh299_the_contract_asks_for_both_parts.rs`) holds the block to
what this lane can actually read, a second
(`crates/meclaw-cells/tests/misc_5/gh525_a_grown_brain_carries_the_extraction_contract.rs`) holds
the collector's copy byte-identical to it -- and a discipline each persona invents for
itself is a discipline nothing can hold to account.

**Order the instructions so the answer is written first.** The block belongs AFTER the
answer, not beside it: a model that produces its structured field before its reasoning
answers from nothing, which is the one robust finding in the format-constraint
literature. The shipped contract says so in its first line -- and since #525 the ordering
is mechanical rather than advisory: an `llm` cell walks the leaves of a `system.*` family
in alphabetical order, so the collector writes the block to `instructions.sidecar`, which
sorts AFTER the charter in `instructions.reply`. That is the whole reason the slot is not
named after its own lane.

**It needs per-turn episodes.** A block is bound to the turn it answered, and that turn
has to BE in the memory when the call arrives. The knob is on by default since GH #298 --
leave it on and wire the `turn_write` lane above (a shipped `member` draws that edge
itself since #527); without that lane the hive has nothing to
bind to, rejects every block,
and the turns wait in the queue for the close pass at the end of the session. That is the
safe direction -- one extraction later is a delay, a fact hung on the wrong turn is a
defect, and only one of the two can be repaired -- and it is also the whole reason wave 9
came first.

## Knobs

Two classes since `collector@1.2.0`. The **env** knobs are `${VAR:-default}` literals that
travel into the instance and bind **late**, at every read, so a `.env` change plus a reboot
moves them without touching a config -- and they move every unit in the colony at once. The
**param** knobs ship with their defaults inside `./collector/assemble/config.json` -- the
hive marker one level up (`./collector/config.json`) carries `ports`, `contract` and
`graph` and no knob at all, so a value written *there* is read by nothing and the instance
comes up unconfigured with no diagnostic anywhere
([#212](https://github.com/mmeyerlein/meclaw/issues/212)) -- and are
retuned per instance with `override_params` on `collector/assemble.params.<name>`, so this
talky can differ from the cogny next to it. That deep key is **not** an edge endpoint and
the port boundary does not apply to it: `override_params` is addressed by the cell's path
inside the template (GH #140), which is how a sealed sub-unit stays tunable at birth while
being unwireable from outside.

**Every knob of this composite is a param now**
-- the collector's since `collector@1.2.0`,
the keeper's since `session-keeper@2.2.0`,
the dispatcher's since `dispatcher@1.2.0`
([#138](https://github.com/mmeyerlein/meclaw/issues/138)).
What stays in `.env` is the model id; the API key lives in the vault (#801). Each row
below names the CELL the knob belongs to, because that is what an
`override_params` entry addresses (GH #140).

| knob | where | default | unit |
|---|---|---|---|
| `idle_ms` | param | `7200000` | session-keeper/close -- silence before a generation may end (2 h) |
| `night_from_utc` | param | `"22:00"` | session-keeper/close -- where the night begins, **in UTC** (summer image of 00:00 CEST; winter `"23:00"`). Since #1229 the night is a watchdog `./close` arms, not a cron of `./night` |
| `night_until_utc` | param | `"04:00"` | session-keeper/close -- where the night ends, exclusive (06:00 CEST; winter `"05:00"`). Equal to `night_from_utc`: no night, nothing is armed |
| `close_limit` | param | `50` | session-keeper/close -- generations one firing may seal |
| `max_iter` | param | `8` | collector -- **the loop bound**; at the cap the seam leaves on `answer` |
| `round_idle_ms` | param | `120000` | collector -- idle window of one tool round |
| `memory_leg` | param | `"1"` | collector -- this composite has the memory leg: every round a turn opens waits for the curator's leg (GH #1658) |
| `memory_tier` | param | `""` | curator/push -- whether the curator asks the memory when a round opens; empty = an empty leg at once (GH #1658) |
| `memory_form` | param | `"readable"` | collector -- `readable` / `json` / `both` |
| `turn_write` | param | `"1"` | curator/writer (the collector's until `6.0.0`, GH #889) -- **on by default** (GH #298): one message per unwritten turn leaves on route `turn_write` after every stored turn and every stored answer. `""` or `"0"` switch it off, and off means nothing said in this session reaches a memory at all |
| `keep_recent`, `compress_at`, `rebuild_to`, `horizon`, `tiers`, `keep_rounds`, `stub_tools_after`, `short_ids`, `context_window` | param | the value set of the former role `talky` (GH #892), the rest see [`curator`](../curator/#knobs) | curator/policy -- the window, since `6.0.0` (GH #889). D58 target: the curator has no role any more; the value set stands in `./brain`'s `window_profile` alone (the target that holds its tree, so its values are the wall's too), none as knobs of `./curator`; the fast targets `./quick` and `./quick_bridge` report every value their call's cut reads (`keep_recent` 4, `notes_share` 0, `window_target`, `state_lines`, `short_ids`, `identity_budget`, `broadcast_mode` as `./brain`'s, their tools, the slot `instructions.quick`) and no value of the wall |
| `tools` | param | `["web_search", "web_fetch", "history_search", "history_read", "history_outline"]` | collector -- the tool names this agent **declares** it uses (GH #464). Set at this template since `4.5.0`: a channel voice wants a small, named surface, so the shipped list is two search tools and not `["*"]`, plus the model's own wall, which `./curator` answers inside (since `6.1.0`, GH #893). The schemas behind the names are asked for on the `schemas` lane and written into the brain as `system.tools`; an empty list asks nothing at all. A level that puts a reasoning core beside this surface overrides the list to add `consult_cogny` (GH #529) -- the errand is the level's, not this template's. See [The menu is asked for](#the-menu-is-asked-for-not-typed-schemas--in_menu-gh-464) |
| `sidecar_verify` | param | `{"memory": {"items": "facts", "quote": "source"}}` (GH #1225) | splitter -- the word-for-word check of quoted fields, per section (GH #1079): `{"<section>": {"<field>": "turn" | "turn+recall" | "answer" | "source", "mode"?, "items"?}}` (`source`, GH #1225: the rows of the source the item names itself); a section named here goes through `./curator`, which drops (or marks) every item whose quote does not stand in its source and reports each on `error`. Empty checks nothing. See [Quotes are checked word for word](#the-sidecar-inline-extraction) |
| `answer_check` | param | `[]` | splitter -- the sections whose checker gets the sent answer on the lane `answer_check`, on every answer, written section or not (GH #1255); an array or one comma-separated string. Empty sends nothing. See [The sent answer reaches its declared checker](#the-sidecar-inline-extraction) |
| `answer_check_sources` | param | `""` | splitter -- the sources a checker of `answer_check` gets beside the answer (GH #1306): `turn+recall` routes every check through `./curator`, which adds `verify_turn` and `verify_recall`; empty sends the check as before, byte for byte. See [The sent answer reaches its declared checker](#the-sidecar-inline-extraction) |
| `error_reply` | param | `""` | errors -- the ONE sentence a person hears when a model call of their turn fails (`brain`, `quick` or `quick_bridge`, error or content filter), on route `answer` beside the unchanged report on `error`, with `hop.error_reply` `"1"` (GH #1619, "never silence"). Never for a delegated errand (the duplex cell hears the failure itself, GH #1536), a side or sections call and a tool interim (the turn's answer still comes from the brain), an inner turn, a duplex advice round or a self summary. `""` (shipped): the report alone, today's bytes. A set names its words with `override_params` on `talky/errors` |
| `conversation_events` | param | `"0"` | session-keeper/stamp, curator/writer, dispatcher (GH #1305) -- `"1"` on the stamp sends `opened`, on the writer `closed`, on the dispatcher `inner_silent`; each is its own knob, so a parent switches on exactly the lanes it wires. Off, every byte of today stays |
| `inner_header` | param | `"[event from {source} -- not something the person said; decide whether and how to bring it up now, or say nothing]"` | curator/intake (GH #1305) -- the frame an inner turn's words stand under in the window; `{source}` is `hop.inner_source` |
| `reasoning_effort` | param | `"medium"` | brain -- how long the model deliberates before it answers, in the provider's shorthand (`low`, `medium`, `high`, `none`), since `6.7.2` ([#1087](https://github.com/mmeyerlein/meclaw/issues/1087)); ships `medium` like every shipped `llm` cell ([#1300](https://github.com/mmeyerlein/meclaw/issues/1300)). It reaches the provider as `"reasoning": {"effort": ...}` (under the default `reasoning_wire`). A parent addresses it as `brain` (an assistant: `talky/brain`, `talky-chat/brain`) |
| `classes`, `intents`, `needs`, `families`, `threshold`, `yes_threshold`, `fallback_class` | param | four classes `talk`/`simple`/`complex`/`research`; four intents; needs `tool`/`reasoning`/`research`; families `web`/`history`; `0.6`; `0.5`; `"talk"` | route -- the route question of every turn and when its answer counts (GH #1247). See [The route stamp](#the-route-stamp-route-and-decide-gh-1247) |
| `choices`, `stamp_out`, `context_turns` | param | `{}`; `"0"`; `0` | route -- a product's own questions in the same decide call, the stamp out of the rim on `stamp`, and the person's last turns for the decider (GH #1304); all off as shipped. See [The route stamp](#the-route-stamp-route-and-decide-gh-1247) |
| `unsure_families` | param | `"0"` | route -- `"1"` lets an unsure stamp keep the families the decider said yes to, its needs stay empty ([#1412](https://github.com/mmeyerlein/meclaw/issues/1412)); off, today's bytes. See [The route stamp](#the-route-stamp-route-and-decide-gh-1247) |
| `family_threshold` | param | `""` | route -- the bar of the families alone (OR-583-70): a number names a family the decider said yes to at that value or more, the needs stay at `yes_threshold`; `""` (shipped, or any value that is no number) is `yes_threshold`, today's bytes. See [The route stamp](#the-route-stamp-route-and-decide-gh-1247) |
| `owed_families` | param | `{}` | route -- `{<origin>: [<family>, ...]}`: a turn with a message of that origin owes those families; an owed family `families` offers stands on every stamp of the turn, judged, unsure, failed or late -- the tool for a duty the turn carries, a composition setting and no model parameter ([#1568](https://github.com/mmeyerlein/meclaw/issues/1568)); `{}` (shipped): nothing owed |
| `stamp_needs_yes` | param | `"0"` | route -- `"1"` adds `needs_yes` to a judged stamp: the yes-value of every asked need the decider answered, also below `yes_threshold` ([#1466](https://github.com/mmeyerlein/meclaw/issues/1466)); never on a fallback stamp or the rim copy; off, today's bytes. See [The route stamp](#the-route-stamp-route-and-decide-gh-1247) |
| `partial_unit`, `partial_min_chars` | param | `"off"`; `12` | quick, brain -- `sentence` streams the answer and emits each finished sentence on the lane `partial` before the final answer, a sentence shorter than `partial_min_chars` waits for the next boundary (GH #1410); declared so a set can switch it on ([#1412](https://github.com/mmeyerlein/meclaw/issues/1412)); off, today's bytes |
| `notes_class` | param | `"talk"` | route -- the class a stamp with a choice's note leaves on, since only the `brain` way shows turn notes (GH #1340); `""` keeps the decider's path. See [The route stamp](#the-route-stamp-route-and-decide-gh-1247) |
| `fold_tools`, `hint_own_op` | param | `"1"` each (policy default `"0"`, GH #1248, T5-11, GH #1272; at `./curator/policy` since GH #1671) | curator/policy -- talky and talky-chat see their menu folded: one tool per name-prefix family with two or more members (`web{op, args}`, `history{op, args}`, `file{op, args}`), `help` answered from the collector's menu store; a lone tool (`consult_cogny`) stays as it is, a tool with its own `op` goes at hint level. The quick voice's `tool_scope` names these families (`allow` and `hint`, GH #1248). A target whose catalogue row names `tool_form` `code` gets the code form instead; `code_direct` `["consult_*", "reply_to_consult"]` keeps the consult tools direct calls beside `code`. `"0"` on the ref marker's `override_params` (`curator/policy`) is the way back (R-WM-6) |
| `max_calls` | param | `16` | dispatcher -- per-answer call budget |
| `async_tools` | param | `""` | dispatcher -- tools that answer on their own lane instead of inside the round, as a JSON array or one comma-separated string. Since `dispatcher@1.2.0` it is a param of THIS composite's own dispatcher (GH #138), so the surface's list and a sibling core's list are two statements and not one. It carried `remember` until `talky@4.1.0`; per-turn extraction is not a tool call any more (GH #379), so the list is empty unless the instance wires an async tool of its own |
| `handoff_tools` | param | `""` | dispatcher -- the tools whose call ends the TURN, because the answer comes back as a later one (`consult_cogny` -- and since GH #530 that is the whole list: `ask_memory` was retired, not replaced). Declares async too -- the dispatcher unions the two lists, so one entry is enough and naming a tool in both is harmless, just redundant. `remember` did not belong here while it existed (GH #372) |

**`ctx.model` is the one instantiation-class knob** and it is strict: `add_nodes` without
it is rejected with `ctx_key_missing`. Two equally valid forms (session ruling
2026-08-15): pass a **resolved literal** (the K-H2 builder convention — the builder
resolves `MODEL_<ROLE>` from `.env` itself), or pass the **`${MODEL_<ROLE>}` token**
verbatim so the cell re-resolves it from `.env` at spawn — the examples use the token
form to stay vendor-neutral. Since `4.3.0` the composite carries exactly ONE `llm` cell
that reads the key, the brain (the curator's summarizer and, since GH #1247, `./decide`
take their models elsewhere), so the key has one reader; a subscription or another provider for it is
`override_params` on `brain.params` (`provider`, `auth`, `auth_ref`, `base_url`).

**Since GH #1097 both numbers come from the timeout chain** (`docs/cell-types.md` § llm): `brain` is born on `openai/gpt-6-luna` (`contract.settings.external_timeout_ms_row`), so `external_timeout_ms` is 1 241 000 (the row's `max_output` 128 000 at its measured `output_tps` 104, plus 10 s for the first token) and `cell.message_timeout` 1 366 000 (that plus the backstop margin of 10 %). The paragraph below is the state before.

**The brain's backstop is 240 000 ms since 5.4.0.** `brain` carries `cell.message_timeout` 240 000 over its `external_timeout_ms` 120 000. It was 180 000; the wider margin lets an instance whose provider needs a longer call -- a local model with `external_timeout_ms` 180 000 -- keep the rule that the backstop outlasts the call it guards (`crates/meclaw-cells/tests/llm/a_shipped_llm_backstop_outlasts_its_own_call.rs`: at least 10 s and 10 % above) without a template of its own.

**The TTL budget.** With `restore_ttl` on the seam the colony default of 64 carries the
loop: only ONE round has to fit the budget. A tree that removes the restoring edge sizes
`message_default_ttl >= 4 + rounds * 12` in its `colony.json` instead.

## Instantiating it

```bash
curl -s -X POST http://127.0.0.1:PORT/colony/mutations -H 'Content-Type: application/json' \
  -d '{"scope":"/main/agent","ctx":{"model":"openai/gpt-6-luna"},"diff":{
        "add_nodes":[{"name":"talky","template":"talky"}],
        "add_edges":[ ... the four ports plus the tool lanes, in the SAME mutation ... ]}}'
```

The composite comes up with all thirty-six cells (plus five hive markers); the three `timer`s
spawn as soon as the crossing edge makes the subtree active, and the `store`/`llm` cells report
`active=true` + `NotYetSpawned`, which is the correct hot/cold form for a stateful cell.
Two things to have ready before the mutation:

1. **A `colony.db` whose three tables agree** (`registry`, `edges`, `hive_scopes` -- all
   empty or all filled). A mutation that is REJECTED leaves a colony whose next boot
   panics (GH #89), so bring the edges in the same diff and check the table counts after
   any rejection.
2. **The brain's identity**, either as `brain/seed/system.jsonl` (which only takes on a
   FRESH birth -- a `cell.db` that already exists means `Resumed` and an inert seed) or
   as a system update message. Neither is this template's business.

**The `identity` slot is a projection target.** The brain's `system_order` begins with
`identity` (`brain/config.json:17-23`), and that first slot is where a person -- the user,
the agent itself -- is rendered into the prompt. An `affinity` hive may push
into it: one edge per subscribing cell on `hop.route == 'answer' && hop.subscriber ==
'<this brain>'`, and every change to the record reaches the brain as a `system.*` write and
not as an inference (the recipe is in the `affinity` template's own README,
§ Wiring `out_push` for a subscribing brain). Nothing here configures it, and nothing here
needs to: the lane is the parent's business, exactly like the seed above. A brain with
nobody pushing into `identity` is not a broken brain -- `system_order` names the key it
would render first, and a `system` tree that does not carry the key is simply concatenated
without it (`crates/meclaw-cells/src/llm/translate.rs:56-60`); nothing declares it unbound.
Since
[#285](https://github.com/mmeyerlein/meclaw/issues/285) a hive port may be declared as a
slot (`{"name": "...", "slot": true, "unbound": "park"}`), so a composite that means to bind
the lane later says so in its contract from birth instead of parking a placeholder at the
address.

## What it is not

- **Not a surface.** No proxy, no HTTP ingress, no allowlist. Who is allowed to talk to
  the agent is an edge condition on the ingress port, in the parent scope where the
  surface lives.
- **Not a memory.** The recall leg is optional and the write batch leaves unfiltered.
  What a day is worth is the receiver's question.
- **Not a persona.** Identity and instructions live in the brain's `cell.db`, one writer per
  `system` path: since `6.0.0` `./curator` writes the brain and its ledger records whose
  slot each path is -- the collector's, the pack's or its own (GH #889). Since `4.3.0` (GH
  #447) no writer inside this composite owns `system.handover` at all, because there is no
  such slot any more. The topology owns none of that. **Tool schemas moved this line**
  from `4.2.0` (GH #55) to `6.0.0` (GH #889), while the composite implemented
  `thread_recall`; since then it ships none. A tool the parent wires is still entirely the
  agent's, schema included.
- **Not a drain.** `./errors` normalises and forwards; it does not swallow. An unwired
  error port dead-letters, loudly. The sentence of `error_reply` (GH #1619) is said beside
  the report, never instead of it.
- **Not one instance per day.** v1 runs the logical generation: same cells, new id.
- **Not the agent core.** The talky is the channel voice; the thinking and the heavy tool
  work belong to a `cogny` hive next to it (R-CG-1). The composite carries the two lanes to
  reach it and nothing of what happens there.
- **Not a memory, and neither is the core.** The long-term memory is not agent-level at
  all: a `memory-hive` is the source of truth of the **member**, and talky and cogny are
  two lenses on the same hive. Wiring a second agent for the same member does not mint a
  second memory.

## The credential connect point (GH #560)

Since `talky@4.6.0` the rim declares both halves of the **credential lane** and names
`./brain` as their connect point:

```json
"emits":  [{"route": "credential_request", "at": ["./brain"], "because": "…"}]
"accepts":[{"route": "in_sealed",          "at": ["./brain"], "because": "…"}]
```

The `at` lists name `./curator/summarizer` beside it, since GH #1247 `./decide` and since
GH #1248 `./quick` as well: the route decider and the quick voice take their grant the way
the brain does. Since #1279 `./screen_model` stands in both lists too, since #1398 the quick
voice's sibling `./quick_bridge`, since D54g GH #1506 `./second_judge`; the builder's recipe grants all of them
(`CREDENTIAL_CONSUMERS`), a cell missing there would run without a key.

`params.ports` stays literally `[]`. `at` is not a second kind of port: it is the
one opening this template pronounces about **itself**, for **one** named lane and
**one** address inside it (`docs/meclaw-overview.md` § *v-lanes*). What it buys is
that a member can wire this brain to the person's own `access` in **one** edge per
direction instead of a pass-through chain through three rims — and that neither
this level nor the generation above has to declare, forward or guard a lane it
takes no part in.

The brain accordingly ships `params.credential_grant_id` as the empty
string, which is no grant at all (GH #271): standalone this composite
calls its provider with no key at all, because since #801 `api_key` ships empty too. Since 5.0.0 that empty string
is a LITERAL and not a `${TALKY_CREDENTIAL_GRANT_ID:-}` token
([#138](https://github.com/mmeyerlein/meclaw/issues/138), ruling R-0904-6): a
grant id is a reference, not material, and two generations in one colony present
different ones -- which an environment variable, being colony-wide, could not
say. Switching it over is the grant id; the recipe states the empty `api_key` beside it,
because a cell asks for a credential only while it holds none:

```json
"override_params": {
  "brain": {"api_key": "", "credential_grant_id": "grant:…"}
}
```

A key put back into `api_key` next to a grant is ignored (#801). With the grant
set the model runs with **no credential in its config** —
the value arrives sealed against an ephemeral key it mints per ask, is opened in
its own task and is written nowhere. Both keys are **immutable** (`docs/cell-types.md`
§ `llm`), so this is a birth act: a generation grown without the empty `api_key`
is repaired by growing another one, not by a message. The recipe, both edges and
the two operator gestures that go with them are in `templates/member/README.md`
§ *The credential v-lanes*; `examples/vault-pilot/` is the small runnable version
of the same round. The key itself goes into the vault: `meclaw --vault-add cred:openrouter`
(stdin), and the vault has to be unlockable (`access/vault` `key_source` systemd-cred for a
unit, plainfile for a local run).

## Pins

- `crates/meclaw-cells/tests/misc_8/talky_cogny_advisor.rs` -- the advisor connection end to
  end: an interim answer and a consult call out of ONE brain response, a round that
  closes without waiting, the agent core's own tool round, the result home on
  `in_advice`, and the bilateral question-back under one `consult_id`. Plus the pin that
  no idle window ever waits for the core (one-millisecond window, two sweeps, nothing
  swept).
- `crates/meclaw-cells/tests/misc_7/gh855_an_override_reaches_the_brain_through_its_door.rs` --
  the model door in a running colony: a targeted replacement set at the registry reaches
  this brain through `in_model` with the new model and its prompt block first in the system
  part of the next provider call, clearing it restores the start value, and an edge from
  outside onto `./brain` is still refused.
- `crates/meclaw-cells/tests/misc_8/talky_composite.rs` -- the shipped template in a running
  colony against the mock OpenAI wire: one turn through session-keeper, seam, brain,
  dispatcher, a tool and back to the seam (two provider calls, the second one carrying
  the tool result, the answer carrying the minted session id and `iter=1`); a close
  whose batch
  reaches the write port and which costs exactly one further provider call, the
  curator's handover note through its own summarizer (GH #896); the next generation's
  first call carries that note as `history.handover`, never the batch.
- `crates/meclaw-colony/tests/gh277_composite_instantiation_is_byte_identical.rs` -- the
  two golden manifests over the instantiated tree (the sub-unit refs produce the same
  bytes the copies did) plus the stamp pin: a cell inside a referenced sub-unit carries
  its OWN template and names `talky` above it.
- `crates/meclaw-cells/tests/misc_8/w9a_per_turn_colony.rs` -- the per-turn lane in a colony
  that carries this composite and the memory hive's real write path, wired straight
  at the hive's writer port with nothing in between (GH #298 removed the `memory-drain`
  from this path): the turn AND the answer are `episodes` rows before anything closes,
  a second turn adds exactly its own two and re-writes neither of the first two, and
  the close that follows moves no row.
- `crates/meclaw-cells/tests/w10b_remember_colony.rs` -- the extraction lane in a
  colony that carries this composite, the shipped `memory-drain` and the memory hive's
  real write AND extraction path: one turn whose single response carries the answer and
  the annotation, the answer reaching the channel WITHOUT the fence, and the fact a
  candidate on the episode of the turn it answered, under the drain's own `turn_id`.
  Plus the other half, which is the one that makes inline extraction defensible at all:
  a block with a broken payload is not cut, writes nothing, covers no turn -- and the
  channel got its sentence anyway. Since GH #379 that second half also pins the one
  behaviour the flip changed: an unreadable block travels IN the answer rather than
  through `inline-reject`, because a parser that could not read the block does not get
  to edit the sentence around it.
- `crates/meclaw-cells/tests/misc_3/gh379_the_splitter_cuts_the_sidecar.rs` -- the splitter's own
  output forms, run through the shipped `params.script_inline` itself: a cut, a
  byte-identical pass-through (no block, and a tool-call round), the flagged
  pass-through a block nobody can read earns, and -- since GH #605 -- one block with three
  sections leaving as three messages, the one section that can carry nothing dropped by
  name, and -- since GH #799 -- the bare-string section arriving wrapped. `talky_composite.rs`'s
  `an_annotated_answer_splits_into_the_reply_and_the_sidecar` is the same thing end to
  end -- the prose reaches the reply exit fence-free and the section leaves on `sidecar`,
  for ONE provider call.
- `crates/meclaw-cells/tests/misc_2/gh273_a_swept_close_reaches_the_memory.rs` -- a
  conversation ended the only way this template ever ends one, by a SWEEP, drained
  through the shipped `memory-drain` into the memory hive's real write path: the episode
  rows land with the room and the round of the CONVERSATION, although the sweep that
  ended it knows neither. The same property at the write port is pinned in
  `talky_composite.rs`.
- The sub-units keep their own pins: `session_keeper.rs`, `collector_window.rs`,
  `collector_colony.rs`, `curator_cells.rs`, `dispatcher_template.rs`.
