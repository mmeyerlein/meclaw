# `presenter@2.1.3`

When the decider is sure that something on the screen helps with what was just said,
something is shown. Every turn with text becomes **one** call to a fast decider over the
topics the installed apps declare; there are no trigger words. A sure verdict opens the
topic's window with a working hint and, in the same output, asks the owning app for its
data. Blocks then appear as their data arrives. Unsure, `none`, an error or the deadline:
the screen stays as it is and the answer stays text.

```text
presenter/          hive, an app (tag `app`): screen out [view, withdraw], back [event, receipt],
                    listens [turn, mutation_committed], in [in_verdict] (the turn's stamp),
                    out [part] (the topic table as a contribution, off by default)
  stage             code, resident, max_concurrency 1 -- the one decision maker
  decide            llm, provider "decisions" -- one call per turn, one `decision` back
  store             store -- tables shows, pending, journal, work
  clock             timer -- one one-shot `deadline` at a time
```

`stage` moves the one `deadline` by removing the standing order and adding the next. An order
whose moment has passed is not removed: it struck and is gone at the timer, even while its
strike still waits in `stage`'s queue, and the late strike only re-reads the deadlines. A
`remove` the clock answers `schedule_not_found` met an order that struck on the way; the order
is gone, so nothing leaves. Every other clock refusal leaves as `error` `clock_refused` (GH
#1047).

## The contract

An app takes part by declaring `shows` in its app block (the builder draws the edges for
`in_show`, `show_topics` and `show_data`). On every `mutation_committed` the presenter sends
`in_show {op: "topics"}`; the app answers `show_topics {topics: [...]}`, one manifest entry per
topic. The owner of an answer is `hop.show_app` (with `hop.show_at`), stamped by the edge
that carried it, never the body; an answer with an empty `show_app` is the "no app" default
edge and writes nothing:

```json
{"topic": "sample", "title": "Sample", "describe": "what the decider reads about it",
 "glyph": "S", "threshold": 0.7, "data_wait_ms": 4000, "standard": "brief",
 "candidates": [
   {"key": "brief", "block": "display-card", "describe": "a short summary",
    "set": "brief", "bind": {"title": "brief.title", "body": "brief.body"}},
   {"key": "rows", "block": "display-list", "describe": "the items as a list",
    "set": "rows", "bind": {"title": "=Items"},
    "children": [{"each": "rows", "block": "display-item",
                  "bind": {"k": "$.name", "v": "$.note"}}]},
   {"key": "slow", "block": "display-value", "describe": "a number that is costly to fetch",
    "set": "slow", "on_choice": true, "bind": {"value": "slow.n"}}]}
```

`describe` of the topic is what the decider reads -- there is no list of words. `topic` and
`key` are `[a-z0-9_-]` without a dot. One `standard` and at most five candidates; a candidate
carries only `key`, `block`, `describe`, `set`, `bind`, `children`, `on_choice` and (in the
presenter's own topics) `source` -- any other key refuses the topic; `block` is a
catalogue component with `block: true`, and every bound prop is a prop of it. **bind** is a
closed vocabulary: `"<prop>": "<set>.<field>"` reads `value.<field>` of the candidate's own
`set`, `"=<literal>"` is a literal, and the children under `children` (a list) repeat their
`block` once per row of the set named in `each` (again the candidate's own `set`), with
`"$.<field>"` reading the row. A raw (`html`) prop is bound only from a set's `value`, never
from a row and never as a literal. A topic that breaks one of these rules, a topic another app
already holds, and topics beyond 31 (alphabetically last) are refused with `in_show {op:
"refused", topic, reason}` to the app and get no row.

After a sure verdict the owning app receives `in_show {op: "data", topic, request, lead, also,
turn_id, sets, screen_audience}` (`screen_audience` is the stage's param as a sorted list, empty
when the screen has no round; apps that choose between rows of different rounds must only choose
among rows whose round covers screen_audience) (`request` is the turn's text, `sets` every set without `on_choice` plus those
of the chosen candidates) and answers -- in one part or several -- `show_data {topic, turn_id,
sets: {<name>: {value?: {...}, rows?: [{..., audience_set}], audience_set}}}`. A set counts only
when its `audience_set` covers the screen's round (`screen_audience`: `*` in the set, or every
member of the round; an empty round sees `*` data only); a set without an `audience_set`, or
with one that does not cover the round, shows nothing at all and counts as not delivered. A row with its OWN `audience_set`
is gated by it alone; a row without one inherits the set's. A set left with no row the screen
may see and no `value` counts as not delivered, exactly like a set that never came: it is not
kept, its lead waits for `data_wait_ms` and the window is withdrawn with `no_data` -- an empty
block, or a standard standing at once, would tell the screen that rows of other rounds exist. A `value` derived from rows carries
the intersection of their rounds as the set's `audience_set`. Data counts only from the app that
owns the topic (`hop.show_app`); any other answer is refused with an `error` (`foreign_data`). A
turn is done once every chosen block stands or `data_wait_ms` passes; then its words and data
leave the presenter's store. A newer turn of the same topic replaces the older one: the older
turn's deadline and late data no longer touch the window.

The decider's call is `{messages: [], decide: {state, questions}}` with the turn's text as `state` and
nothing else; the questions are `topic` (choice over every topic plus `none`) and per topic
`<topic>.lead` and `<topic>.also` (choices over its candidates; `also` with `none`; a topic with one candidate gets no `lead` question -- a choice needs two options -- and its standard leads). The window
is the view `show-<topic>`: a `display-pane` on the canvas (`topic show:<topic>`, context
`conversation`, relevance `0.8`, the turn's `turn_id`, `touched`), first with
`display-status kind working`, then with the lead -- or the topic's standard where the lead
cannot be placed -- and the also. A placed block is never taken back; with no placeable block
after `data_wait_ms` the view is withdrawn.

## Params of `stage`

| Param | Default | Meaning |
|---|---|---|
| `budget_ms` | 4000 | the verdict's deadline from the turn's arrival; later verdicts change nothing (`late`). Derived (GH #1097): `decide`'s `external_timeout_ms` 3000 (twice the slowest measured decision, 1007 ms, rounded up to the second) plus 1000 ms for the way back, so no verdict the decider may still deliver is `late`; `decide`'s backstop is 13000 (the chain's margin of 10 s) |
| `threshold` | 0.7 | confidence a topic needs; a manifest `threshold` wins |
| `data_wait_ms` | 4000 | how long an open window waits for a placeable block; a manifest value wins |
| `also_threshold` | 0.5 | confidence the second block needs |
| `screen_audience` | `[]` | the screen's round (canonical list) |
| `window_requires_star_data` | `false` | off, a window shows all of the member's data, also on a screen a third party shares (gated by the members of the screen's round that are in the turn -- another member's rows stay out); `true` is the way back to R-HP-9 (c): a window only on `*` data left after the screen's gate |
| `builtin_thresholds` | `{}` | a threshold of its own for one of the presenter's own topics (`search`, `work` and those of `builtin_topics`), by name, each in (0, 1]; a topic not named takes `threshold`, an app's topic keeps its manifest's |
| `work_hint` | `Working on it…` | the hint's text |
| `catalog` | the display's block copy | written by `scripts/display_sync.py` only |
| `observed_topics` | `["search", "work"]` | the presenter's own observed topics offered to the decider, and the apps' topics the turn's tool results fill (below) |
| `test_patterns` | a list of common test commands | substrings that make a bash command a test run |
| `builtin_topics` | the residents' topics | the presenter's own topics with declared sources |
| `verdict_source` | `selector` | where a turn's verdict comes from: `selector` is the one call above; `stamp` takes it from the talky's stamp on `in_verdict` and makes no call (see below); anything else is `selector` |
| `form_rungs` | `{active: focus, accompanying: relevant, referring: relevant, none: none}` | the stamp's screen form to a rung; a value other than `focus`, `relevant` or `none` keeps the shipped entry, `urgent` cannot be named |
| `settle_ms` | 600 | how long the frame of a window that is done takes to come to rest, once |
| `part_target` | `""` | a target, and the topic table leaves on the lane `part` as a contribution to its section (see below); `""`, the lane is silent |

The built-in topics `digest` and `research` (GH #976) show the last result of the daily
digest (standard `last`, a `display-card`; variant `recent`, a list) and of the research
assistant (standard `answers`, a `display-list`; variant `latest`, a card), read with op
`last` on the residents' road. Every row of those answers carries the round it was made
for, and a `value` that carries its own `audience_set` (the card's newest row) is gated by
it like a row: a screen sees a result only when that result's round covers it, and a set
of the residents' road never reaches a screen wider than the member's round.

The decider is `decide` (`PRESENTER_DECIDE_MODEL`, `PRESENTER_DECIDE_BASE_URL`, e.g.
`https://openrouter.ai/api`, and a `credential_grant_id` for its key, which lives in the vault:
`meclaw --vault-add cred:openrouter`, #801). Empty
model: every turn ends as `no_selector` and nothing is shown. A model registry can push a package through the
`in_model` door straight onto `decide`; as shipped no such edge is drawn, and a refused push
leaves as `model_refused`. The door drops the hive's inner context, and a refusal that does not
name this decider (a push for another cell, or one without `subscriber`) leaves as `error`
`decide_refused`, never as a dead letter inside the presenter.

`decide` names its app at the provider: `http_referer` / `x_title` (`${OPENROUTER_HTTP_REFERER:-https://meclaw.ai}`, `${OPENROUTER_X_TITLE:-MeClaw}`, the form of the memory-hive cells) go out as the `HTTP-Referer` / `X-Title` headers; a set renames the app through `override_params` on `decide`.

**The decider's key can be a grant** ([#976](https://github.com/mmeyerlein/meclaw/issues/976)),
exactly as on the talky and cogny brains. `decide` carries `credential_grant_id` (empty as
shipped, which is no grant) and `credential_wait_ms` (30000). Installed with a grant and an
**empty** `api_key` -- the empty key is the switch, a key in the config counts as a credential --
the first turn is parked, the decider sends `credential_request` with the grant handle and a
fresh recipient key, and the member's own `access` answers `in_sealed` with the sealed box,
which is opened in RAM and written nowhere. The rim names `./decide` as the connect point of
both lanes (`at`), so the member draws them as v-lanes straight between `./access` and
`./apps/presenter/decide`; the decider's own exits never carry a `credential_request` into
`stage`. The request is the one emission of `decide` without a `finish_reason` (it
comes before any model call): the contract keeps `finish_reason` required and names that one
route in `optional_on_route`, so a decision that lost it still breaks the contract. A round that does not come back in `credential_wait_ms` ends every parked turn on
`credential_pending`, which reaches `stage` as an error verdict: nothing is shown. The builder's
`install_app` renders the whole road from one `credential` object in the wish
(`{"cred_ref", "subject", "expires_at"}`): both params on `decide`, the two v-lanes with the
requester `app:presenter/decide`, and the grant with its birth event through `seed_rows`.

## Its own topics: tool results are data

Since 1.1 the presenter observes the tools of the generation it is installed for: its app
block declares `observes_tool_calls` (`web_search`, `web_fetch`, `bash`, `file`, `edit`, `weather` --
the occupants of a generation's own `./tools`) and the string form of
`observes_tool_results`, both onto `./stage`. Installing it therefore needs a `generation`.
A call or a result is **data and nothing else**: it opens no window and asks the decider
nothing. Every observed call becomes one row of the table `work` (tool, a short summary, the
path of a file tool, its state and exit code, the call's round; at most 50 rows per session,
the oldest leaves -- a view, the colony log stays the record); a result fills in its call's
state, and a result whose call was not observed is dropped. A call belongs to the turn its
`turn_id` names, else to the newest open turn of the same round.

Why the string form of `observes_tool_results` and not the object form: the string form
hears the two producers of the generation -- its `./tools` and the member's
`./memory-hive` -- and never another app, whose result could carry a round that app wrote
itself; the round of a hit is taken only from a result of the generation. The
`./memory-hive` edge of the string form is not bounded to the generation (it answers every
generation of the member); the presenter binds it anyway, because a result counts only when
its call id is one the presenter saw leave this generation's surfaces
(`observes_tool_calls` is drawn from them alone). The object form works too since the tool
hive and the memory stamp `hop.tool_name` on every result; it is not used here.

Two topics of its own are offered to the decider beside the apps' (`observed_topics`; an app
may not hold their names):

- `search` -- "results of a web search the assistant ran for this request". The hits of the
  turn's `web_search` results (title, site, snippet; links only `http(s)`), stamped with the
  round the result carries; a result without one shows nowhere. Candidates `results` (the
  standard, a list of at most six), `top` (a card of the first hit) and `sources` (a table of
  sites). `data_wait_ms` 15000: the result comes seconds after the verdict, the hint bridges.
- `work` -- "what the assistant is working on right now". The rows of the turn's own
  session (the session its calls ran in, else the newest in the turn's round) the screen may
  see: `steps` (the standard, at most twelve), `files` (the paths touched) and
  `tests` (the verdict of the last bash command that matched `test_patterns`). A shell
  command is named only "test run" or "shell command"; no file content and no command
  output ever reaches the screen.

**An app's topic takes the results of its turn** when its name stands in `observed_topics`
and one of its candidates binds a set that carries the exact name of an observed tool (a set
`weather` is the set of the tool `weather`). The result of that tool fills the window of its
turn, whichever tool it is and whichever app owns the topic: every result of the turn is one
row of the set (a JSON object is the row, anything else the row `{text}`), in the order of
the calls, under the round the result carries. The app is still asked and its own set fills
the window as long as no result of the turn is there; the first result takes its place, and
the app's set of that name is not taken again. Once a result of the turn is there and until
the window is done, the candidate that binds the tool's set (the first such in the manifest)
leads the window, even when the verdict chose another lead; that lead leaves, the verdict's
further block stays, and without a result the verdict's lead stays. A result whose call was
seen before the stamp of a turn that came without a `turn_id` finds the turn by the id the
result carries. Such a window waits at least 15000 ms for its
data and, on the stamp way, is not done while no result of the turn stands in it or a call
of the turn is still running; `data_wait_ms` ends the wait with what stands. On the selector
way a set never changes once it is there: the window is filled once, when no call of the
turn is running any more (a verdict that comes while a call runs places none of the results
yet), and an app's set that came first stays. A result is kept only for a turn in flight and
only where such a topic stands; no observation opens a window. Without the topic's name in
`observed_topics` nothing of this applies to the topic. The rows of `work`: while `search` or
`work` is observed every listed tool is a step, as before, so from the factory a call of
`weather` stands as the step `weather: <place>` in the window `work`; with app topics alone
in the list only the calls of the tools they take are rows.

A topic of `builtin_topics` may give a candidate a **source** instead of an app (an app's
topic may not): `"source": {"read": "<resident>", "hop": {...}, "body": {...}, "rows":
"<path>", "value": "<path>"}`. The app block declares `reads_residents` (all nine residents
a source may name -- the member's seven plus the daily digest and the research assistant, GH
#976), so the builder draws the road and installing needs the member's person
too. After a sure verdict `stage` sends one `resident_read` per wanted set: `hop.resident`,
`hop.op_id` (`<turn_id>/<set>`) and the source's hop keys (`op`, `recall_query`,
`memory_tier`), with the source's body; a string that is exactly `$request` becomes the turn's
text. The answer comes back as `resident_answer` with `hop.resident_status` and
`hop.resident_round`, the round the builder's edge asked in. `rows`/`value` are dotted paths
into it (digits index a list, a string met mid-path is read as JSON, `""` is the whole body).
The set's round is `resident_round` and nothing in the body: without it the set shows
nothing. A refusal or an error is a set without data.

**The model registry** announces the decider as `{cell_path: "<presenter>/decide",
start_model: "", requirement: <decide's requirement>, protocol: "decisions"}`: born without a
model, filled from the registry's decisions rows and pushed through `in_model`. The shipped
decisions rows name no `base_url`, so a push leaves `decide` on the endpoint its set gives it
(`PRESENTER_DECIDE_BASE_URL`). A row that does name one is followed only to an origin listed
in `decide`'s `base_url_allow`, which ships empty (the template names no provider): the set
lists that endpoint there (`override_params`) or sets `PRESENTER_DECIDE_BASE_URL` to it; any
other endpoint is refused (`model_refused`) and the registry records the refusal.

## The verdict from the stamp

With `verdict_source: stamp` the talky has judged the turn already, and the presenter asks
nobody. Its stamp arrives on `in_verdict` -- the parent's edge restamps the talky's
`stamp` exit -- as `{stamp: {turn_id, audience_set, screen: {topic, confidence, lead,
further}, screen_form}}`; the form comes only from the decider's stamp, as its product
choice `screen_form` (talky has no screen judge since GH #1719). The verdict is read like the
decider's: an unknown topic
or candidate is no choice, `confidence` counts against the topic's threshold, and `further`
stands beside the lead when that confidence reaches `also_threshold`. A turn the stamp never
reaches ends at `budget_ms` as `timeout`; a stamp without `screen` (a `clarify` turn) opens
nothing and journals `no_topic`.

A stamp and its turn are one turn when they share a `turn_id`. In a colony the turn often
has none -- the apps level fans it out before the session keeper gives it one, while the
stamp carries the keeper's -- so the presenter joins them by the same rule as a tool call:
a stamp whose `turn_id` no record carries takes the newest open turn of the same round that
came without a `turn_id`, has no stamp yet and is younger than `budget_ms`, and keys it by
the stamp's `turn_id`; a turn without a `turn_id` gives its words to the newest open stamp of
the same round that still waits for them. The same round means the same members; a round on
one side only never joins, no round on either side only on a screen without a round. A turn
with a `turn_id` is never taken by another stamp.

A sure verdict opens the window **under construction** at once: the first child of its
`display-stack` is `display-status kind building` (a pictogram, no text), then one
`display-skeleton` per chosen candidate (`block`, the literal `title` of its binding, and
`lines` -- 3 for a list, else one per bound prop), all from the manifest, never a data
value; the stack says `build: building`. The data request leaves as above, once the turn's
words are there (the stamp may come first). Blocks take their skeleton's place; until the
window is done, a set that comes again rebuilds the blocks bound to it. **Done** is the lead
(or the standard) standing with nothing chosen still waiting, or `data_wait_ms` passing
with a block standing: the pictogram and the skeletons leave in one write, the stack says
`build: done` and `settle_ms`, and the turn closes. A done window is frozen. No placeable
block within `data_wait_ms` withdraws it.

The screen form sets the window's `relevance` -- the presenter writes no rung, the curator
does: `active` -> `focus` -> `1`, `accompanying`/`referring` -> `relevant` -> `0.8`,
`none` -> no window (`form_none`). Until a form comes the window stands at `relevant`; a
later `active` lifts it (an own-prop change, an app touch) and a later `none` withdraws it,
both only before done. A later stamp of the same turn with another topic withdraws the
window and opens the new one; with other candidates it rebuilds the skeleton. Without
`verdict_source: stamp` an `in_verdict` is heard and answered with nothing.

## The topic table on `part`

With `part_target` set (D58 judge, GH #1480; formerly the switch `screen_topics`) the
presenter says which topics a screen can show, as a contribution to the section of that
target: the table the decider is asked over -- its own topics, then the apps' accepted ones,
filtered exactly as for the decider -- leaves `stage` and the hive as `part {target, source:
"presenter", value: [{name, purpose, candidates}]}`, sorted by name, `purpose` being the
manifest's `describe` and `candidates` the topic's candidates as `[{key, describe}]` in the
manifest's order (#1368). A topic without candidates leaves the field out. It leaves once on
boot and again whenever the table changes (an app's topics accepted, changed or withdrawn),
never per turn, and without a round or a subject: the screen is the same for everybody in
front of it; a refused topic is no change. Its taker is the curator of the composition whose
model reads the screen, on its lane `in_part`: it keeps the value unread and hands it to
every view of the target as the leaf `presenter` (talky's `./route` asks its lead question
over it); the parent draws that edge and names the target in the set. Shipped `""`, the lane
is silent, so a parent without an edge for it sees nothing dead-letter, and the selector way
emits what it emitted before. The lane is not in `template.json`'s `app` block: that block is
the builder's closed vocabulary (`APP_KEYS`), and the builder draws no edge for it.

## The journal

One row per turn: `turn_id, topic, p, lead, also, fallback, late, t_verdict_ms,
t_window_ms, t_content_ms, model, at, audience_set, missing`. `fallback` is one of `none` (the lead
stands, or the one block of a topic with one candidate), `unsure`, `no_topic`, `timeout`, `error`, `no_selector`, `invalid` (the standard
stands instead of the lead), `no_data` (withdrawn, or never opened), `foreign_round` (no member of the screen's round is
in the turn's round, or the turn has none: the decider is not asked and nothing opens -- a
window alone would tell the screen what someone else asked; a screen without a round skips this
check), and `form_none` (the stamp's screen form said `none`). A member's turn on a screen a third party shares is asked as usual and its window
shows all of the member's data (R-HP-18); with
`window_requires_star_data` on, its window opens with the first block bound from `*` data (the
window time is then the time to that block), and without such data it journals `no_data`
with nothing shown. The three times count from the turn's
arrival at `stage`: to the verdict, to the emission of the window, to the first block. The
row never carries the turn's text. On the stamp way the row adds `verdict_source` (`stamp`; the store's default for every other
row is `selector`), `t_building_ms` (to the window under construction), `t_form_ms` (to the
first screen form, empty without one), `t_done_ms` (to done), `form` (the screen form the
turn ended with; a turn that ends -- done, timeout or any fallback -- without one takes
`referring`, whose rung `relevant` is the window's standing weight, so the default moves
nothing and never gives the focus without a verdict) and `form_late` (1 when the judge's
form came after that default; it changes nothing on the screen), and is written again at
done. `missing` is the JSON list of question keys the decider
left unanswered (`[]` for a whole verdict): a missing `topic` is an `error` (nothing opens), a
missing `<topic>.lead` lets the standard lead (`invalid`), a missing `<topic>.also` places no
also, and another topic's missing questions change nothing.
