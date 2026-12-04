# `assistant@4.1.5`

One generation of one person's agent.
**Four refs at three templates, one cell with its own store, no container at all,** and one hundred and fifty-six edges.

| what | it is | why it is at THIS level |
|---|---|---|
| `talky` | a `ref` to [`talky`](../talky/README.md) — the conversation surface that keeps this generation's sessions, calls its brain, splits the answer and raises the sidecar | it serves every channel that does not ask for a voice of its own |
| `talky-chat` | the same `ref` at the same version with the same overrides, for the channel `chat` | one talky per channel, one identity, one tone — see *One talky per channel* below |
| `cogny` | a `ref` to [`cogny`](../cogny/README.md) — the reasoning core | every channel that reaches this generation consults the same second opinion; two cores would be two opinions |
| `tools` | a `ref` to [`tools`](../tools/README.md) — the tool surface, one node with one contract | every caller inside the generation calls the same tools; replacing all of them is one `swap_nodes` and no edge of this level moves |
| `followup` | a `code` cell beside its own store `followup_store` — asks after an open concern of the person once ([#1479](https://github.com/mmeyerlein/meclaw/issues/1479)) | it hears what every child hands out and tells every child's curator; a rule about the person belongs to the companion, not to the curator that keeps a model's window |

Each pin is version-pinned in its own `config.json`, and each lane's `because`
names the version it was derived from.

## What `2.0.0` changed, and why it is the first digit

[#454](https://github.com/mmeyerlein/meclaw/issues/454) moved the **channels out
of the generation and up to the person.** What used to be an open `channels`
container — filled by one follow-up mutation per channel, each carrying a
connector and a talky of its own — is now one shipped occupant: the single
talky of this generation, wired to its two siblings by edges of this template.
It was called `surface` until 2.3.0; see *What `2.3.0` changed* below.

Two lanes moved with it, and both fall out of the derivation rule rather than out
of a decision:

- **`turn` was removed.** The raw wire that produced it is a connector, the
  connector now stands in `<member>/channels`, and a raw inbound message reaches
  the member's screen **without crossing this level at all.**
- **`answer` was added.** It used to be subtracted, because the connector that
  consumed it stood *inside* this level on the per-channel pairing edge. That
  connector is outside now, so the lane crosses.

Taking an address away (`./channels` no longer exists) and taking a lane away
(`turn`) is breaking for every parent that wired either. Neither of the two
additive rules of `docs/development-rules.md` § 4 covers a removal, so this
is the first digit.

[#303](https://github.com/mmeyerlein/meclaw/issues/303) is what #454 overtakes.
#303 dissolved the four-segment channel path and made the eighteen edges around
the container ship **once** instead of once per channel; #454 keeps that win and
removes the container the win was measured on. They address `./talky` now (see
*the measured fan-in* below), and more have been drawn since — the win was never
the number, it was that the number stopped multiplying by channel.

The pattern is the one **ADR 0013** states and
[#122](https://github.com/mmeyerlein/meclaw/issues/122) settled for the memory:
**a level owns what its siblings must share.** A channel is shared by every
generation of one person, so it is the person's.

## What `2.3.0` changed: the node is called after its template

[#545](https://github.com/mmeyerlein/meclaw/issues/545). A `ref` onto template
`X` is a directory called `X` — that is how nineteen of the library's
twenty-two ref markers are spelled, `./cogny` and `./tools` on this very level
among them. The conversation surface was the exception: a ref onto `talky`,
named `surface` after the ROLE it plays. The tree said one thing and the address
said another, and every reader had to learn the translation before they could
follow an edge.

The node is `./talky`. **Fifty-nine of this level's one hundred and forty-six edges carry the
name**, and as many more carry `./talky-chat` (twenty-four since 2.7.0, twenty-six since 2.8.1, thirty since #908 and its `file_` tool road, thirty-one since #916 and its pin door, thirty-three since #926 and its stats door, thirty-four since #950 and its `lib_` tool road, thirty-eight since #951 and its `object_` tool road, thirty-nine since #1247 and its consult door, forty since #1255 and its `answer_check` exit, forty-one since #1303 and its notes door, forty-two since #1304 and its `stamp` exit, fifty since #1279 and its live-call lanes, fifty-two since #1369 and its call-end lanes, fifty-three since #1411 and its `partial` exit, fifty-six since #1479 and the follow-up's branch, receipt and note edges, fifty-seven with its session-end edge, fifty-eight with its held-note edge, fifty-nine with its cancel door, GH #1587), and two stamped tokens
are renamed with it, because a discriminator that outlives the node it is named after
is a word that has to be read historically:

- `context.recall_caller` now reads `'talky'` where it read `'surface'`
  ([#532](https://github.com/mmeyerlein/meclaw/issues/532)). Nothing outside this
  level compares against the value — `member`, `memory-hive` and `org` carry it
  through and test only `== 'outside'` — so the token is this level's alone.
- `context.tool_caller` likewise ([#464](https://github.com/mmeyerlein/meclaw/issues/464),
  [#529](https://github.com/mmeyerlein/meclaw/issues/529)). The return edges test
  `!= 'cogny'` and never resolve the other value against the tree.

**`ctx.model_surface` is deliberately NOT renamed.** It names the ROLE the model
plays for the level, which is exactly what a level's own ctx key should name; a
`cogny` has a brain too, and `model_talky` would say nothing about why the key
exists. It is also a public contract surface — `examples/organism/grow-assistant.json`,
`grow.manifest.json`, the librarian corpus and the builder's own README all name
it — and renaming a ref is no reason to move a key.

**The migration, in one line:** an `override_params` path or a mutation that
named `<assistant>/surface/...` names `<assistant>/talky/...` from 2.3.0 on.
That is the level's own address space, which is why this is the second digit and
not the third. A generation already grown from `2.2.0` keeps the node name it was
born with: the template library is not on the runtime path of a booted colony,
and a grown level is renamed, if at all, by a mutation.

## One talky per channel

[#709](https://github.com/mmeyerlein/meclaw/issues/709). `display-hive.md` § 8.2 and the
advisor pattern of `03-os-structure` ask for the same thing: **one talky per channel, one
identity, one tonality per channel.** You speak differently on the phone than you type.
Until 2.7.0 this level had one keeper for every channel a person is reached on.

`./talky-chat` serves the channel `chat`. It is the **same ref** onto the same template
with the same `override_params`, word for word: the model, the declared tool list and the
memory tier are this level's decisions (see *What #516 settled*), and a chat that answered
in a different voice would be a different assistant to the same person. Give the typed
channel a prompt of its own with `override_params` on `<assistant>/talky-chat/brain`; give
it nothing and it answers exactly as the spoken keeper does.

**What splits, and on what.** Two discriminators, both of which the tree already carried:

| what | key | who stamps it |
|---|---|---|
| `in_turn`, and the `in_advice` a consult produced | `context.channel_node` | the member's own channel edge, `./channels/chat -> ./channels` |
| the tool round, both halves | `context.tool_caller` | this level, on the outbound edge, exactly as it already did for the core |

The chat door is the **positive** one (`== 'chat'`) and the spoken door excludes it, so a
turn with no channel stamp at all is served by `./talky` and never orphaned. Every sweep,
export, import and mutation receipt fans out to **both**, because each keeper has
its own sessions to tidy, and everything either of them says leaves the level on its own
copy of the same exit.

**What it costs the person.** Two keepers are two **session windows**. What was spoken
reaches the typed keeper through the member's memory, not out of its own window. That is
what one identity per channel means rather than a defect of it, and the chat *application*
shows every channel either way (`display-hive.md` § 8.1, R-24-4).

**The transfer rim, one per talky, from one rule (since 2.8.1,
[#712](https://github.com/mmeyerlein/meclaw/issues/712)).** The four TRANSFER lanes —
`in_export` and `in_import` in, `export_done` and `dump` out — reach **every** talky of the
level, and each talky's four edges are rendered by the same rule rather than typed per node:

| lane | edge | why |
|---|---|---|
| `in_export` | `. -> ./<t>`, plain | every keeper writes into its own directory, so the fan-out is the whole export of the generation |
| `in_import` | `. -> ./<t>`, `hop.import_hive.startsWith('<t>/')` | a part is addressed with the keeper's path under the generation, and the talky named by its first segment takes it; `./talky`, the default rim, also takes a part with no address, because a bare route is what the mutation door's lane probe sends |
| `export_done`, `dump` | `./<t> -> .`, plain, with the level's exit scrub | a drain that tests a second key reads as no drain under the `required_drains` probe |

That became possible in `session-keeper@2.3.0`: until then every keeper filed its document
under the constant `session-keeper` and the member imported on `hop.import_hive ==
'session-keeper'`, so two keepers of one generation would have claimed one directory on the
way out and been indistinguishable on the way in — which is why 2.7.0 drew these four lanes
at `./talky` alone and the typed channel's sessions did not travel. Since 2.2.2 the porter
files under its own path (`<run>/talky/session-keeper`, `<run>/talky-chat/session-keeper`)
and names that path on `export_done`; the member (since 1.9.3) routes every part whose address ends in
`/session-keeper` into its generations. An export that names a generation therefore says
`export_done` once PER KEEPER. A third talky gets its rim by the same rule —
`crates/meclaw-cells/tests/misc_6/gh712_the_transfer_rim_of_every_talky_is_the_rule.rs` renders it
for a node the template does not have and holds the template's own talkys to it.

**The curators travel on the same rim (since [#1659](https://github.com/mmeyerlein/meclaw/issues/1659)).** Every talky's `in_export` reaches its curator beside its keeper, and a part addressed `talky/curator` or `talky-chat/curator` is taken by the talky its first segment names, exactly like a keeper's; inside the talky the edge on `hop.import_hive.endsWith('/curator')` hands it to `./curator` instead of the keeper. `./cogny` has a pair of its own: `. -> ./cogny` on `in_export`, `. -> ./cogny` on `in_import` with `hop.import_hive.startsWith('cogny/')`, and `./cogny -> .` on `export_done` and `dump`. An export that names a generation therefore says `export_done` once per keeper and once per curator, five times with the shipped generation. The set, its format and the empty-wall rule are the curator's (`templates/curator/README.md` § The wall travels).

**What the SENDER draws.** A connect point is a permission, not an edge: `in_pack`,
`pack_ack`, `recall`, `in_bundle`, `tool` and `schemas` now name `./talky-chat` beside
`./talky` and `./cogny`. The identity pack in and its receipt out are drawn for that rim by
the builder since [#877](https://github.com/mmeyerlein/meclaw/issues/877); whoever wires a chat
channel draws the rest of its v-lanes a second time — the memory leg out and the bundle
back. A keeper with no memory leg asks and is never answered. Nothing routes to
`./talky-chat` until a channel `chat` exists ([`chat-channel`](../chat-channel/README.md)),
so a generation grown without one carries a keeper nobody addresses and needs no v-lane of
its own.

## a level owns what its siblings must share

That is the rule all four composition levels — `meclaw-os`, `org`, `member`,
`assistant` — are authored under, and it is the only test that decides what
belongs here. Ask it of anything you are tempted to add: do *all parts of this
generation* share it? A reasoning core, yes. A tool surface, yes. A conversation
surface, yes — there is exactly one. A memory, **no**: it belongs to the member
(GH #122) and it must survive a generation swap. A firewall, **no**: the screen
sits outside the generation so that two channels of one person meet one view of
an attacker and the rate window does not restart because the agent was replaced.
And since 2.0.0, a **channel, no**:

- a bot a generation owned would be **one agent's** bot, and the person's second
  agent could not be reached through it;
- a bot a generation owned would have to be re-created on every swap, taking the
  chat account with it;
- a screen two of the person's agents both draw on would have **no owner at all.**

## What it ships

```
assistant/
  config.json            the level: forty-six lanes, four drain pairings, one hundred and fifty-six edges
  talky/config.json      a ref to talky, at the version its because names
  talky-chat/config.json the same ref, for the channel chat
  cogny/config.json      a ref to cogny, at the version its because names
  tools/config.json      a ref to tools, at the version its because names
  followup/config.json   a code cell: asks after an open concern of the person once (#1479)
  followup_store/config.json  its own store, one row per person and day
```

No container and no `params.ports`; one cell of its own since #1479, `./followup`, with its
store beside it (§ *Asking after the person once*). The level is **open**,
because it is a level that gets wired *into*: sealing it would refuse exactly the
endpoints the member's own container needs.

**The level is complete at birth.** Since 2.0.0 there is no per-channel follow-up
mutation, and therefore no intermediate state in which the generation is
instantiated but silent. That is the practical difference the removal bought, and
it is why the container's *"declare no contract, an empty container has no
inside"* paragraph is gone from this template: there is no empty container left
to reason about.

## Asking after the person once ([#1479](https://github.com/mmeyerlein/meclaw/issues/1479))

When the person says how they are doing ("my back twinges a little today"), the next
conversation asks after it once, lightly, and then follows the person's lead. Before this change the
curator kept that rule (its knobs `wellbeing_*`, a line `Wellbeing: {...}` at the head of the
start window and a mark `wellbeing` that closed it). The curator keeps the window of every
model and knows no domain, so the rule moved here, to the companion: the curator only carries
a note.

`./followup` is a `code` cell (runner mode `warm`, one slot) with its own store
`./followup_store`. It hears the facts where they already cross this level: each child hands
the section `memory` out on `sidecar`, and beside each of those three edges a branch with
`hop.section == 'memory'` brings it to the cell; the original edge to the rim stays. From the
section's `payload.facts` the cell takes the newest fact classed `wellbeing: true` (the
memory hive's schema, [#1456](https://github.com/mmeyerlein/meclaw/issues/1456)) whose
`confidence` is at least `min_confidence` (a fact without one passes). It keeps one row per
person and day in its store -- the round (`context.audience_set`) and the day in the
instance's time zone -- and sends a note of scope `once` with a `receipt` and `until` = the
end of the person's day, text from `note_text`, into `./talky`, `./talky-chat` and `./cogny`.
It does not send it into the HEARING SURFACE at once: the session that heard the person say it
has it in its conversation already, and a curator shows an open `once` note in the next turn
of any session, so a note sent there at once would be asked in that very session and closed
there, and the next conversation would know nothing. The hearing surface is the one the
section came in by, told by the key this level splits its surfaces by, `context.channel_node`
(`chat` = `./talky-chat`, anything else = `./talky`; a section of `./cogny` carries the
channel node of the session that consulted it). The other surface gets the note at once
(`in_note` with `hop.channel_node`, which the edges into the two surfaces read and clear): a
chat session on `./talky-chat` ends only after the keeper's idle threshold (two hours as shipped)
or at night, and a call in between knows the concern in its start window. The hold is per
surface, not per session: channels that share a surface -- every channel but `chat`, e.g. Telegram and a call, both on
`./talky` -- see a concern heard there only after the hearing session has ended; holding per
session would need the curator to leave one session out of a note. For the hearing surface the cell
holds it (state `held`, with the hearing session's `context.session_id` and its channel node)
until that session ends, and then sends it there (`in_note_held`, carried in as `in_note`).
`./cogny` is held the same way: the hearing session consults it, and a consult that showed
the note would ask after the concern in that very session and its receipt would close it
before the next conversation. So the edge into `./cogny` reads `in_note_held`, not an
`in_note` that names a hearing surface; an `in_note` that names none -- a withdrawal, a
concern heard without a session -- reaches `./cogny` on an edge of its own, so a copy it
holds can always be taken back. The end it listens for is the `write` the curator of `./talky` and `./talky-chat`
hands out at every close of a session (`hop.session_id`); an edge from each of the two brings
it to the cell, beside the edge to the rim. `closed` ([#1305](https://github.com/mmeyerlein/meclaw/issues/1305))
would say the same, but only with the writer's `conversation_events` "1", so it is not the
signal. A concern heard without a session goes into every child at once. Each curator shows the
note in its next start window or turn and answers `note_receipt`; those three answers come back
to the cell on edges of their own. The first receipt that names the note closes the row -- also
while it is still held for the hearing surface, which then never gets it -- and the cell
withdraws the copies in every child (same id, text `""`); later receipts change nothing. A
`./cogny` consulted by the hearing session holds no note yet, so such a consult cannot ask
after it. The same claim the same day opens
nothing again, unless it is held for another session: then it is replaced like a different
claim -- a new note id, the copies already out withdrawn, the successor held for the new
hearing surface. A different claim later that day replaces it the same way. A session that
heard the person say it never gets the note. If the session never reports its end (its
curator's store refused the close twice, so no `write` left), the concern stays held for that
surface until the next concern of the day -- the same words in another session too -- or the
next day replaces it. A session that ends after midnight releases nothing: the key of its end
is the new day, and the held note's `until` has passed anyway.
Every write of the cell also deletes the rows of past days from its store: they hold what
the person said about their health and serve nothing after their day.

The cell reads no ledger of a curator and no foreign database: what it knows arrived as a
message, and what it keeps is in its own store. Its round trip to the store rides on
`context.cur_origin`, `cur_phase` and `cur_carry`; the edges into the children and every exit
edge of this level clear them, so none leaves the level ([#494](https://github.com/mmeyerlein/meclaw/issues/494)). Its knobs: `enabled` (shipped `"0"`: nothing
read, written or sent), `min_confidence` (0.6), `note_text` (with `{claim}`, `{subject}`,
`{predicate}`), `timezone` (`""` = UTC; a set sets it like the curator's) and `now_utc` (the
test clock; `""` = the wall clock). The day is never the wall clock's alone: it is a day in
`timezone`, and a test moves it with `now_utc`.

Before and after, in the start window of the next call:

| before (curator `wellbeing_line` "1") | after (`./followup` `enabled` "1") |
|---|---|
| a data line in the head: `Wellbeing: {"state": "open", "subject": ..., "claim": ...}` | a note in the notes part before the person's newest words: the `note_text` with the claim |

The switch of a set that turned `wellbeing_line` on moves to `followup.enabled`, and the
curator needs `note_once` "1" on `./intake`, `./policy` and `./history` to take the note.

## Lanes

Forty-six, all at the assistant's own path (`in_pin` is the twenty-first, #916; `in_stats` and its answer `stats` the next two, #926; `in_candidate`, `in_read` and `thing_seen` the next three, #949; `answer_check` the next, #1255; `in_note` the next, #1303; `stamp` the next, #1304; `opened`, `closed` and `inner_silent` the next three, #1305; `in_delta`, `in_part` (D58 judge #1480, formerly `in_screen_topics`), `in_seed_ask`, `in_seed_line`, `seed`, `live_feed`, `verdict` and `propose` the next eight, #1279; `in_call_end` and `call_facts` the next two, #1369; `partial` the next, #1411; `in_delegation_cancel` the next, #1587; `in_model` and `model_refused` the last two, #1616) — plus **thirteen that name
a connect point**, three more than before 2.5.1, two more than before 2.9.0, two more since #949 (`candidate_ack` and `read`, which dock at the three brains) and two more since #981 (`run_answer` at `./cogny`, `run_tool_result` at `./tools`). Eleven of the
thirteen never reach this rim at all, the two run lanes among them (§ *A run*): `brief` and `in_briefing`
([#834](https://github.com/mmeyerlein/meclaw/issues/834)), both
`at: ["./talky", "./talky-chat"]`, and five older ones: `in_pack` and `pack_ack`
([#561](https://github.com/mmeyerlein/meclaw/issues/561)), `recall` and
`in_bundle` ([#562](https://github.com/mmeyerlein/meclaw/issues/562)) — all four
`at: ["./talky", "./cogny"]` — and, new in 2.5.1, `tool_result` at `./tools`. The
other two, `tool` and `schemas`, took `at: ["./talky", "./cogny"]` in 2.5.1 and
still leave at the rim as well: naming a connect point does not take an exit
away, it adds a place a deep edge may START.

They are declared here all the same, because the declaration is the permission: a
deep edge may end on — or start at — an occupant of this level only where this
level says it may, and an edge that tries to deliver one of the docking lanes AT
this path is refused by name.

**What 2.5.1 buys is the apps rim.** An app of the member is offered a tool the
way any tool is offered, but it stands one level sideways rather than inside this
generation, so the call has to be a v-lane: `./talky`'s rim straight to the app's
own connect point, past `./assistants`, which carries no contract, and past this
level, which does. Naming the rim on `tool` and `schemas` is what lets that edge
be drawn at all (ADR-0020 judges the source side against the source's own hive).
`tool_result` is the mirror on the way back: an app that shows what a tool
produced observes the answer of `./tools` as a fan-out v-lane, additional to the
answers that already travel, and a lane that named no connect point would be
refused with `v_lane_no_connect_point`. It is deliberately **not** a lane of this
rim (`docs/development-rules.md` § 8b) — both ends of a tool round are inside
this level and stay there, so the member owes it neither a consumer nor an exit.
The way BACK from an app is not declared here and must not be: `in_tool` and
`in_menu` keep their rim doors, and an `at` on either would close the container
door `. -> <generation>` every growth recipe draws.

| in | what travels |
|---|---|
| `in_turn` | a **screened** turn, the one a channel of the MEMBER raised and the member's firewall passed back down. It arrives with `context.channel_node`, `context.channel`, `context.user_id`, `context.audience_set` and `context.assistant` already stamped — the member's container reads that last key, and nothing below it does |
| `in_bundle` | the member's memory answer, carried down to the occupant that **asked**. Since [#532](https://github.com/mmeyerlein/meclaw/issues/532) there are two of them -- three since [#895](https://github.com/mmeyerlein/meclaw/issues/895) -- and `hop.recall_caller` tells them apart: `cogny` and `talky-chat` reach their occupant through a door of their own, anything else takes the **default** door to `./talky`. This level keeps no copy |
| `in_briefing` | the member's `affinity` answering the **brief** of a turn -- or failing it, which the collector parks as an empty leg -- carried down to the surface that asked on a v-lane, `at: ["./talky", "./talky-chat"]`, never through this rim. Since 2.9.0 ([#834](https://github.com/mmeyerlein/meclaw/issues/834)); see *The third leg of a turn* |
| `in_advice` | an advisor's answer arriving as its own turn. `./cogny` answers on this lane too; the lane stays outward-facing for the other case, a second agent that was asked something and answered late |
| `in_sweep` | an operator-forced session sweep outside the night timer |
| `in_round_sweep` | a round that ran out of iterations, swept by an operator |
| `in_build_result` | the builder's answer on its way back to the tool round that asked — a draft manifest, or the receipt of one that was submitted. This level carries it down to the tool surface and reads nothing in it |
| `in_pack` | a durable `system.*` slot for this generation's brains: `identity`, `persona`, `handover` or `instructions`, and nothing else (the charter joined the list in [#488](https://github.com/mmeyerlein/meclaw/issues/488), which measured that nothing else ever wrote it). Since 2.4.0 this level does **not carry** the lane: it declares a **connect point** for it, `"at": ["./talky", "./cogny"]`, and the sender draws one **v-lane** per rim straight from its own `affinity` ([#559](https://github.com/mmeyerlein/meclaw/issues/559), [#561](https://github.com/mmeyerlein/meclaw/issues/561)). The fan-out is still a fan-out and still for the same reason — one generation is one person's agent, and its brains must not disagree about who that is — it is simply two edges the sender draws rather than two this level draws. **Paired**: see `pack_ack`. Since 2.1.0 (#458) |
| `in_tool` | the answer to a `memory_recall` call this generation made, coming back off the **member's own memory** ([#552](https://github.com/mmeyerlein/meclaw/issues/552)). It arrives at the level rather than at the asker, because the level is what knows which of its two occupants asked: `context.tool_caller` was stamped on the way out and the two entry edges read it |
| `in_menu` | that same memory's declaration of that tool, on its way to whichever occupant asked. It carries `context.tool_answerer == 'memory'`, which is what lets the asking collector MERGE a third answerer's declarations into its menu instead of overwriting them (#529, #552) |
| `in_delta` | a **partial** of a voice call, the cumulative text as `messages`, `hop.turn_id` `<session_id>#<n>`: handed unchanged to the one surface of its channel (guarded on `context.channel_node` like `in_delegation`, so one partial is judged once), whose route stamps it for its curator only. Since [#1279](https://github.com/mmeyerlein/meclaw/issues/1279) |
| `in_part` | a **contribution to a target's section** (`{target, source, value, subject?, until?}`; today the presenter's topic table, source `presenter`), to both surfaces, whose curators keep it unread for every view of the target. Since #1279; D58 judge (#1480) renamed it from `in_screen_topics` `{topics}` |
| `in_seed_ask` | the voice channel's ask for the **seed** of a live session (`hop.call_id`, `hop.engine`, `hop.session_id`, `hop.reason`, `hop.renewal_n`); the member's edge promotes `context.audience_set`, this level carries it through to the one surface of its channel (guarded on `context.channel_node` like `in_delegation`), whose edge into its curator sets the handle `context.live` (D58 live). Answered with exactly one `seed`. Since #1279 |
| `in_seed_line` | one **line of the start window** (`{live|session_id, position: head|tail, order?, lasts: session|always, text}`, no kind since D58 judge #1480), to the one surface of its channel (guarded on `context.channel_node` like `in_delegation`), put in its place into the next seed. Since #1279 |
| `in_call_end` | the **end of a voice call** (the voice cell's final `usage`, `hop.call_id`, `hop.engine`, `hop.session_id`), drawn by the set; the member's edge promotes `context.audience_set`, and the ask goes to the one surface of its channel (guarded on `context.channel_node` like `in_seed_ask`), whose curator hears it as `in_live_end` and answers with one `live_facts` (D58 live). Since [#1369](https://github.com/mmeyerlein/meclaw/issues/1369) |
| `in_export` | a demand for the stores this generation holds that the member cannot recompute: the session ledger of every keeper and, since #1659, the wall of every curator (`talky/curator`, `talky-chat/curator`, `cogny/curator`). Pure transit, no modifier — the lane is named the same on both sides. **Paired**: see `dump`. Since 2.1.0 (#475) |
| `in_import` | one part of such a document, for a generation that is already running. Same crossing, same pairing. WHICH generation a part belongs to is decided one level up, by the edge that addresses this assistant. Since 2.1.0 (#475) |
| `in_model` | a **model package** of the colony's `llm-registry` for ONE model cell of this generation, a params-only body addressed by `hop.subscriber` (the cell's full path). Only cells of the shell may reach into a member, and only onto a door the target hive declares (R-80-5), so this is the registry's one way in: the builder's push edges end on this path, never on a rim. This level hands each push to the rim that holds the cell it names (`hop.subscriber` matching `/<rim>/<cell>` or `/<rim>/curator/<cell>` at its end, for `./talky`, `./talky-chat` and `./cogny`), and that rim's own `in_model` door hands it on. A push that names no cell of this level takes no edge. A refusal comes back as `model_refused`. Since [#1616](https://github.com/mmeyerlein/meclaw/issues/1616) |

| out | what travels |
|---|---|
| `answer` | **what this generation said**, on its way back to the channel that asked. New in 2.0.0. The assistant does not know which channel it came from and must not: `context.channel_node` rode in on the turn and rides back out on the answer, and the member's own edge into `./channels` is what turns that name into an address (`context.channel`, the chat, rides along beside it — GH #522) |
| `partial` | a sentence of the answer while the surface's model still streams it (GH #1411): talky's `partial` lane, handed unchanged from `./talky` and `./talky-chat` to this rim, cumulative text, a prefix of the `answer` that follows, no `finish_reason`. Never from `./cogny`. Off as shipped: nothing travels until a set switches a surface model's `partial_unit` on; the member draws it to the channel `context.channel_node` names and to nothing else |
| `write` | a closed session as one write batch |
| `opened` | a conversation of `./talky` or `./talky-chat` began, out of that rim unchanged on the `write` edge (GH #1305): ONE per session generation, only when the surface's stamp knob `conversation_events` is `"1"`; hop `session_id`, `channel`, `channel_node`, `audience_set`, `opened_at`, `turn_id`, no text. cogny carries no keeper and sends none |
| `closed` | a conversation of a talky surface ended, right behind its `write` (GH #1305): only when the surface's curator writer knob `conversation_events` is `"1"`; hop `session_id`, `channel`, `channel_node`, `audience_set`, `opened_at`, `closed_at`, `reason`, `turns_person`, `turns_assistant`, `last_turn_id`, `degraded`, no text |
| `inner_silent` | an inner turn a talky surface answered with silence -- nothing went to the channel (GH #1305): hop `inner_source`, `turn_id`, no text; only when that surface's dispatcher knob `conversation_events` is `"1"` |
| `turn_write` | one finished turn per message, after every stored turn and every stored answer — never a batch (GH #298, ruling Q11) |
| `sidecar` | **one section** of the block the answer carried, one message per section, since 2.6.0 ([#607](https://github.com/mmeyerlein/meclaw/issues/607)). It is `extraction` grown a dimension: the same fence, opened with ```` ```sidecar ```` rather than ```` ```memory ````, holding ONE object with one key per section, cut up by the splitter inside `./talky` and stamped with `hop.section`. This level neither reads a section nor knows which ones exist — the sections a turn may carry are the OFFERS its answerers made, and an answerer may sit outside this generation entirely — so the lane leaves undivided and the MEMBER sorts it. It REPLACES `extraction`, which `talky@10.0.1` no longer has; the member still carries an `extraction` edge for a generation grown against an older surface |
| `answer_check` | the **sent answer** for the checker the member binds, since [#1255](https://github.com/mmeyerlein/meclaw/issues/1255): one message per section the splitter inside `./talky` or `./talky-chat` names in its knob `answer_check`, after the answer -- hop `{route, section, turn_id, section_written}`, body `{"messages": [], "section", "verify_answer"}`. Carried out of both surfaces unchanged, on the same terms as `sidecar` and never sorted with it: it holds the answer text, and a section on `sidecar` reaches every app of the member. Without the knob nothing travels; `./cogny` raises none |
| `stamp` | the **route stamp** of every turn for a reader the member binds, since [#1304](https://github.com/mmeyerlein/meclaw/issues/1304): one message per turn when the route cell inside `./talky` or `./talky-chat` has its knob `stamp_out` `"1"` -- body `stamp` = `{turn_id, session_id, channel, audience_set, path, intent, choices, duration}`, no text and no turn notes. Carried out of both surfaces unchanged. Without the knob nothing travels; `./cogny` has no route cell |
| `seed` | the answer to one `in_seed_ask` (`{messages: [{role, text}], est_tokens, judge}`, `hop.live`, `hop.session_id`, `hop.renewal_n` back, `context.call_id` set by the surface from the handle), for the voice channel's `in_seed`. Since [#1279](https://github.com/mmeyerlein/meclaw/issues/1279) |
| `live_feed` | the curator's feed after a closed duplex turn whose seed facts moved (`hop.section` `renew` with `hop.at_turn_end` `"1"`), for the voice channel's `in_advise`. Since #1279 |
| `live_facts` | the answer to one `in_call_end` (`{messages: [], live, session_id, seed_used, facts, delegations}`, `hop.live`, `hop.session_id` back, `context.call_id` set by the surface from the handle): what the call was given and what it delegated. Since [#1369](https://github.com/mmeyerlein/meclaw/issues/1369); named `call_facts` until D58 live ([#1482](https://github.com/mmeyerlein/meclaw/issues/1482)) |
| `verdict` | the stamp for the presenter's `in_verdict` -- the rim copy of a route stamp that carries the screen (with the route's `judge_context` `"1"` every one) and the screen judge's second stamp, which leaves only here. The member binds the presenter here, never to `stamp`. Since #1279 |
| `propose` | the curator's proposal out of a `clarify` question and its answer, in the form of affinity's `in_propose`. Since #1279 |
| `recall` | a memory read this turn needs. **One lane, two askers** since [#532](https://github.com/mmeyerlein/meclaw/issues/532): the surface and the reasoning core, each stamping `context.recall_caller` with its own name on the way out -- three since [#895](https://github.com/mmeyerlein/meclaw/issues/895), when the recipe drew the typed surface's road too |
| `brief` | the brief of a turn about its counterpart, for the member's `affinity`: raised by a surface's collector when its `brief_slots` is set and the turn carries `context.counterpart`, leaving on a v-lane with `context.brief_surface` stamped. The member stamps the asker. Since 2.9.0 ([#834](https://github.com/mmeyerlein/meclaw/issues/834)) |
| `error` | a normalised failure from anything inside this generation — the surface or the reasoning core. A **channel's** failure is no longer among them: since #454 the connector stands in the member's `channels` container and its failures leave beside this lane, one level up |
| `model_refused` | a model package pushed through `in_model` that a brain of this generation refused: its error, with the cell's path in `hop.refused_subscriber` and the model in `hop.refused_model`, out of the rim that holds the cell and through this level unchanged. The builder draws one edge from this path to the container the pushes arrive at, where the shell carries it on to the registry's `in_refused`. Since [#1616](https://github.com/mmeyerlein/meclaw/issues/1616) |
| `tool` | a `memory_recall` call one of this level's two brains made, on its way OUT to the member's memory ([#552](https://github.com/mmeyerlein/meclaw/issues/552)). It is the **one** tool name that leaves: everything else this level can answer it answers inside, at `./tools` or at `./cogny`, and a named edge beside the guarded default is what takes this one out. The member is the mandatory hop, because it is the level that stamps the round a recall is asked in. Since 2.5.1 the lane also names its connect points, `./talky` and `./cogny`, which is what lets a v-lane carry an app's tool call straight out of a brain rim |
| `schemas` | the menu tick of an occupant, on its way out to that same memory (#552). Inside the level the same question already reaches `./tools` and `./cogny`; this is the **third** answerer, and it lives outside because a memory belongs to the MEMBER and not to one of its generations. Since 2.5.1 it names the same two connect points `tool` does, and for the same reason — an app answering the menu tick is asked at the rim that ticks |
| `tool_result` | the answer of this generation's own tool hive, declared since 2.5.1 with `at: ["./tools"]` and **not** carried at this rim: both ends of a tool round are inside this level. The declaration exists so an app of the member may observe the answer as a fan-out v-lane out of `./tools` — what the app makes of a refusal or a build receipt is the app's business, because the lane carries everything the hive answers |
| `build` | a structural wish leaving this generation, or a manifest being submitted by whoever drafted it. The one lane on which a tool of this assistant reaches OUT of the assistant — declared rather than hidden, for the same reason `sandbox_union` exists one level down (GH #425) |
| `pack_ack` | the receipt one `in_pack` answers with — **three times** per pack since #877, once per occupant rim, and that is the fan-out's arithmetic rather than a defect (`./cogny` answers once for both of its brains). A caller here counts occupants, not packs; the sender reads its own delivery off `hop.pack_owner` and `hop.error_code`, which every receipt carries. Joining the two would need a cell at this level to hold them, and this level holds no state of any kind. Since 2.4.0 it rides the road it came in on: the same `"at"` connect points, one v-lane per rim, back out to whoever drew the corridor — a v-lane is judged at BOTH ends, so the level that vouches for the push vouches for the receipt too (#561). Since 2.1.0 (#458) |
| `export_done` | the keeper inside `./talky` wrote its whole session ledger itself and says where: `hop.seed_dir` (relative to the fence its store declares), `hop.export_hive`, `hop.export_of`, `hop.rows_written`. Carried out of this level unchanged. Since 2.5.0 ([#555](https://github.com/mmeyerlein/meclaw/issues/555)); since #1659 also every curator of the generation, for its wall (`hop.export_hive` its path, `cogny/curator` out of `./cogny`) |
| `dump` | the receipt of one applied import part (`hop.rows_written`, `hop.export_final == "1"` on the last). Since #555 that is all this lane carries. **Drain it with a PLAIN `hop.route == 'dump'` test** — an edge that also tested a second hop key reads as no drain under the `required_drains` probe. The member does exactly that and carries it out of the level. A refusal never travels here: the surface normalises a porter refusal into `error` before it reaches this level. Since 2.1.0 (#475) |
| `run_answer` | the end of a run, `at: ["./cogny"]`: the brain's `answer`, `error` or `model_refused` of a turn with a non-empty `context.run_id`, onto the cell of the app that handed the run. Docks at the brain and never reaches this rim (§ *A run*) |
| `run_tool_result` | a tool result of a run, `at: ["./tools"]`: a tap beside `./tools -> ./cogny`, onto the same cell. Docks at the tool hive (§ *A run*) |

**GH #552 moved four.** Until `assistant@2.5.0` the memory road crossed this level
only as `recall` / `in_bundle` — the AMBIENT leg, fired once per turn before the model
has seen it. The deliberate lookup, the one a model makes by name, was answered inside
`talky`'s own collector against a schema that template had typed by hand. It is the
member's memory's now: `tool` and `schemas` leave here, `in_tool` and `in_menu` come
back, and the level's job on that road is to remember which of its two occupants asked
(`context.tool_caller`, stamped on the way out, read by the two entry doors). Two traps
worth naming, because both are silent: `./cogny -> ./tools` had to become a `default`
edge in the same act — a named `memory_recall` edge beside an unconditional one delivers
every core tool call **twice** — and the `schemas` question now reaches **three**
answerers, which the menu merge of #529 carries because it keys its store table on
`tool_answerer`.

**GH #464 moved no lane at all.** `talky` and `cogny` each grew `schemas` out and
`in_menu` in, and neither crosses: `./tools` consumes the request and supplies the answer,
both inside this level, exactly as it does with `tool_call` / `tool_result`. So the
boundary was unchanged and the level carried four more edges instead — see *Two edges to
the tool surface*. **GH #529 is the same rule applied a second time**: the surface's
`schemas` also reaches `./cogny` and the core's `tool_schemas` comes back, both consumed
inside this level, so the boundary stands still again and the level carries two more
edges — see *The two answerers*. **GH #530 removes one**, the `ask_memory` errand, and an
errand name is an edge CONDITION rather than an address, so nothing a caller out here can
do is lost either. GH #475 is the opposite case and adds three: nothing inside this level
consumes `in_export`, `in_import` or `dump`, so all three cross, and the sessions of a
generation stop being the one thing a rebuilt member came back without.

Four pairings are declared in `params.required_drains`, all in the **lane**
form: `in_turn → error`, `in_pack → pack_ack`, and — since
#475 — `in_export → dump` and `in_import → dump`. A parent
that sends turns in and does not take the failures back has built a generation
whose every failure is a dead letter; a pack
answers unconditionally, and a push whose receipt nobody takes leaves the
sender with a `sent_at` stamp for a delivery nobody can confirm; and an export
nobody drains is a walk that read the whole session ledger for nothing, while an
import receipt nobody takes is the only positive signal a transfer had.

**`in_turn → answer` is deliberately not a third pairing.** The answer's consumer
is a channel of the *member*, one level up, and an assistant instantiated before
its person has a channel is a legitimate intermediate state. The obligation is
real, but it is the member's: the member level ships the edge
(`./assistants -> ./channels` on `answer`) that discharges it, plus the guarded
default that catches an answer naming no channel.

### One hive, two askers (#532)

`recall` and `in_bundle` are **one** lane pair and always were. What
[#532](https://github.com/mmeyerlein/meclaw/issues/532) changed is that both occupants may use it: the conversation
surface and the reasoning core ask the same memory — the member's, because two
generations of one person must know the same person (GH #122) — and each gets
**its** answer back.

The mechanism is a reply-to token that changes compartment on the way home.

| where | what happens |
|---|---|
| `./talky -> .`, `./talky-chat -> .` and `./cogny -> .` on `recall` | the asker stamps `context.recall_caller` with its own name, `'talky'`, `'talky-chat'` or `'cogny'`. **Stamped, never defaulted** — the core's answer re-enters the surface on `in_advice` carrying the core's whole context, so a leg that only wrote the token when it was missing would post its own bundle through the core's door |
| the member, the `assistants` container, the memory hive | carry it untouched. Context is the only compartment that survives a hive: the `recall` cell forms its own hop (GH #411) |
| `./recall -> .` on `bundle` and on `reject`, inside the hive | hand it back on `hop.recall_caller`, off the context the question came in with |
| `. -> ./cogny` on `in_bundle` | the core's door, guarded on that **hop** key |
| `. -> ./talky-chat` on `in_bundle` | the typed surface's door, guarded the same way (since [#895](https://github.com/mmeyerlein/meclaw/issues/895)) |
| `. -> ./talky` on `in_bundle` | the **default**, so an absent, empty or unknown token lands where every bundle landed before |

Why it has to arrive on the hop rather than stay in context: the template gate
probes a door with a bare `hop.route` and an **empty** context compartment, so a
door guarded on context alone can never fire under it and is condemned
(`crates/meclaw-cells/tests/misc_2/gh173_shipped_hive_contracts.rs`). The inward
carve-out of W7-R1 (GH #286) is written for exactly this shape — a door reading a
hop key the probe cannot carry.

It is the arrangement this level already uses one door over: `context.tool_caller`
is what tells the surface's and the core's tool results apart on their way back
from `./tools`. The round trip is proven end to end, in both directions and twice
at once, in `crates/meclaw-cells/tests/assemble/gh532_two_askers_one_hive.rs`.

**Nothing an instance wires changes.** The container's `in_bundle` edge, this
level's `recall` exit and every shipped grow recipe keep working byte for byte,
and a bundle that carries no token still reaches the surface.

### Two legs, and only one of them is a tool (#535)

The pair above is used **twice by the surface alone**, and the two uses are not the
same question:

| leg | when | knob |
|---|---|---|
| the **ambient** leg | before the brain is called, every turn | `memory_tier` at the surface's curator (`curator/push`, on the collector until [#1658](https://github.com/mmeyerlein/meclaw/issues/1658)) — `"1"` for the surface since [#535](https://github.com/mmeyerlein/meclaw/issues/535) |
| the **tool** `memory_recall` | when the model asks for it by name | no knob at all since [#552](https://github.com/mmeyerlein/meclaw/issues/552): the member's own memory declares the tool and answers the call, and this level draws the four edges that reach it |

`curator@` ships `memory_tier` empty and `talky` leaves it that way (its curator then answers each round with an empty leg at once), which is
right for a `talky` standing on its own: no hive stands beside it, so a per-turn
`recall` would leave for an address nobody wired. This level is the other case
and the **only** place that can know it — it is instantiated into a member that
has a hive, and the member's edges already carry `recall` up and `in_bundle`
back down. Until the knob was set, a whole generation remembered only when its
model decided to ask, and the half whose job is to answer fast paid a second
round trip for what a cheap leg puts in front of the first call.

So the value stands on the ref marker in `talky/config.json`, as
`override_params["curator/push"].memory_tier` (since [#1658](https://github.com/mmeyerlein/meclaw/issues/1658): the curator asks when the round opens; the collector only gathers the leg), beside the two overrides
that are there for the same reason and no other — the surface's model
([#516](https://github.com/mmeyerlein/meclaw/issues/516)) and its declared tool
list ([#529](https://github.com/mmeyerlein/meclaw/issues/529)). All three say one
kind of thing: a fact about the **composition** that the referenced template
cannot know. Neither occupant moves.

The reasoning core keeps `memory_tier` empty, and that is the split rather than
an omission: a problem solver asks about a time range or a session on purpose and
is not handed a bundle before it has read the question (`cogny@4.4.0`,
[#528](https://github.com/mmeyerlein/meclaw/issues/528)).

**The audience gate needs nothing new.** `memory-hive`'s `in_query` refuses a
request without `context.audience_now` and `context.channel` rather than
answering an empty bundle — and the member's own `./assistants -> ./memory-hive`
edge derives `audience_now` from the `audience_set` the ingress screened onto the
turn, on the very edge the tool call already travels. Worth stating because since
[#533](https://github.com/mmeyerlein/meclaw/issues/533) a refusal comes back to
the collector as `in_bundle`: a missing key would be a silently short bundle, not
an error, so the path is asserted rather than assumed
(`crates/meclaw-colony/tests/gh_3/gh535_the_surface_carries_its_ambient_memory_leg.rs`).

### The third leg of a turn: the brief (#834, since 2.9.0)

A turn on a channel with many counterparts -- a peer channel, a room -- needs what the person's
record says about the counterpart: may this agent speak to them at all, and in which tone.
Until 2.9.0 nothing in a turn asked; the brief is now the THIRD leg of a turn, beside the window
and the ambient memory leg, and it is wired exactly like the memory road:

| leg | when | knob |
|---|---|---|
| the **brief** | before the brain is called, on a turn that carries `context.counterpart` | `brief_slots` -- `["peer", "channel"]` on BOTH surface ref markers |

The collector raises `brief` at the turn's opening; it leaves the surface on a v-lane (this level
declares `brief` with `at: ["./talky", "./talky-chat"]`), the member stamps the asker
(`'agent:' + context.assistant`), the turn and its own reply-to token and hands it to
`affinity` as `in_brief`; the answer -- or the error, as an empty leg -- comes back as
`in_briefing` on the mirror v-lane and reaches the brain as a synthetic `affinity_brief` tool
pair. Each surface stamps `context.brief_surface` with its own name on the way out; the member
hands it back on the hop, the door to `./talky-chat` is guarded on it and the door to `./talky`
is the default.

**Why the knob is on BOTH markers, and why a lock says so.** The brief leg has no deadline: it is
a leg of the turn's opening, and the turn waits for it. A surface whose knob is on and whose
road is missing waits for its brief on every turn with a counterpart, for ever -- so the knob is
set where the road is drawn, the recipe draws it for both surfaces (as it draws the memory road
for both since [#895](https://github.com/mmeyerlein/meclaw/issues/895)), and `both_surfaces_of_the_assistant_set_brief_slots` pins the two markers
together. A turn without a counterpart asks nothing and waits for nothing. The reasoning core
keeps the knob empty: it is consulted, never addressed by a counterpart.

### Where the lanes come from

*A level declares the union of the lanes its occupants ship, minus the lanes a
sibling inside the level consumes itself.* Derived from the `talky` at `./talky`, the
`cogny` at `./cogny` and the `tools` at `./tools`, each at the version its `because` names. **One**
subtraction since 2.5.0, and it is a lane an occupant really ships:

- **`tool_call` / `tool_result`** — the tool surface's own pair, both ends
  inside.

`answer` was one until 2.0.0, and `tool` and `in_tool` until 2.5.0. That is the
derivation rule doing its work twice: #454 moved the connector out of the level, so
`answer` crossed; #552 moved the `memory_recall` ANSWERER out of it, so one tool
name leaves on `tool` and its result comes back on `in_tool`. Everything else on
`tool` is still consumed inside by `./tools`, through the guarded default below —
a lane can cross for one name and stay inside for the rest, and the named edge
beside the default is what says which.

`in_thread_call` is gone from the library since
[#889](https://github.com/mmeyerlein/meclaw/issues/889), and `in_memory_call`
since `talky@5.0.0` — the memory answers that call now
([#552](https://github.com/mmeyerlein/meclaw/issues/552)).

`sidecar` routes **upward**, to the member's memory hive for its `memory`
section, exactly where `talky`'s own recipe sends it — two edges, never one. The
assistant grows no memory of its own: under GH #122 the memory belongs to the
member, and a second store would force the writer to pick a store before the
sidecar has run. It goes to the member rather than to any of the sections'
readers, for the reason that makes it one lane instead of several: a
section is an OFFER, and an offer can be made by an app of the person standing
outside this generation entirely. This level would have to be re-wired every time
a person installs an app if it sorted the block itself, so it does not sort it —
it carries the sections out undivided and the member decides which door each one
goes through ([`../member/README.md`](../member/README.md) § *What transits
`./apps`*).

`crates/meclaw-cells/tests/misc_3/gh302_assistant_wires_channels_once.rs` reads
`templates/talky/config.json`, `templates/cogny/config.json` and
`templates/member/config.json` off the tree and fails until this level moves with
them; `§ the_boundary_matches_the_member_this_level_is_instantiated_into` is the
half that admits no drift between this contract and the member's.

## A run

An installed app may hand a brain of this generation a **run**
([#981](https://github.com/mmeyerlein/meclaw/issues/981)): one turn whose tool
results and end the app hears. The app declares `runs: {at, brain}` (builder
README § *An app is a declaration*), and its installation draws the whole road;
three pieces of it touch this level, which declares two and draws none.

- **The door is not this level's.** The run enters the brain's rim directly,
  on ONE edge the app's installation draws at the member
  (`./apps/<app> -> ./assistants/<generation>/cogny`), `run_turn` restamped
  `in_turn` with the routing budget restored -- a door like the consult, one
  model call on the core's side. This level draws no edge for it and declares
  no lane: an entry lane here would have to be one an occupant takes, and the
  brain takes the run as the `in_turn` it already accepts. The edge carries no
  `lane` either -- its other end sits in the member's app container, which
  declares no contract to dock at. The context the door writes is the builder's word, not the app's: `run_id`,
  `run_app`, `run_chain` (the run's place in its causal chain; the door
  passes at most 16 runs of one chain, GH #82), `session_id =
  run:<app>:<run_id>` (one session per run and app -- this level holds no run
  state), the generation, the member's round in `audience_set`, `audience_now`
  and `turn_round`, and an empty `speaker`. `run_id`, `run_app` and
  `run_chain` are stamped keys: no edge of an app writes them. `consult_class = 'run'` is a label; the first tool call deletes it.
- **The end.** The run's `answer` -- or `error`, or `model_refused` -- leaves
  the brain's rim on the v-lane `run_answer` straight to the app's cell. The
  four edges that carry a core's `answer` and `ask` to the surfaces carry no
  turn with a non-empty `context.run_id`: a run is keyed on `run_id`, never on
  `consult_class`, and it never reaches a surface.
- **The tool results.** `run_tool_result` docks at `./tools`: a tap beside
  `./tools -> ./cogny`, so the tool hive's result reaches the brain AND the
  app. The results that enter this level on its rim (`in_tool`, from the
  member's holders) are tapped one level up, on the member's own edges that
  hand them down.
- **The tool's name.** Every edge a brain's tool call leaves by -- the three
  default edges onto `./tools` and the edges that hand `memory_recall`,
  `file_*`, `object_*` and `lib_*` calls out of the level -- stamps
  `context.called_tool` with the call's `hop.tool_name`, beside
  `tool_caller` ([#995](https://github.com/mmeyerlein/meclaw/issues/995)).
  The context rides through the answerer unchanged, so every tap of a run
  writes `tool_name` on its `run_tool_result` -- the answerer's own
  `hop.tool_name` when it writes one, else this stamp. The file space, the
  library and the object hive write none on their results; without the stamp
  an app heard their results nameless.

`context.run_id` survives every edge of a tool round: no `delete_context` list
of this level names it (`crates/meclaw-cells/tests/misc_8/gh981_run_id_survives_the_tool_path.rs`).

## Two edges to the tool surface, and neither names a tool

```json
{"from": "./talky", "to": "./tools", "default": true,
 "condition": "has(hop.route) && hop.route == 'tool'",
 "modifier": {"set_hop": {"route": "'tool_call'"},
              "set_context": {"tool_caller": "'talky'"}}}
```

and, since GH #464, one more that is a LANE rather than a tool:

```json
{"from": "./talky", "to": "./tools",
 "condition": "has(hop.route) && hop.route == 'schemas'",
 "modifier": {"set_hop": {"route": "'in_schemas'"},
              "set_context": {"tool_caller": "'talky'"}}}
```

The first is the **#286 + #283 win, measured.** The exclusion this replaces named
every tool on the live tree — nine terms, hand-kept in sync with nine positive
edges. #286 put the tool surface behind one contract, which reduced it to two
errands that are not tools at all. #283's guarded default removes the last two:
the consult errands stay **ordinary** conditioned edges on `hop.tool_name` (two
of them until #530 retired `ask_memory`, one since),
so a consult fires a regular edge and the default stays silent, while a real tool
call fires nothing regular and the default carries it. **Nothing on this edge
names a tool or an errand any more, and adding a tool touches nothing here.**

The second is the request half of `schemas` / `in_menu`: the surface asks the tool
surface for the declarations of the tools its own template declares
(`templates/talky/README.md` § *The menu is asked for*), and the answer comes back
on `tool_schemas`, renamed to `in_menu` and steered by the same `context.tool_caller`
a tool result is steered by. It is an **ordinary** edge, not a second default — two
defaults out of one sender would compete for every message nothing regular carried —
and it names no tool either: what it carries is the caller's whole declaration, and
adding a tool to the hive touches nothing here. The core draws the same pair for
itself, which is why the tool surface is reached from two senders and answers each on
the token it was asked with — and since #529 the surface's `schemas` reaches a second
ANSWERER as well, `./cogny`, whose reply is merged rather than substituted. See *The two
answerers, and the menu that is their union*.

The `tool_caller` value is a **token, not a path** — the return edge tests
`context.tool_caller != 'cogny'` and never resolves the other value against the
tree. It is renamed with the node it names, every time: `'channels'` until
2.0.0, `'surface'` until 2.3.0, `'talky'` now. A discriminator that outlives the
node it is named after would be the one word in this file that has to be read
historically, and nothing else here does.

> **Suppression is per SENDER.** If *any* regular out-edge of `./talky` fires,
> the default is silent. Every other edge out of `./talky` is conditioned on
> something a `tool` message does not carry — the outward lanes, the one errand by
> name, and the two `schemas` asks — and there is **no unconditional tee**. If this set ever
> grows a logger, a tap or a mirror without its own route condition, the tool
> surface goes dark for every call. The requirement is written into the config's
> own `because` and gated by
> `no_regular_out_edge_of_the_channels_level_is_unconditional` in
> `gh302_assistant_wires_channels_once.rs`.

The two callers of the one tool surface are told apart on the way back by
`context.tool_caller` — context, not hop, because the hop decays at the next cell
and the answer comes back through two of them.

### The consult edges

Written exactly as `cogny`'s own recipe prescribes, and both read the **lane
before the discriminator** (driver ruling W7-R4): an answer travels back through
the very path the dispatch left from, and a door that asks only about
`hop.tool_name` hands an answer to its own sender until the TTL runs out.

**A third consult edge, `./talky -> ./cogny` on `consult`** (GH #1247): a turn talky's route cell stamped `complex` or `research`, handed by talky's curator straight to cogny without a call of talky's voice model. It is restamped `in_turn` with `context.consult_id` and `context.consult_class` from the hop and drops the turn id and the tool scope like the other two; the answer travels back on their way to `in_advice`. `./talky-chat -> ./cogny` carries the same edge, so both surfaces keep one rim.

**Both consult edges drop `context.turn_id`** (since `2.8.1`,
[#728](https://github.com/mmeyerlein/meclaw/issues/728)). The core's rounds are the core's: it
mints their ids, so two `consult_cogny` calls in one bundle are two rounds of the core instead of
one key meeting its own fan-in guard. Before it is dropped, the asker's turn id rides on as
`context.consult_turn` (all six edges into `./cogny`, GH #1658): the core keys its round
`<consult_turn>:<tool_call_id>`, because a provider that leaves its call ids empty gets them
filled by index, and every consult of a session would then ask as `call-0`. The return is correlated by `consult_id` alone: the
surface's collector finds the member turn that asked on the `depart` row it wrote when the
consult left, and the answer carries that turn as `hop.turn_id`. How long an answer counts as
part of that turn is `late_after_ms`, set at its default of 30000 on BOTH ref markers
(`./talky`, `./talky-chat`) under `override_params."collector/assemble"` -- a hive param would
reach no child cell, and it is a decision about this assistant. Past it the answer says
`hop.late = "1"`; a voice call after a turn change drops it.

**`consult_cogny` belongs in the talky dispatcher's `handoff_tools`**
(GH #372). It is not a synchronous tool call: an advisor's answer arrives as its own
turn, and a consult wired as a tool call strands the round. Since
[#894](https://github.com/mmeyerlein/meclaw/issues/894) this level sets it, on both ref
markers under `override_params.dispatcher` -- `async_tools` and `handoff_tools` are
`["consult_cogny", "reply_to_consult"]` -- instead of leaving it to an instance: a level
that routes an errand and does not declare its class ships a surface whose dispatcher sets
no `consult_id` and whose fan-in waits for an answer that arrives as an advice.
Since GH #1312 `handoff_tools` also names the family `consult_*`: the handoff offer of an
app (`templates/builder/README.md` § `install_app`) is installed after this level stands,
and its `consult_<x>` is a handoff on both surfaces without a second list.

**The core asks back, and the surface replies (#894).** A core that cannot finish an
errand without something only the asker knows calls `ask_requester`; `./cogny` sends it
out on `ask` as one sentence, `the core asks: <question>`, and two edges carry it to the
surface that consulted -- split on `context.channel_node` exactly like the advice -- as
`in_advice` with `consult_id` promoted and `col_phase` cleared. The surface answers from
its conversation or asks the person, and then calls `reply_to_consult` with the consult's
id; two named edges carry that call to `./cogny` as `in_turn`, the way the consult itself
travels (`turn_id`, `tools_allow` and `tools_deny` dropped, `consult_class` `'reply'`).
The reply is a handoff too, so it leaves a departure of its own and the core's answer
comes back in the turn the person gave the answer in, however late that was. The QUESTION
is keyed to the consulting turn like any advice: on a voice call a question that arrives
past `late_after_ms` after the caller has moved on is dropped by the voice, as a late answer
is, and the consult stays open in the surface's `system.consult` until the model of a later
turn replies under its id. All three declarations are the core's
(`templates/cogny/README.md`).

**RETRACTED: the second errand, `ask_memory`** (GH #124 — retired in #530). Up to 2.1.0
this level drew a second `./talky -> ./cogny` edge on that name, setting
`context.consult_class` to `'lookup'` so the core would pick its fast brain. The edge is
gone, the name is gone, and an instance whose charter still offers it offers a tool no
edge carries. The reason is a thing only this level can see: at the time that edge was
drawn **the core had no memory leg at all** — `cogny` ships `memory_tier` empty, so
nothing assembled a bundle for a turn of the core — and a memory errand therefore reached
a brain with no memory to answer it from. The surface HAS one, one hop away, through the
`memory_recall` its own collector serves. The boundary outlives that reason: a lookup
routed through the core costs a whole extra TURN — the errand leaves, the round it left
behind ends, and the answer comes home later to be said again in the surface's voice —
against one tool call answered inside the round the person is waiting in. So the class
boundary survived the retraction and stopped being a name the model picks: **a fast memory
question the surface asks itself; a synthesis, a time series or anything multi-step comes
here as `consult_cogny`, and the answer arrives as its own turn.** The copyable charter paragraph lives in
[`../talky/README.md`](../talky/README.md) § *The one errand, and the memory question
that is not one*.

**`consult_cogny` takes `question` AND `context`, both required, and the asking side
filters nothing** — the answering side is the one that knows what its window holds, and a
filter on the asking side is a second curator working with less information.
`context.session_id` travels on the errand as persistent context and **must not be
promoted on this edge**: a dispatcher's tool emission carries no `hop.session_id`, so a
`set_context` reading it would FAIL, and a failed modifier skips the edge — which kills
every consult silently. The config's own `because` says so beside the edge.

### The two answerers, and the menu that is their union (#529)

`consult_cogny` is **not a tool of any hive.** It is an errand this level routes, from
`./talky` to `./cogny`, and the tool surface has never had anything under that name.
Only the side that ANSWERS a name can declare it — which is why its schema used to be a
hand-typed row in the surface's brain, and why #464 lost it: that issue replaced the
hand-typed menu with an asked-for one, and the row went with the thing it replaced. The
generation was left offering a charter that named a tool its menu no longer carried.

So the surface's `schemas` tick now reaches **both** occupants, and this level draws the
second pair:

```json
{"from": "./talky", "to": "./cogny",
 "condition": "has(hop.route) && hop.route == 'schemas'",
 "modifier": {"set_hop": {"route": "'in_schemas'"},
              "set_context": {"tool_caller": "'talky'"}}}
{"from": "./cogny", "to": "./talky",
 "condition": "has(hop.route) && hop.route == 'tool_schemas'",
 "modifier": {"set_hop": {"route": "'in_menu'"},
              "set_context": {"tool_answerer": "'cogny'"}}}
```

Both `schemas` edges out of `./talky` are **ordinary** and both fire for one message:
the tick asks every answerer at once. `context.tool_answerer` is the mirror of the
`context.tool_caller` the request already carries — the caller says who asked so the
answer comes home to the right occupant, the answerer says who answered so the collector
can MERGE the two halves instead of overwriting one with the other. The two
`./tools -> X` return edges set it to `'tools'` for the same reason.

Why it has to be a merge: the collector writes the menu with `$replace`, so before #529
the second answer would not join the first, it would delete it, and the two answerers
would take the menu away from each other on every tick forever. Since `collector@3.4.0`
each answerer's last submenu is one row of the collector's own store, keyed by that name,
and every answer rewrites the union. `hop.menu_unknown` is computed against the MERGED
menu, so **a name one answerer has nothing under is not a finding when another delivers
it** — the hive has nothing under `consult_cogny`, the core has nothing under the search
tools, and neither of those is a defect.

**The declared list is this level's, for the same reason the model is (#516).** It stands
on `talky/config.json` as `override_params["collector/assemble"].tools` and reads
`["web_search", "web_fetch", "consult_cogny", "reply_to_consult", "memory_recall",
"history_search", "history_read", "history_outline"]` -- the last three answered inside each
surface by its own curator (GH #893). Standalone a `talky` declares its two search tools and
those three, and is right to — there is no core beside it to consult, so the errand is not
its to name. The list is written out in full rather than appended to, because an override
replaces a param and not the elements of a list.

## The measured fan-in, and what actually moves it

#303 counted **14** edges between the channel level and its siblings on the live
tree — the reasoning core, four tool cells, the drain, the sink, and the
assistant itself. This template draws **61** around `./talky` today, and #454
moved none of them, only the node they are drawn around; what has moved the number
since is a LANE each time, never a channel and never a tool:

```
22 . -> ./talky             the entry lanes that reach the surface, the memory's
                            two answers among them since #552, the mutation
                            receipt since #553, the voice model's own
                            delegation since 2.8.0, the renewed duplex
                            session since #896, another hive's pin (#916)
                            an observer's stats question (#926),
                            a push candidate and an app's ledger read (#949),
                            another hive's notes (#1303), and the
                            voice's partial, a contribution to a
                            target's section and the seed's ask and line
                            (`in_delta`, `in_part`, `in_seed_ask`,
                            `in_seed_line`, #1279; all but the
                            contribution guarded on
                            `context.channel_node`), and the
                            end of a call (`in_call_end`, #1369, guarded
                            the same way), and a superseded
                            delegation (`in_delegation_cancel`, #1587),
                            and a model package (`in_model`, #1616)
23 ./talky -> .             the exits it produces, the memory road's two among
                            them since #552, the keeper's own completion
                            word since #555, `sidecar` where `extraction`
                            stood until #607, the `file_` tools (#908), the
                            curator's stats answer (#926), the things a
                            curator saw, `thing_seen` (#949), the `lib_`
                            tools (#950), the `object_` tools (#951), and
                            the sent answer for its checker,
                            `answer_check` (#1255), the route
                            stamp, `stamp` (#1304), and the seed, the
                            live feed, the presenter's verdict and the
                            clarify proposal (`seed`, `live_feed`,
                            `verdict`, `propose`, #1279), and what a
                            call carried (`live_facts`, #1369), and a
                            sentence while the model streams (`partial`,
                            #1411), and a refused model package
                            (`model_refused`, #1616)
4  ./talky -> ./cogny       the consult errand and its reply by name (#894), the
                            curator's own consult (#1247), and the schemas ask (#529)
2  ./talky -> ./tools       the guarded default, and the schemas request (#464)
3  ./cogny -> ./talky       the advice coming back, the core's question back (#894),
                            and the core's own menu half (#529)
2  ./tools -> ./talky       the tool result, and the declarations (#464)
```

The `./talky -> ./cogny` pair is **not** two errands. It was, up to 2.1.0 —
`consult_cogny` and `ask_memory` — and #530 retired the second name while #529 put a
`schemas` ask in its place, so the count stood still while both of its halves changed.

Since 2.7.0 twenty-two of them are drawn a second time around
`./talky-chat`, and since 2.8.1 all of them are, twenty-seven since #896, twenty-nine since #894, thirty since #908, thirty-one since #916, thirty-three since #926, thirty-four since #950, thirty-seven since #949, thirty-eight since #951, thirty-nine since #1247, forty since #1255, forty-one since #1303, forty-two since #1304, fifty since GH #1279, fifty-two since #1369, fifty-three since #1411, fifty-eight since #1479: the table above reads identically
with the other name in it. The four TRANSFER edges — `in_export` and `in_import` in,
`export_done` and `dump` out — joined last, because until `session-keeper@2.2.2` two
keepers could not be told apart on them; see *One talky per channel* above.
`every_edge_around_the_one_talky_has_a_twin_around_the_other` derives both halves from the
file rather than from this sentence.

Thirty-four more edges do not touch either keeper at all — since #1479 `./cogny -> ./followup` twice (the `memory` branch and the receipt), `./followup -> ./cogny` twice (`in_note_held`, and an `in_note` that names no hearing surface) and the two between `./followup` and its store; `./cogny -> ./tools` twice and
`./tools -> ./cogny` twice (the same two lane pairs, drawn for the core), `./cogny -> .`
twelve times (`error`, since #552 the memory road's `tool` and `schemas`, since #908 the `file_` tools, since #916 the core's own `sidecar`, since #926 its curator's `stats`, since #949 `thing_seen`, since #950 the `lib_` tools, since #951 the `object_` tools, since #1616 a refused model package, `model_refused`, and since #1659 the curator's transfer receipts `export_done` and `dump`),
`. -> ./cogny` ten times (the two answers coming back, on one edge guarded by
`context.tool_caller`, the mutation receipt since #553, another hive's pin since #916, since #926 a stats question whose `hop.stats_role` names the core, and since #949 a push candidate and an app's ledger read whose `hop.organ` names the core, since #1303 another hive's notes, and since #1616 a model package whose `hop.subscriber` names a cell of the core, and since #1659 `in_export` and `in_import` for the core's curator), `./tools -> .` on
`build`, and `. -> ./tools` on `in_build_result` — which makes **one hundred and fifty-six**
for the level. The three `in_note` edges of the rim lane (#1303), `. -> ./talky`, `. -> ./talky-chat` and
`. -> ./cogny`, restore the budget (GH #1727): a note comes at the end of a long trace and reached a
curator with 5 left. Nothing answers a note and nothing of this generation carries one back to its
level, so the door cannot circle; the `./followup` edges that hand a held note on do not restore.
The one that moved last is `./talky -> .`: it carried `extraction`
until 2.6.0 and carries `sidecar` now, since #908 it carries the `file_` tools
as well, since #926 the curator's `stats`, since #949 `thing_seen`, since #950 the `lib_`
tools, since #951 the `object_` tools and since #1255 `answer_check`, since #1304 `stamp`, since #1279 `seed`, `live_feed`, `verdict` and `propose` and since #1411 `partial`, which is why the exits row above counts twenty.
`in_build_result` is the only entry lane that does *not* reach the surface: it
belongs to the tool round that asked, so it is delivered to `./tools` directly.

### The sessions leave, and come back (#475)

The one store this generation holds that the member cannot recompute is the session
ledger inside each talky — the table that decides whether a conversation continues or
starts at zero. It has had a transfer lane since `session-keeper@2.1.0`, and for one
release nothing above it forwarded one, so a member rebuilt from its own export greeted a
person it had been talking to for a year as a stranger. Three edges of this level close
that per talky, and all of them are pure transit (shown for `./talky`; `./talky-chat`
carries the same set with its own name in the import guard, and `export_done` leaves beside
`dump`):

```json
[
  { "from": ".", "to": "./talky",
    "condition": "has(hop.route) && hop.route == 'in_export'" },
  { "from": ".", "to": "./talky",
    "condition": "has(hop.route) && hop.route == 'in_import' && (!has(hop.import_hive) || hop.import_hive.startsWith('talky/'))" },
  { "from": "./talky", "to": ".",
    "condition": "has(hop.route) && hop.route == 'dump'" }
]
```

**No modifier, and that is a requirement rather than a style.** `in_export` and
`in_import` are named the same on both sides of every boundary they cross, so a `set_hop`
here would rename a lane onto itself — and it would hide the pairing from the drain probe,
which runs the described hop through the real edge evaluator.

**This level reads no part.** What may leave is the keeper's own walk; the document format
is the keeper's; the idempotency of a repeated part is the keeper's probe. And a refusal
never reaches this boundary as a refusal: the surface normalises a porter's `reject` into
one `error` beside every other failure of the generation, which is why `dump` carries only
parts and receipts.

**Which generation a part belongs to is the member's question, not this level's.** The
container above addresses this assistant on `context.assistant`, exactly as it does for a
turn — see [`../member/README.md`](../member/README.md) § *The export, and the one cell
this level owns*.

**A second channel still adds no edge here.** That was #303's ruling and it is
now true in the strongest possible sense: a second channel is a node in
`<member>/channels` and two edges of the *member's*, and this level does not
learn about it. A turn from any channel arrives on the same `in_turn` door, and
the answer leaves on the same `answer` lane with `context.channel_node` telling
the member where to send it back.

## Instantiating

One `add_nodes` into a member's `assistants` container, with the transit lanes in
the same mutation. The hive is an island until an edge crosses into it. **Nothing
comes afterwards.**

```json
{"scope": "<member>",
 "ctx": {"model": "<the reasoning core's model>",
         "model_surface": "<the conversation surface's model>"},
 "diff": {
  "add_nodes": [{"name": "assistants/scribe", "template": "assistant@4.1.5",
                 "override_params": {"cogny/brain": {"temperature": 0.2}}}],
  "add_edges": [
    {"from": "./assistants", "to": "./assistants/scribe",
     "condition": "has(hop.route) && hop.route == 'in_turn' && has(context.assistant) && context.assistant == 'scribe'"},
    {"from": "./assistants/scribe", "to": "./assistants",
     "condition": "has(hop.route) && hop.route == 'answer'"}
  ]
}}
```

**`ctx` is not optional, and it carries TWO model keys.** Both occupants
substitute a model id, and the mutation door resolves those against
the declaration's own `ctx`, not against the colony's environment. Which key
reaches which brain is the level's own decision and it is drawn on the ref
markers, not left to the occupants:

| key | reaches | declared by |
|---|---|---|
| `model` | `cogny/brain`, the reasoning core | inherited from `cogny` |
| `model_surface` | `talky/brain`, the conversation surface | **this level**, [#516](https://github.com/mmeyerlein/meclaw/issues/516) |

It was THREE up to 2.1.0. `model_fast` reached the core's fast brain, the lane the retired
`ask_memory` errand chose; `cogny` dropped that brain with the errand, and an
instantiation that still passes the key is not refused, it is ignored.

`model_surface` exists because `talky` and `cogny` both read `ctx.model` in their
brain and both are right to: standalone, each is THE agent of its instantiation.
Composed into one level they meet ONE flat `ctx`, so both brains resolved the
same key and the conversation surface ran the reasoning model — every turn paying
core latency for the half whose whole job is to answer fast, with nothing in the
tree saying so. The level draws the distinction on `talky/config.json`
(`override_params.brain.model`, the `override_params` a `ref` has carried since
GH #277) and declares the key STRICT, so a mutation without it is refused rather
than silently collapsing the split again. Neither occupant moved.

A mutation without
`"ctx": {"model": "...", "model_surface": "..."}` is refused
with `requirement_missing` before a single node lands. `override_params` is the
other half and answers a different question: `ctx` says what the template
DEMANDS, `override_params` says what this generation prefers — and a mutation's
own `override_params` still wins over the ref marker's, param key by param key,
so a generation that really wants one model everywhere can still say so
explicitly.
[`../../examples/organism/grow-assistant.json`](../../examples/organism/grow-assistant.json)
carries both, and is the copy to read before writing one by hand.

Those two are the **addressing** pair and the mutation needs the rest of the
lanes as well: one edge down for `in_build_result`, and one edge up for each of
`write`, `turn_write`, `sidecar`, `error`, `build` and
`dump` — the outward lanes that are not `answer` and not `recall`. Plus the two transfer lanes
downward (`in_export` and `in_import`, both guarded on `context.assistant`: a
member with two generations has two session ledgers, and they are not one
document).

`stamp` needs no edge until a surface's route cell has `stamp_out` `"1"` (`override_params` on
`talky/route` or `talky-chat/route`, [#1304](https://github.com/mmeyerlein/meclaw/issues/1304)); then the parent draws it from
this level's path, or every turn dead-letters one message.

`answer_check` needs no edge until a surface's splitter names a section in its knob
(`override_params` on `talky/splitter` or `talky-chat/splitter`,
[#1255](https://github.com/mmeyerlein/meclaw/issues/1255)). Then it leaves at THIS level's
path, never at `./talky` inside it: [`member`](../member/README.md) carries it into its apps
container like a sidecar section, and the mutation that installs the checking app draws
`./apps -> ./apps/<app>` on `hop.route == 'answer_check' && hop.section == '<name>'`. A
parent of its own draws that edge from this level's path; set without one, every answer
dead-letters one message.
With `answer_check_sources` `turn+recall` on the same splitter the check takes its
surface's curator on the way and arrives at the same path with `verify_turn` and
`verify_recall` ([#1306](https://github.com/mmeyerlein/meclaw/issues/1306)), with `turn+recall+calls`
also with `verify_calls`, `verify_sources` and `verify_turn_parts`
([#1715](https://github.com/mmeyerlein/meclaw/issues/1715)); the edge stays the same.

**`recall` and `in_bundle` are drawn differently since 2.4.0, and that is the
whole of what changed for whoever writes this mutation
([#562](https://github.com/mmeyerlein/meclaw/issues/562), ADR-0020).** They are
**v-lanes**, exactly like the identity door's pair one section down: one edge per
asker per direction, ending on `./assistants/scribe/talky`,
`./assistants/scribe/talky-chat` and `./assistants/scribe/cogny` rather than on the generation's path, each naming its
lane with `"lane": "recall"` / `"lane": "in_bundle"`. The recall edges carry the
`recall_caller` stamp this level's own rim used to write, and the doors back
keep the shape GH #532 gave them — `hop.recall_caller == 'cogny'` and `'talky-chat'` guarded, the
spoken surface's the `default`. The permission is this level's `at` and nothing else: an
edge that ends anywhere else on the lane is refused with
`v_lane_no_connect_point`, one that tries to deliver the lane AT this path is
refused with `hive_contract`, and a level in between that declares the lane and
names no connect point may not be skipped at all (`v_lane_mandatory_hop` — which
is what keeps the member's stamping door in the road). Thirty edges for a
generation, and none of them is per **channel**.

The mutation is scoped to the **member**, not to the container: a node is
addressed by its `name` plus the scope, the name carries the `/`, and endpoints
are scope-relative always. Scoping to `<member>/assistants` and writing an
absolute endpoint is refused with `scope_out_of_bounds`; scoping there and
writing `"to": "."` is refused with `edge_schema`, because `.` names no node.

The first guarded edge is what makes the generation **addressable**: the member's
channel stamped `context.assistant`, and this is the edge that reads it. One edge
per assistant, per direction — the substrate resolves an edge target statically
(`Edge.to` is a `Path` in `crates/meclaw-colony/src/edge_table.rs`), so there is
no single edge meaning *"send it to whatever `context.assistant` names"*. The
full recipe, both directions, is
[`../member/README.md`](../member/README.md) § *Addressing an assistant through a
channel*.

**Model and prompt come from `override_params`,** and they are aimed one level
inside the surface — `talky/brain` for the model that answers, and
`talky/collector` for the one that extracts. The keys are relative to the node
being added, so a mutation scoped to the member writes them as `talky/brain`
and `talky/collector`; addressed from outside the mutation they are
`<assistant>/talky/brain` and `<assistant>/talky/collector`. Nothing else of
the generation is configured this way: everything below the surface is `talky`'s
own.

**How long the brain deliberates is the same kind of key**
([#1087](https://github.com/mmeyerlein/meclaw/issues/1087)). `reasoning_effort` on
`talky/brain` and `talky-chat/brain` ships `medium`, like every shipped `llm` cell
([#1300](https://github.com/mmeyerlein/meclaw/issues/1300)). Set it (`{"talky/brain": {"reasoning_effort": "low"}}`, and the same on `talky-chat/brain`)
and the provider receives `"reasoning": {"effort": "low"}` (under the default `reasoning_wire`). A spoken turn waits for hidden
reasoning before its first token; measured on one long brain request, a low effort brought
the time to the first token from about 6.3 s to about 2.0 s at the median.

The member's own edges already carry `in_turn`, `in_bundle`, `in_export` and
`in_import` down into the container and take `answer`, `recall`, `sidecar`,
`export_done` and `dump` off it — since #555 the keeper writes its own ledger
beside the documents of its three holders, so what the member takes off the
container is the completion word and a receipt rather than a document (#475,
#555). The other four outward lanes — `write`, `turn_write`,
`error`, `build` — cross the member and are the parent's to drain.

### Adding a channel costs nothing here

It is one `add_nodes` into `<member>/channels` and two edges of the member's. No
edge of this template moves, no lane changes, and this level is not touched by
the mutation at all. See [`../member/README.md`](../member/README.md) § *The
channels container*.

## Not in scope

- **No channel and no connector** (GH #454). A channel belongs to the person, not
  to one of their generations.
- **No memory hive and no memory-drain.** The memory belongs to the member
  (GH #122, ADR 0012); per-turn extraction replaced the drain (#298, ruling Q11).
- **No firewall.** The screen sits outside the generation (GH #302).
- **No identity.** `affinity` is the member's — memory produces, affinity decides.
- **No terminal and no sink of any kind** (ruling Q2, GH #284). `error` leaves
  the level, and if nobody consumes it, it becomes `no_route` in the DLQ:
  recorded and self-localising.
- **No tool schemas and no per-tool credentials.** A schema lives in the calling
  brain's `system.tools`; a credential in the cell that needs it.
- **No second surface.** Two session stores of one generation would have to be
  told apart before a sweep could run.
- **No memory of its own for the reasoning core.** The core has a memory *leg*
  since [#532](https://github.com/mmeyerlein/meclaw/issues/532) — the same lane pair the surface uses, told apart by a
  reply-to token (see *One hive, two askers*). What this level still does not
  have is a store to point it at: the memory belongs to the member, and a second
  one here would be a second person.

## The credential lane crosses this level and this level says nothing (GH #560)

Both surfaces name `./brain` as the connect point of the credential lane
(`talky` and `cogny`). The edge that spends a grant is drawn one level
UP — at the member, the lowest common ancestor of a brain in here and the
person's own `access` — and it passes straight through this level as a **v-lane**
(GH #559).

This level declares **nothing** about that lane, and that is the decision rather
than an omission. A generation takes no influence on a credential: it does not
stamp it, filter it or guard it, and a level that declares a lane it merely
forwards would read as a claim to influence it and would make itself a mandatory
hop (`v_lane_mandatory_hop`) on the very edge it was replaced by. Transparent is
the correct row of that rule table, and the exception it makes to the union rule
is written down as one in `docs/development-rules.md` § 8b.

## Versioning

`3.2.0` takes the **second** digit ([#908](https://github.com/mmeyerlein/meclaw/issues/908)): `./talky`, `./talky-chat` and `./cogny`
hand a `file_` tool call up to the member's file space on edges of their own, stamped with
`context.tool_caller`, and the two surfaces list the reading tools; only the core may write.
A road joined and no lane left.

`3.1.1` takes the **third** digit ([#904](https://github.com/mmeyerlein/meclaw/issues/904)): it pins [`talky`](../talky/) at 6.1.1 and
[`cogny`](../cogny/) at 5.3.1, whose curators keep one standing cache-clock order. Only the
pins moved.

`3.1.0` takes the **second** digit ([#894](https://github.com/mmeyerlein/meclaw/issues/894), [#896](https://github.com/mmeyerlein/meclaw/issues/896)): `in_renewed` joins this level and goes
to `./talky` (a renewed duplex call, never the typed surface), and two consult edges carry the
core's question (`ask`) to the surface that consulted it and that surface's `reply_to_consult`
back to the core. It pins [`talky`](../talky/) at 6.1.0 and [`cogny`](../cogny/) at 5.3.0.

`3.0.0` takes the **first** digit ([#889](https://github.com/mmeyerlein/meclaw/issues/889)): `in_prune` and `prune`
left this level with [`talky`](../talky/) at 6.0.0, whose window moved into its `curator`. It pins
`talky` at 6.0.0 and [`cogny`](../cogny/) at 5.2.0.

`2.9.5` takes the **third** digit ([#886](https://github.com/mmeyerlein/meclaw/issues/886)): no lane and no edge of this level moved. It pins
[`talky`](../talky/) at 5.4.4 and [`cogny`](../cogny/) at 5.1.4, whose brains declare `hop.model` in their contracts.

`2.9.4` takes the **third** digit ([#871](https://github.com/mmeyerlein/meclaw/issues/871)): no lane and no edge of this level moved. It pins
[`talky`](../talky/) at 5.4.3 and [`cogny`](../cogny/) at 5.1.3, whose collectors show every earlier
answer with the block it carried, so the surface's model keeps writing the block turn after turn;
the block still leaves on `sidecar` as before, and no channel receives it.

`2.9.3` takes the **third** digit ([#863](https://github.com/mmeyerlein/meclaw/issues/863)): no lane and no edge of this level moved. It pins
[`talky`](../talky/) at 5.4.2 and [`cogny`](../cogny/) at 5.1.2, whose brains send a model push they
refuse out of their composite as `model_refused` instead of as a conversation's error; the level
does not declare that lane (it docks one level up, where the builder draws the way back beside the
push edge, like `in_model`).

`2.9.2` takes the **third** digit ([#858](https://github.com/mmeyerlein/meclaw/issues/858)): no lane and no edge of
this level moved. It pins [`talky`](../talky/) at 5.4.1 and [`cogny`](../cogny/) at 5.1.1, whose brains state in `params.requirement` what they
need, and the builder's `grow_level assistant` announces that need with each brain.

`2.9.1` takes the **third** digit ([#845](https://github.com/mmeyerlein/meclaw/issues/845)):
both consult edges into `./cogny` delete `context.tools_allow` and `context.tools_deny`. A channel's tool
scope narrows the menu of the surface's sessions, and it must not follow a consult into the core: the core
answers every surface and every channel, so it keeps its full menu and its prompt cache. No lane, no
declaration and no knob moves.

`2.9.0` takes the **second** digit ([#834](https://github.com/mmeyerlein/meclaw/issues/834)): two
new lanes, `brief` out and `in_briefing` back, both docking at the two surfaces
(`at: ["./talky", "./talky-chat"]`), and the knob `brief_slots` on both surface ref markers. No
edge of this level moves -- the road is v-lanes the container draws, four per generation -- and
the refs follow `talky` 5.3.0 and `cogny` 5.0.4.

`2.8.1` takes the **third** digit ([#728](https://github.com/mmeyerlein/meclaw/issues/728)): it
repairs the promise of `display-hive.md` § 8.2 for the answers of a consult and a delegation.
The two consult edges drop `context.turn_id`, both ref markers carry `late_after_ms`, and the
refs follow the new `talky` and `cogny` versions. No lane and no edge is added or taken away.

`2.6.0` takes the **second** digit, the same digit `talky` took (5.1.0) for the
same move: `extraction` is RENAMED to `sidecar`
([#607](https://github.com/mmeyerlein/meclaw/issues/607)) and grows a dimension
with it. The surface raises one message per section of the block the answer ends
with, `hop.section` naming the section, and this level does with the lane exactly
what it did with `extraction`: one edge, `./talky -> .`, carrying it out
undivided. The edge count does not move — thirty-eight before and after — because
nothing was added beside the old lane, the old lane was replaced.

**Migration.** A member wired on `hop.route == 'extraction'` receives nothing
from a generation at `2.6.0`; `member` (1.7.0) reads `sidecar` and sorts it, and
still carries the `extraction` edge for a generation grown against an older
surface. Nothing here reads a section, and that is deliberate — see *Lanes*
above.

`2.5.1` takes the **third** digit. Nothing is added to what this level does and
nothing is taken away: no edge moves, no lane leaves, and every parent wired at
`2.5.0` is still wired correctly. What ships is one new declaration and two
extended ones — `tool_result` with `at: ["./tools"]`, and connect points on
`tool` and `schemas` — and all three exist so that a mutation MAY draw a deep
edge it could not draw before (ADR-0020). A permission that no shipped topology
uses yet is a repair of an omission rather than a new promise, which is the third
digit under `docs/development-rules.md` § 4. See *Lanes* above for what each one
opens, and `templates/member/README.md` § *Installing an app* for the manifest
that spends them.

`1.0.0` is the first shipped version; `2.0.0` is the first breaking one. This
level's lanes and its inner addresses are a public contract: dropping or renaming
either is breaking for every parent that wired it, and moves the first digit —
which is what removing `./channels` and the `turn` lane did. Adding a lane
nothing ever promised is additive and takes the second; a repair takes the third.

`2.2.0` is the second digit. It carries #529, #530, #532 and #535 together, and the level goes
from thirty-four edges to **thirty-seven**: #530 removes the `ask_memory` errand, #529
adds the `schemas` / `in_menu` pair out to the core, #532 adds the core's own recall leg
and the door its bundle comes back through. None of the three touches the lane set at this
boundary — `schemas` is consumed by an occupant inside this level, `in_menu` is supplied
by one, an errand name is an edge condition rather than an address, and `recall` /
`in_bundle` were already declared — so nothing a caller out here can do is gone, and the
one thing that is new (addressing the core with a bundle) costs a caller no key. What DID move for an instance is its
charter and its `ctx`: `ask_memory` must be struck from `instructions.reply` and from
the talky dispatcher's `handoff_tools`, and `model_fast` no longer reaches anything.
[#535](https://github.com/mmeyerlein/meclaw/issues/535) rides in the same
unreleased number and moves no edge at all: it is one more `override_params` key
on a ref marker this level already writes two of, so no lane, no address and no
count changes. `2.2.0` has not shipped, so it is extended rather than superseded
(`docs/development-rules.md` § 4) — the same reading #464, #475 and #516 got
inside this wave.

`2.4.0` carries a SECOND subtraction of the same shape
([#562](https://github.com/mmeyerlein/meclaw/issues/562)), and it rides in the
same unreleased number for the reason `docs/development-rules.md` § 4 gives: a
version is a shipped fact, and cutting a `2.5.0` for the second half of one wave
would invent a version nobody could ever have wired against. The memory road
stops crossing this level. `recall` and `in_bundle` were the other pair this
level neither produced nor consumed — an asker emitted, this rim forwarded, the
container above forwarded again, and only the member did anything to the message.
Both entries stay in the contract and gain `at: ["./talky", "./cogny"]`; the four
pass-through edges are struck, and thirty-three edges become **twenty-nine**.
What delivers instead is one v-lane per asker per direction, drawn by the
mutation that instantiates the generation. The reply-to token, the core's guarded
door and the surface default are unchanged and moved one level up with the edges
that carry them (`crates/meclaw-cells/tests/assemble/gh532_two_askers_one_hive.rs` keeps
measuring them there). What is NOT the same as #561 is the level above: the
member declares the very same two lanes and names no connect point below
`./assistants`, so it stays a **mandatory hop** — a v-lane that would carry a
generation's recall past the door that stamps the round is refused with
`v_lane_mandatory_hop`. Vouching and influence are the two halves of one rule,
and this level is on the vouching side of it.

`2.4.0` is the second digit again, and it is a **subtraction of edges without a
subtraction of lanes** ([#561](https://github.com/mmeyerlein/meclaw/issues/561),
under the v-lane ruling of [#559](https://github.com/mmeyerlein/meclaw/issues/559)).
The identity pack used to travel as a per-level chain — the member's rim, the
`assistants` container, this level, the two brains — with this level declaring
`in_pack` / `pack_ack` purely as a **pass-through**. Under #559 rule 2 that reads
as an influence claim: a level that declares a lane has said it takes part in it,
and this one stamped nothing, filtered nothing and guarded nothing. So the four
pass-through edges are gone — thirty-seven edges become **thirty-three** — and
what is left in the contract is the connect point, `"at": ["./talky", "./cogny"]`
on both lanes. The sender now draws one v-lane per rim (`lane: "in_pack"`) and
one back (`lane: "pack_ack"`), straight from the member's own `./affinity`. It is
the second digit because an **address** moved: a caller that wired `in_pack` at
this level's own path has to redraw the edge at the two rims the corridor names.
Nothing else about the lane changed — same slots, same fan-out, same two receipts
per pack — and the pairing that obliges the receipt is now read at the rim, where
`talky` and `cogny` declare it themselves. This level's own
`required_drains` entry stays, because the statement stays true of it: whoever is
given the corridor is given both halves of it.

The occupant pins in `talky/config.json`, `cogny/config.json` and
`tools/config.json` are version-pinned on purpose — a bare name resolves to the
highest version present, which is the drift `registry.template_chain` exists to
make visible.
