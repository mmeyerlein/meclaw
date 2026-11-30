# `session-keeper@2.9.0`

A session lifecycle as a hive of existing cell types -- no new cell type, no Rust. Five cells:
`stamp` (a `code` cell in the ingress path), `close` (a `code` cell for the night),
`sessions` (a `store` cell, the whole state), `night` (a `timer` cell) and, since 2.1.0,
`porter` (a `code` cell that opens and closes nothing -- it carries the ledger to another
keeper and back, § *Carrying the sessions to another keeper*).

**A session is a channel generation, and the model is a phone call.** It begins on a
channel with a turn, it ends on that channel, and the fluid transition in between belongs
to it. Everything downstream -- the context window, the episode a memory hive is handed,
the answer to "what did we talk about this morning" -- hangs off ONE id, and this hive is
the only place that mints it.

## What it delivers

- **One identity per call.** Every inbound turn of a channel leaves the stamp with the
  `session_id` of the generation that channel is currently in. Turn 17 carries the same id
  as turn 1, without anyone downstream having to remember anything.
- **An end that is arithmetic.** A night window plus an idle threshold: no channel is
  ended while it is talking, and no model is asked whether a conversation is over. Both
  halves are configuration -- the night is a window of the UTC day, the silence is a number.
  One exception has a cause rather than a clock: the end of a voice call seals the
  generation of the channel node the call came in by, at once (`in_call_end`,
  [#1401](https://github.com/mmeyerlein/meclaw/issues/1401)).
- **A night without a tick.** Nothing fires through a night in which nothing is open: the
  first generation that opens -- or that an import brings in, open as it stood -- arms ONE
  strike for the night, and every firing arms the next one for the moment the next open
  generation falls silent (R-AG-1, [#1229](https://github.com/mmeyerlein/meclaw/issues/1229)).
- **A lazy beginning.** Nothing pre-creates a session. Not a boot, not a close, not the
  timer. The next turn after the end of a call IS the beginning of the next one, and it
  mints its own id.
- **Exactly one close request per generation.** The seal is a guarded update; the pass that
  affected the row owns the close. A repeated firing, a missed night and a second sweep
  are all silent.

## Cells

| cell | type | what it holds |
|---|---|---|
| `stamp` | `code` | the ingress pass: look up the generation, restart the idle clock, stamp the turn |
| `close` | `code` | the night pass: which channels fell silent, seal them, ask for the close -- and arm the next strike of `night` |
| `sessions` | `store` | one row per generation: `channel, session_id, opened_at, last_seen, closed, closed_at, audience_set, owed_turn, channel_node` (`owed_turn` since GH #953: the turn whose final answer the generation still waits for). Since 2.1.0 one more table stands beside it and is not domain at all: `port_scratch`, the transfer lane's notepad — written and read by `porter` alone, and it never travels. Since #1509 a third: `ended_lives` (`live, ended_at, channel_node`), one row per end of a live session, written by `close` on `in_call_end` and read by `stamp`; it never travels either. |
| `night` | `timer` | the night watchdog: no schedule of its own; `close` keeps one one-shot (`night-close`) on it |
| `porter` | `code` | the transfer lane: it walks `sessions` for an `in_export` and writes one part back on `in_import`. It opens no generation and closes none — stateless like the other two, which is why its notepad is a table in `sessions`. |

## Ports

**This hive is sealed.** `config.json` declares `params.ports: []` (GH #228), which is the
SEALED state: the hive path is the only address, and a mutation naming a cell inside it --
`./stamp`, `./close`, `./sessions`, `./night`, `./porter`, any of them -- is refused with
`hive_port_boundary`. What a caller wants rides on `hop.route`, and the lanes it may use
are the four `params.contract` declares.

The entry lane therefore addresses the **hive path** and names itself on the hop. The
parent edge names the lane with `set_hop: {"route": "'in_turn'"}` and promotes the channel
identity to `context.channel`
(a Telegram/Slack `hop.chat_id`, a room, a phone number -- whatever a surface calls "the
same conversation partner"). Without it every turn of the colony lands on the channel
`default`, which is the right answer for a single-surface colony and the wrong one for
a bot with many chats.

**It is the chat and not the node the connector stands at** -- those were one word
until [#522](https://github.com/mmeyerlein/meclaw/issues/522), and the word had to be
the node, because the answer was routed back by it. A generation was then opened per
CONNECTOR: one idle clock, one nightly close and one session id for every chat of a
bot, and the channel-local clause of an audience gate could never match a row written
under a chat id. The address moved to `context.channel_node`, which nothing in this
hive reads, and this key now means what this section always said it meant
(`templates/member/README.md` § *The two channel keys*).

The same edge is also where `context.audience_set` belongs -- the round the conversation
is spoken in, as a JSON list in affinity vocabulary (`["member:alex","agent:scribe"]`).
It is a **constant of the generation**: a change of the participant set ends the
generation and a new one takes over (ADR-0002 E8), so the turn that OPENS a generation is
the only place it can be recorded, and the keeper records it on the row right there. Since
GH #940 the stamp also ENFORCES it: a turn whose round (compared as a sorted list) differs from
an open generation of its channel seals that generation -- its `close` carries the round it was
opened in -- and opens a new one, so a generation is "per channel and round". A turn without a
round seals no generation of another round and runs in the round-less generation of the channel. The price is one
close pass per sealed generation: a channel whose round flips often makes many short
generations, by design (E8).

**One open generation per channel and round (GH #954).** Two first turns of a round that arrive
together both find no open generation of it. Opening one is therefore a claim: the store's
unique index `sessions_open_round` on `(channel, audience_set, closed_at)` lets one OPEN row of a
round stand per channel (an open row's `closed_at` is empty, a sealed one's is the instant it was
sealed), and the turn that opens a generation waits for its own insert. The loser meets the index
(`unique_violation`), looks again and runs in the winner's generation. Measured before the claim
on a real colony: 20 of 20 races opened two generations of one round, and the round's
conversation left in two closes, with one racing turn whole in neither
(`crates/meclaw-cells/tests/member_road/gh954_two_first_turns_open_one_generation.rs`). Compared is the round
as the door spells it.

The index needs every SEALED row to be distinct too, so every seal stamps its own instant: a
stamp or night run that seals several generations gives the i-th one `now` plus i microseconds.
A store from before the index can hold rows that collide -- two open rows of one round, or two
sealed ones a single old run stamped with one `now` -- and then the store cannot create the
index (it logs it) until they are gone. Nothing is deleted to get there. The next turn on such a
channel runs in the newest open row of its round and seals every older one like a generation of
another round, each with its own stamp and its own close; the night does the same for the open
rows it finds idle. Sealed rows are healed by the night as well: `owed_turn` (below) is NULL
exactly on rows written before the column existed, and every firing reads one page of them
(`heal_limit`, default 200), fetches every sealed row under the same stamps, keeps the stamp on
the smallest `session_id` of each (channel, round, stamp) group, re-stamps every other one as
`<stamp>~<session_id>` (unique by the id, still sorted right after the instant) and marks the page visited (`owed_turn` ''); a full page asks for the next one in
the same firing. Open rows are never touched by the heal. Once nothing is left, a firing costs
one empty select, and the next wake creates the index
(`crates/meclaw-cells/tests/misc_7/gh954_old_duplicates_heal_and_the_index_follows.rs`).

**A round change closes after the last answer (GH #953).** The `close` a round change sends
must read a wall that holds the last answer of the generation it ends. That answer reaches the
wall on its own branch (`./brain -> ./curator`, the intake's insert into the ledger), and up to
this fix nothing but the length of that branch put it ahead of the close: the builder measured
20 of 20 closes carrying the answer with the insert 47 to 65 deliveries ahead -- a probability,
not an order (review I-3). The order is now an event. Every turn marks its generation with the
turn id it carries (`owed_turn`, set by the touch and the open). A turn that reaches the keeper
without a channel id (the Telegram text road, the member road) gets one at the keeper's door:
the stamp mints `keeper:<trace id>:<instant>` on `in_turn`, and the turn and its answer carry it
from there. So every turn owes its answer under a mark of its own, and the answer to an earlier
turn never acknowledges the debt of a later one -- a double message followed by a round change
closes only after the answer to the LAST message (Re-Review R-1, lock
`a_double_message_without_ids_closes_after_the_answer_to_the_last_turn`). `*` remains only as
the fallback of a lookup reply that carries no id at all. A round change seals
the old generation in one store bundle of two guarded legs: `seal-done` takes a generation that
owes nothing and the close leaves at once; `seal-owed` takes one whose last turn is still
waiting, and NO close leaves. The close leaves on `in_answered` instead: the parent wires the
curator's `turn_write` there, and the curator's intake emits the answer's insert to its ledger
and the episode that becomes `turn_write` in ONE emission, so everything that follows
`turn_write` stands behind that insert in the ledger's FIFO. Only the final answer (origin
`assistant`) acknowledges; the acknowledgement clears the mark of the turn it answers
(`context.turn_id`, the channel's id, or `*`; never the empty mark, which would close twice) and, if the generation is sealed, sends its close with the
room and the round off its row (`crates/meclaw-cells/tests/member_road/gh953_a_round_change_closes_after_the_last_answer.rs`).
The mark is cleared by exactly one of acknowledgement and night, so the close leaves once.

A call end seals the same way (#1401): a generation that owes nothing closes at once; one whose
last turn's final answer is still on its branch when the person hangs up (a brain or a
delegation in flight) is sealed with its mark kept and tagged `call_ended:<turn id>`. The
acknowledgement of that answer matches the tagged mark too (leg `ack-call`) and sends the close
with `close_reason` `call_ended`; the night's release of a tagged mark says `call_ended` as well.
A hang-up is not two hours of silence -- the answer may still land, and the review reads the
wall the close points at
(`a_call_end_with_an_owed_answer_closes_on_the_answer` in
`crates/meclaw-cells/tests/misc_2/gh1401_a_call_end_closes_the_phone_generation.rs`).
But a person who says one more line as they hang up gets no answer at all -- the voice is gone.
So the seal of a tagged mark also arms ONE one-shot `call-grace` on `./night`, `call_grace_ms`
ahead (two minutes, `after_ms` on the timer's clock; every further such seal pushes it out). Its
strike asks for sealed rows whose mark is still set and whose channel fell silent before the
grace, and releases only the tagged ones through the night's own `release` -- no idle threshold,
no night window -- with `close_reason` `call_ended`. The release is guarded on the mark, so an
answer that landed in time (its acknowledgement cleared the mark and sent the close) leaves the
strike with nothing to do, and no generation closes twice; a round change's owed mark still waits
for the night (`a_call_end_after_an_unanswered_last_line_closes_after_the_grace`, same file).

An answer that never comes does not hold a generation open for ever: the night's firing also
asks for sealed rows whose mark is still set and whose channel has been silent past the idle
threshold, releases the mark and sends the close itself. The same holds for a parent that does
not wire `turn_write` to `in_answered`, or a writer whose `turn_write` knob is `0` (today only
cogny, which has no keeper): their owed generations close at night. The night's own seal takes a
generation whether it owes an answer or not -- two hours of silence mean none is coming. The
price of that bound: a generation whose answer never comes closes at the first moment of the
night after its idle threshold -- the firing's `next` question arms a strike for a sealed row
exactly as for an open one (#1229). With the shipped window that is up to about 20 hours after
the seal, for a generation that falls silent just after the night ends (Re-Review R-2 measured
up to about 26 under the former thirty-minute night cron). Only a generation whose answer never
arrives pays it; an answered one closes at the acknowledgement.

A door that declares nothing leaves the column empty; nothing here derives a round from the
`session_id` prefix, and nothing defaults it to `["*"]`.

| lane | who sends it | what it does |
|---|---|---|
| `in_turn` | the inbound surface (proxy, intake) | stamps the turn and restarts the idle clock. An inner turn (GH #1305: `context.inner_source` set, its door names the channel `inner:<source>`) needs `context.channel_node` and a round (`context.audience_set`); without them `stamp` refuses it on `reject` (`hop.reject_reason` `inner_unrouted` / `no_round`, `hop.error_code` the same) and opens nothing. A turn of a live session carries the session's handle as `context.live`; when it would open a generation and the END of that session is recorded under the handle (`ended_lives`, see `in_call_end`), it is the tail of a session that has ended: `stamp` opens nothing and refuses it on `reject` (`hop.reject_reason` and `hop.error_code` `live_ended`, [#1509](https://github.com/mmeyerlein/meclaw/issues/1509)). The rule names no channel |
| `in_sweep` | an operator, a test | forces a sweep outside the night (optional); like every firing it arms the strike for the generation that falls silent next |
| `in_answered` | the parent, from the curator's `turn_write` | the acknowledgement of a turn's final answer: clears the generation's `owed_turn` and closes a generation sealed while it waited (GH #953) |
| `in_call_end` | the parent, from the voice cell's final `usage` (talky's `in_call_end`) | the end of a voice call: seals the OPEN generations whose `channel_node` is `context.channel_node` at once -- no idle threshold, no night -- and closes each with `close_reason` `call_ended`: at once when it owes no answer, else on that answer's `in_answered` (GH #953). The edge into this lane MUST promote `context.channel_node` (the channel cell the call came in by; the voice cell does not set it) -- without it the lane parks and nothing closes before the night. `hop.session_id` is the call's id and names no generation. A generation of another node (a chat of the same member) stays open, a sealed one is not a candidate (a second call end is silent), and without a node nothing closes ([#1401](https://github.com/mmeyerlein/meclaw/issues/1401)). Where the edge also promotes `context.live` (the handle the call's turns carry; talky's edge does, #1509), the end is recorded under it in `ended_lives` -- with or without a node, whether or not a generation was open -- so a late turn of the ended call opens no generation (see `in_turn`, #1509); a round change and the night never write it |
| `in_export` | whoever moves this keeper | demands the whole session ledger as a versioned document. Empty `context` -- an export is about the hive, not about a round. |
| `in_import` | the same, on the receiving side | feeds ONE part of such a document into a keeper that is already running. Empty `context`. |

Exits leave **from the hive path** on `hop.route`. The "written by" column says which cell
inside produces the emission -- it is a fact about this hive, never an endpoint: an edge
that names it is refused (see above).

| route | written by | to | notes |
|---|---|---|---|
| `turn` | `stamp` | the context assembly | the inbound turn, unchanged. **Promote `hop.session_id` to context on this edge** -- that promotion IS the stamp. `hop.turn_id` travels ON beside it, untouched: the id is the CHANNEL's (display-hive § 8.2), the session id is this keeper's, and the turn carries both from `session-keeper@2.2.1`. Before it the stamp built this header from scratch and copied only the body into it, so the id died here. |
| `close` | `close`, `stamp` | the consumer of a finished session | one request per generation -- from the night, or from `stamp` when a turn of another round ends it (GH #940; the turn's chain, so the consumer's edge restores the budget); promote `hop.session_id`, `hop.channel` and `hop.audience_set` -- all three, and the third is the one a caller wiring from `template.json` used to miss (see below).. Since GH #1305 it also says **why and when**: `hop.close_reason` (`round` from `stamp` -- a turn of another round sealed it, at the seal or at the acknowledgement of its last answer; `round` too from `close` when it releases a row a turn of another round sealed and whose last answer never came -- the reason is the cause, not the moment the night lets it go; `night` from `close` when the firing lies in the night window, `idle` for a sweep forced outside it; `call_ended` from `close` when the end of a voice call sealed it (#1401); `shutdown` is reserved, nothing sends it today), `hop.opened_at` and `hop.closed_at` off the generation's row, and `hop.channel_node`, the channel cell the generation's turns came in by (written on the row at the open). Every key is present and empty when unknown. The facts ride the store round trip as `context.keeper_meta`, which no exit lets out |
| `opened` | `stamp` | whoever follows conversations | a generation began (GH #1305): ONE per generation, on the turn whose open claimed the round, only when `stamp`'s knob `conversation_events` is `"1"` (the shipped `"0"` sends nothing and leaves `stamp`'s output as it was). Hop `session_id`, `channel`, `channel_node`, `audience_set`, `opened_at`, `turn_id`; body `messages: []`, no text |
| `export_done` | `porter` | whoever asked for the export | this keeper's own store wrote the whole ledger into `<fence>/<dir>/seed/` and says where: `hop.seed_dir` (relative to `params.transfer.base_path`), `hop.export_hive`, `hop.export_of`, `hop.rows_written` ([#555](https://github.com/mmeyerlein/meclaw/issues/555)). |
| `dump` | `porter` | whoever fed the import | the receipt of one applied import part (`hop.rows_written`, `hop.export_part` of `hop.export_of`, `hop.export_final == "1"` on the last). Since #555 that is all this lane carries. **Drain it with a PLAIN `hop.route == 'dump'` test** -- an edge that also tests a second hop key reads as no drain under the `required_drains` probe and the mutation is refused. |
| `reject` | `stamp`, `close`, `porter` | wherever a broken keeper is read | the session store did not answer a step of this keeper ([#343](https://github.com/mmeyerlein/meclaw/issues/343)). `hop.reject_reason` is `store_refused`, `hop.store_error` carries the store's own `error_code` (a free string -- the store's code list is open) and `hop.store_operation` the refused op. **Drain it.** Every one of these failures reads as a correct run: an unanswered lookup looks like a channel with no open session -- and used to **open a second generation** for one that had one -- and an unanswered nightly sweep looks like a night with no idle channel. The body names the **step**, because they do not leave the same thing standing: at `touch` and `open` the stamped turn has already left in the same emission, and the `open` case is the sharp one -- the turn travels with a session id whose row was never written, so the next turn opens yet another generation. Since 2.1.0 a **third producer** takes the same lane: `porter` refuses a transfer it will not carry out and names the case in the same `hop.reject_reason` (`export_write_failed`, `import_format`, `import_unknown_table`, `import_schema_drift`, `missing_audience`, `import_probe_failed`, `import_write_failed`). `stamp` names two cases of its own in the same field: an inner turn without a way back or a round (`inner_unrouted`, `no_round`) and the late turn of a live session that has ended (`live_ended`, #1509); neither opened a generation. One drain takes all of them; the reason code tells them apart. |

**The close lane, as a port convention (Track K/E):** the keeper emits `hop.route == 'close'`
carrying `hop.session_id`, `hop.channel` and `hop.audience_set`, and a body with no turns
at all (`messages: []`) -- a close request is a question about a session, not a
conversation.

**All three come off the row, and that is the point.** A close is fired by a TIMER, and a
firing carries no context of its own: it knows the moment, not the conversation. So the
room and the round of a swept-closed generation cannot come from the message being
handled -- they are read out of the `sessions` row the opening turn wrote, carried down
that generation's own seal chain, and put on the hop. All three keys are always PRESENT,
empty when unknown: a missing hop key makes a CEL modifier fail, and a failed modifier
skips the edge, so a close that could not name its round would vanish instead of being
refused (GH #273).

**Three keys, and the third was missing from the recipe.** Until `session-keeper@2.0.2` the
`PORTS` slot of `template.json` named only `hop.session_id` and `hop.channel` on this port,
against this section and against `contract.emits[close]`. A caller who wired from that slot
closed generations that `memory-drain` then refused with `missing_audience` -- the drain
does exactly what the last bullet of "Known limits" promises, and the promotion it needs was
never in the recipe ([#311](https://github.com/mmeyerlein/meclaw/issues/311)).

The consumer is the collector's `in_close` lane, so the parent edge renames the route the
way it renames every collector lane:

```json
{"from": "./session-keeper", "to": "./collector",
 "condition": "hop.route == 'close'",
 "modifier": {"set_hop": {"route": "'in_close'"},
              "set_context": {"session_id": "hop.session_id",
                              "channel": "hop.channel",
                              "audience_set": "hop.audience_set"}}}
```

The collector then reads the session out of **its own** store and emits the batch. The
keeper never sees a turn of it.

Wire the ports in the **same mutation** that instantiates the hive: an island without a
crossing edge derives inactive, and its timer never spawns.

## Knobs

**Since `2.2.0` the knobs of this hive are params, not environment
variables** ([#138](https://github.com/mmeyerlein/meclaw/issues/138); the
`collector@1.2.0` migration
([#136](https://github.com/mmeyerlein/meclaw/issues/136)) is the reference
pattern). Each one lives in the `params` block of the cell that reads it, is
declared in that cell's `contract.settings`, and is the same value in both places
plus as the fallback literal inside the script -- a test pins the three against
each other. Defaults are bit-identical to the environment form they replace.

**What this buys.** A substitution token resolved out of `.env` was
colony-GLOBAL: two keepers in one colony could not end their sessions on
different rules, and an `override_params` entry could not name the knob at all,
because only a key a cell carries under `params` may be named
([#294](https://github.com/mmeyerlein/meclaw/issues/294)). Now it can.

| cell | param | default | meaning |
|---|---|---|---|
| `./close` | `idle_ms` | `7200000` | how long a channel has to be silent before a firing ends its generation. Two hours. |
| `./close` | `close_limit` | `50` | how many generations one firing may seal. A store `select` has no implicit limit. |
| `./close` | `call_grace_ms` | `120000` | how long a generation a call end sealed with an owed answer waits for it before the close leaves without it (`call-grace`, see the call end above). Two minutes. |
| `./close` | `night_from_utc` | `"22:00"` | where the night begins, `HH:MM` of the **UTC** day (see below). |
| `./close` | `night_until_utc` | `"04:00"` | where it ends, exclusive; `"24:00"` is the end of the day. Equal to `night_from_utc`: no night at all, nothing is armed (an `in_sweep` still sweeps). |

Since [#1229](https://github.com/mmeyerlein/meclaw/issues/1229) the night is not a
schedule of `./night` any more (R-AG-1): the timer ships with `schedules: []`, and the
former thirty-minute night cron -- twelve strikes a night, whether anything was open or
not -- is gone. Moving the night means naming the two window knobs of `./close`:

```json
"override_params": {
  "session-keeper/close": {"idle_ms": 600000, "close_limit": 20,
                           "night_from_utc": "23:00", "night_until_utc": "05:00"}
}
```

An override that still names `schedules` on `./night` seeds strikes the keeper does not
need: `./close` arms its own either way, and a seeded cron only fires on top of them.

**A standing instance is untouched.** Instantiation is a COPY: a colony grown
from an earlier version keeps its own `templates/` copy with the old tokens in it
and goes on reading its `.env`. What stops working is the reverse -- an old
environment line in a colony grown from `2.2.0` is read by nothing at all, and
says so nowhere. Move such a line into `override_params` when you regrow.

## The night is a window of the UTC day. Do the sum.

`./close` holds the window against the UTC clock -- always, everywhere; there is no zone
parameter and there will not be one. A night that is meant to cover the LOCAL night is
therefore written as the UTC **image** of that night, and the image moves with daylight
saving time.

For `Europe/Berlin`, 00:00 until 06:00 local:

| period | local offset | local window | `night_from_utc` | `night_until_utc` |
|---|---|---|---|---|
| summer (CEST) | UTC+2 | 00:00 – 06:00 | `22:00` | `04:00` (**shipped default**) |
| winter (CET) | UTC+1 | 00:00 – 06:00 | `23:00` | `05:00` |

Rule of thumb: `UTC = local − offset`, and an hour that goes below zero wraps into the
previous day (00:00 CEST − 2 h = 22:00 UTC **of the day before**). That is why the shipped
window crosses midnight: a `from` later than its `until` means from `from` to midnight and
from midnight to `until`.

Running the summer window in winter is not a defect, it is an hour of drift: the night
opens at 23:00 local instead of midnight. Since the idle threshold is what actually ends a
session, an hour of drift costs nothing -- but if you want the boundary exact, override the
window per season, or name one wide enough for both (`22:00` until `05:00`).

**Missed strikes fire once, late.** Every strike is a one-shot with `catch_up`
(`docs/cell-types.en.md` § Watchdog contract): a moment that passed while the colony was
down fires once on its next start, marked `hop.late`. Inside the night that strike is an
ordinary firing. Outside it, `./close` seals nothing -- a colony that comes back at noon
ends no session at noon -- and arms the next opening of the window instead.

## The protocol, row by row

The ingress pass, once per turn:

```
in_turn  -> select sessions (channel, closed 0)            phase look
look     -> a row of ANOTHER round (both set)? update closed=1 where closed=0   phase seal
         -> a row of this round?  update last_seen          phase touch
         -> none of this round? insert a new generation     phase open
         -> AND the turn onward on route 'turn' with hop.session_id
seal     -> rows_affected 1: ROUTE close with the sealed row's round
         -> rows_affected 0: nothing (someone else sealed it)
```

The night pass arms itself, once per new generation -- the stamp's successful `open`
insert, which the hive edge `./sessions -> ./close` carries here beside the stamp's own
copy (#1229):

```
open     -> rows_affected 0, or no night window: nothing
         -> outside the night: add night-close at the next opening     route night
         -> inside the night: the firing below, now
```

Once per firing -- the strike, `in_sweep`, or an open inside the night:

```
firing   -> select sessions (closed 0, last_seen < now - IDLE)   phase sweep
         -> (owed and heal-page beside it, GH #953/#954)
         -> select sessions (last_seen >= now - IDLE), oldest, limit 1   phase next
sweep    -> per candidate: update closed=1 where closed=0        phase seal   <- the guard
seal     -> rows_affected 1: ROUTE close (one per generation)
         -> rows_affected 0: nothing (someone else sealed it)
next     -> a row: add night-close at last_seen + IDLE + 1 ms     route night
            (never sooner than now + 1 s; a moment outside the night moves to the next opening)
         -> no row: nothing -- nothing is open, nothing is armed
late     -> a strike with hop.late outside the night: no sweep; add night-close at the next opening
```

The end of a call, no firing (#1401):

```
in_call_end -> no context.channel_node: nothing
            -> select sessions (closed 0, channel_node)              phase call-end
call-end    -> per row: bundle, reason call_ended                       phase call-seal
                 seal-done  update closed=1, owed '' where closed=0 and owed ''/NULL
                 seal-owed  update closed=1, owed 'call_ended:'+owed where closed=0 and owed = read mark
                            (only for a row that owes an answer)
call-seal   -> seal-done took: ROUTE close; else nothing (the answer's in_answered closes,
               or someone else sealed / moved the row first)
```

A sweep without a candidate and a lost guard race emit **nothing** (empty multi-send,
terminal by design) -- the same discipline as the collector this sits in front of.

The idle comparison never parses a timestamp on the row side: `last_seen` is a fixed-width
UTC stamp, so it orders lexicographically, and "older than the cutoff" is a store-side
`lt` on a string the close pass computed once.

## Carrying the sessions to another keeper (#471)

A session row decides whether a turn continues the conversation that is open or starts a
new one. A keeper reborn empty therefore greets somebody it has been talking to for a
year as a stranger — and nothing anywhere reports it, because opening a generation is a
perfectly ordinary event. That is why the ledger has to travel. Two lanes since 2.1.0:
`in_export` writes it out as a versioned document, `in_import` takes one part back into a
keeper that is already **running**.

**The document.** One content table means one part, and that part is also the last one —
which is what lets the completeness marker exist at all:

```json
{"format": "meclaw-session-export/1", "hive_template": "session-keeper",
 "export_id": "…", "exported_at": "…",
 "table": "sessions", "part": 1, "of": 1, "final": true, "absent": false,
 "key": ["channel", "session_id"],
 "schema": {"channel": "text", "…": "…", "audience_set": "text"},
 "rows": [ {"channel": "tg:42", "session_id": "tg:42-…", "…": "…"} ]}
```

`schema` is the store's own declaration, so `{"schema": …}` as line 1 plus one row per
line after it **is** a `sessions/seed/sessions.jsonl` — birth path and transfer path speak
one format. Since [#555](https://github.com/mmeyerlein/meclaw/issues/555) the EXPORT half
does not travel as messages at all: this keeper's own store writes that file itself,
through the substrate's `transfer` slot and inside the fence it declares in
`params.transfer.base_path`, with `seed/export_final.json` beside it as the completeness
marker — a directory without it is a prefix, and nothing else in it would say so. The
object above is therefore what an IMPORT part looks like, which is that file read back the
other way round.

**Where the export lands.** The shipped fence is the relative `export`, a directory of this
hive (GH #1234): what lands under it is the whole SESSION LEDGER — every turn of every session
this keeper holds — and it stays inside the keeper that holds it, so two generations never write
into one directory. An absolute path via `override_params` on `"talky/session-keeper/sessions"`
(or the path the keeper stands at) still works; collect the holders' directories into one place
before `build_import.py`.

**Wiring.** `params.required_drains` pairs each ingress lane with its exit
(`in_export → export_done`, `in_export → reject`, `in_import → dump`,
`in_import → reject`), and the mutation is refused unless all of them are drawn **in the
same mutation** as the ingress edge. An export nobody drains writes the whole ledger and
tells nobody where, and an undrained refusal makes a transfer that did not happen look
exactly like one that did. Keeper to keeper, the move goes through a DIRECTORY since #555
and no edge carries the document at all:

```json
[
  { "from": "./keeper-old", "to": "./transfer-drain",
    "condition": "has(hop.route) && (hop.route == 'export_done' || hop.route == 'dump' || hop.route == 'reject')" },
  { "from": "./keeper-new", "to": "./transfer-drain",
    "condition": "has(hop.route) && (hop.route == 'export_done' || hop.route == 'dump' || hop.route == 'reject')" }
]
```

`in_export` at the old keeper writes `<fence>/<dir>/seed/sessions.jsonl`; the file read
back the other way round — header line = schema, rest = rows — is the `in_import` part the
new one takes, which is exactly what
[`../../examples/memory-import/build_import.py`](../../examples/memory-import/build_import.py)
writes with `--after-boot`. Every drain stays a plain route test: that is what the
plainness rule above is about.
`crates/meclaw-cells/tests/misc_4/gh471_a_keeper_carries_its_sessions.rs` drives exactly this
shape and then asks the third question a row count cannot: a turn on the transferred
channel is stamped with the session the **source** keeper had open. A ledger that arrives
and is not read is a table, not a session.

**Applying the same part twice leaves the same state.** `params.schema` cannot express a
key, so a repeated `insert` would duplicate the row. The importer probes first: it parks
the part and the `(channel, session_id)` pairs the target already holds under one
`port_scratch` key, reads both back in a single `select`, and inserts only what is
missing. The target wins every collision — an import never updates and never overwrites,
so a generation this keeper already sealed is not reopened by a document from elsewhere.
That is what makes "send it again" the repair for any failure.

**A part that lost its round is refused whole.** A transfer is exactly where a
disclosure-governing column falls off quietly, so a `sessions` part whose declared
`schema` does not carry `audience_set` is refused with nothing written and
`hop.reject_reason = "missing_audience"`: a row whose round did not survive is a row that
may be told to anyone, and nobody downstream can reconstruct one honestly. A round that
is present but **empty** travels as it stands — empty means invisible, which is the
honest fate of a generation opened before its door declared one, and inventing one would
*be* the laundering. Nothing is recomputed on the way in. The firewall's porter has no
such gate and needs none: a rule names no audience.

**Through a member, the lane is the same lane four levels up (#475).** Nothing above this
hive used to forward one, so the sessions were the one table a rebuilt member came back
without. [`talky`](../talky/README.md) and [`assistant`](../assistant/README.md) pass
`in_export` and `in_import` straight through — no modifier, because the lane is named the
same on both sides of every one of those boundaries — and carry `export_done` and `dump`
back out, past [`member`](../member/README.md) to whoever asked. Since #555 this keeper's
own store writes the ledger beside the three holders' documents rather than handing parts
up to a cell of the member that files them.

**The directory is the keeper's own path, not its hive's name (since 2.2.2,
[#712](https://github.com/mmeyerlein/meclaw/issues/712)).** A generation holds one keeper per
talky -- `./talky` and, since `assistant@2.7.0`, `./talky-chat` -- and every one of them is a
`session-keeper`. Until 2.2.2 the porter filed its document under the constant hive name, so two
keepers of one generation would have claimed one directory and the second walk would have
overwritten the first. The porter now reads its own path off `envelope.target` and files under
the two segments above itself, the talky that holds it and the keeper node:
`<fence>/<dir>/<talky>/session-keeper/seed/`. `export_done` names that same path on
`hop.export_hive` (`talky/session-keeper`, `talky-chat/session-keeper`), the `dump` receipt on
`hop.port_hive`, and an import part is addressed with it on `hop.import_hive`. A keeper that
stands directly under a hive of its own (`/main/keeper-old/porter`) files under `main/keeper-old`
by the same rule -- two segments, whatever they are. Two things are asked of the caller and
neither is this hive's:

```jsonc
// the export, at the member's own path
{"target": "<member>", "header": {"hop": {"route": "in_export"},
                                  "context": {"assistant": "<generation>"}}}
// one part back, at the same path
{"target": "<member>", "header": {"hop": {"route": "in_import",
                                          "import_hive": "talky/session-keeper"},
                                  "context": {"assistant": "<generation>"}}}
```

`context.assistant` is the key a turn is addressed with, and it addresses a transfer for
the same reason: it is the member's container that knows which generation is which, and the
path on `hop.import_hive` is what the generation's own edges read to pick the keeper -- the
member routes every part whose address ends in `/session-keeper` into its generations, and
the assistant hands it to the talky whose name is the first segment. A part that names a
keeper and no generation has no address at all, and the container says
so as `no_route` rather than delivering it to a holder that would refuse it under some
other name. The refusal path is the one difference from the hive-to-hive shape above: a
porter refusal is normalised inside the talky and leaves the generation on `error`, beside
every other failure of that unit, rather than on `reject`.

**Birth is the other half, and it is a file.** A seed is read **once**, when the `cell.db`
is created, and inert for ever after. To give a keeper a past before it exists, write the
part as `sessions/seed/sessions.jsonl` and instantiate. `in_import` is the only way into
one that is already running — the two are complements, not a choice.

## What it is not

- **Not a summarizer.** The close request names a session; what the day was worth is
  decided by whoever consumes it. There is no LLM in this hive and no route to one.
- **Not a counselor.** "Is this conversation over?" is a model question and a later
  experiment. v1 answers "has this channel been silent for two hours, and is it night?"
- **Not a context assembler.** The turns, the window, the tool round and the memory bundle
  belong to the collector. The keeper adds an id to the envelope and keeps its hands off
  the body.
- **Not a deleter.** A sealed generation keeps its row. That is what makes a repeated
  firing silent and the history readable.

## Known limits

- **The turn rides through the lookup on the hop.** The stamp needs a store round trip
  before it knows the id, and a store reply carries the row rather than the conversation
  that asked for it -- so the inbound body travels as `hop.keeper_body` (a JSON string,
  promoted to context by the hive edge) and is restored one hop later. A pathological turn
  is therefore copied once into the header of two internal messages. Bodies that must not
  be copied belong behind a blob pointer.
- **A cold channel can mint two generations under a burst.** Two first turns arriving at
  once both find no open row and both insert one. The store has no unique constraint to
  lean on (constraints are deferred), so the next turn converges on the newest row
  (`order by opened_at desc, limit 1`) and the older one is closed by the next night. A
  duplicate generation costs an extra close request, never a lost turn.
- **The night is one window per keeper.** Per-channel time zones are not modelled; a keeper
  serves one local night.
- **More silent generations than `close_limit` take more than one strike.** A firing seals
  at most `close_limit`; the rest goes with the next strike, which `next` arms for the next
  row still inside the idle window. A backlog with no such row left waits for the next
  generation that opens, or for an `in_sweep`.
- **A refused order is not sent again.** The keeper draws no edge for `./night`'s
  `timer_op_error`: an order the timer refuses (`at_in_past`, when it ran out of its lead
  time in flight) leaves the night unarmed until the next generation opens and arms it again.
- **Instance-per-day is not this.** v1 runs the logical generation (same cells, new id).
  A talky that IS one day (R-OS-3's target picture) is the experiment after the wave.
- **A generation opened before its door declared a round has none, forever.** The column
  is written once, at the open, and never rewritten -- provenance is not a roster
  (ADR-0002 E12). Wiring `context.audience_set` onto the ingress edge therefore takes
  effect on the NEXT generation of a channel, not on the one that is currently running.
  What is already open closes with an empty round, and a consumer that needs one refuses
  that batch visibly rather than writing a row that claims everyone was present.
- **An export reaches this keeper only when the caller names the generation.** The lane
  crosses `member -> assistants -> assistant -> surface -> session-keeper` since
  [#475](https://github.com/mmeyerlein/meclaw/issues/475), but the member's fan-out edge
  is guarded on `context.assistant`: a member with two generations holds two ledgers, and
  they are not one document. (Within ONE generation every keeper is walked: since 2.2.2 each
  files under its own talky, so the directories cannot collide.) So an export that
  names no generation is the export the member always did, three holders and no sessions.
  That is a property of the address, not a gap in this hive.
- **A session is keyed on a channel, and a channel belongs to the member.** Since
  [#454](https://github.com/mmeyerlein/meclaw/issues/454) the channel names are the
  member's, not this hive's. A transfer into a colony whose channels are named differently
  therefore carries history whose referent is gone: the rows arrive, they are correct, and
  no turn will ever match them. Move a keeper with the channel names it was written
  against, or expect a ledger that reads as a full one and behaves as an empty one.
- **A part is a whole table.** There is no paging: a truncated part would lie about being
  a table. A ledger that outgrows one message has no shipped answer yet.

## Pins

- `crates/meclaw-cells/tests/misc_8/session_keeper.rs` -- the shipped `script_inline` against real
  stdin documents (the lookup, the lazy reopen, the idle cut, the guard) plus the night
  window of the shipped default.
- `gh1229_the_keeper_night_is_armed_by_an_open_generation` (meclaw-cells) -- `./night` ships
  no schedule; an open generation arms ONE strike for the next opening of the window, arms
  nothing for an empty window and is the firing itself inside one; the firing's `next` arms
  the moment the next generation falls silent; both new edges stand in the hive.
- `gh1229_an_imported_generation_arms_the_keeper_night` (same file) -- the store's answer to
  the porter's insert of a `sessions` row reaches `./close` (`./sessions -> ./close`,
  `ses_phase: import`) and arms exactly as an open does: the next opening outside the night,
  a firing inside it. A keeper that continues an imported generation ends it at night.
- the same file, colony level -- a running colony with a real store and a real timer: three
  turns with one id, a firing that closes nothing, a firing that closes exactly once, a
  repeated firing that stays silent, and the next turn that opens the next generation.
- the same file, the round of a generation (GH #273) -- the row records the set the door
  declared, a running generation never has it rewritten, every seal carries its own, and a
  generation without one says so instead of inventing one.
- `crates/meclaw-cells/tests/misc_2/gh1401_a_call_end_closes_the_phone_generation.rs` -- the
  call end with the shipped two-hour threshold: the phone generation closes in the same
  chain with `call_ended`, a chat generation of the same member stays open, a second call end
  seals nothing, the review downstream hears `in_closed`, a call end while the last answer is
  still on its way seals without a close and the answer's acknowledgement sends the one close
  (`call_ended`), and talky draws the lane beside the curator's.
- `crates/meclaw-cells/tests/misc_2/gh273_a_swept_close_reaches_the_memory.rs` -- the whole way:
  a conversation, a SWEEP that ends it, the shipped drain, and the episode row that lands
  with the room and the round the conversation was spoken in.
- `crates/meclaw-cells/tests/misc_4/gh471_a_keeper_carries_its_sessions.rs` -- two shipped
  keepers in one colony, wired with the single carrying edge: the walk leaves as ONE final
  part, the same document applied twice leaves the same state, and a turn on the
  transferred channel is stamped with the session the source keeper had open.
- `crates/meclaw-cells/tests/misc_4/gh475_a_member_reaches_the_keeper_it_holds.rs` -- the four
  levels in between: the shipped `talky`, `assistant` and `member` files carry the two
  lanes and the `dump` back out, the member names the generation, and a colony run drives
  one part from the member's own door into the keeper's store and back out again.
- `crates/meclaw-cells/tests/store_1/gh471_the_porters_mirror_their_stores.rs` -- the porter's
  schema mirror against `sessions/config.json`, column for column, plus the tables that
  stay behind by name and the document format that is this hive's alone. A mirror is the
  thing that rots silently: a column added to the store and not to the walk simply stops
  travelling, and the loss surfaces one colony later as an empty field nobody can trace.
- `crates/meclaw-cells/tests/misc_6/gh712_every_keeper_files_its_sessions_under_its_own_node.rs` --
  both keepers of one generation walked by one export: two directories under the run, two
  `export_done` naming two paths, and an import that puts each ledger back into the keeper at
  the same node of another generation; a flat pre-2.2.2 export lands in the default talky's.
- `crates/meclaw-cells/tests/misc_6/gh712_the_transfer_rim_of_every_talky_is_the_rule.rs` -- the
  porter reads its path and carries no hive-name constant, and a faked stdin under
  `talky-chat` writes into `talky-chat/session-keeper`.
