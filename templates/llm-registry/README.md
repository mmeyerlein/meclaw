# `llm-registry@2.17.0`

The one way to operate models in a colony -- as one hive of existing cell types. No new cell
type, no Rust, and **no model in any resolution**: a registry that needed a model to pick a
model could not repair one. Every push is decided by deterministic code over tables. The one
`llm` cell in here translates a cell's prose requirement into a catalogue row at most once per
change; its answer is a row like any other, its own model is a start value the registry never
resolves, and when it fails the last resolution stays.

Four cells:

| path | type | role |
|---|---|---|
| `store` | `store` | the catalogue: `models` (one model package per row), `tiers`, `overrides`, `subscribers`, `translations`, `open_questions`, `credential_waits`, `resolutions`, `incidents` |
| `select` | `code` | the read port -- requirements in, ONE resolution out, or a refusal |
| `hand` | `code` | the write hand -- resolves every subscriber by one precedence and pushes a model package into each brain whose package changed, **on call** |
| `translate` | `llm` | the translator -- a prose requirement and the active catalogue in, `{model_id, reason}` out, asked only when a (requirement, catalogue) pair has no answer yet |

No `probe`, no `clock`, and no control loop: the registry moves when it is told to, and the
translator is asked only by an op that finds a question unanswered. Incident-driven automatic
remapping is the target picture in [GH #130](https://github.com/mmeyerlein/meclaw/issues/130),
and a test in this repo pins the absence of the loop so it cannot arrive by accident.

Since 2.2.0 ([#855](https://github.com/mmeyerlein/meclaw/issues/855)) `meclaw-os` instantiates
this hive as `/os/llm-registry`, every brain an assistant is grown with becomes a subscriber of
it, and the package reaches the brain through the `in_model` door of `talky` and `cogny`. Since
2.3.0 ([#858](https://github.com/mmeyerlein/meclaw/issues/858)) so do the four llm cells of every
member's memory hive and the shell's own `argus/judge`, each through its composite's door.
`2.2.1` repairs the two doors: they clear the keys of the internal store round trip, so a
message from outside cannot pose as a store answer (see "Cells and lanes").

Since 2.3.0 ([#858](https://github.com/mmeyerlein/meclaw/issues/858)) a subscriber may state in
prose what it needs -- the `llm` param `requirement`, which its template writes -- and the
registry chooses a model for it from the catalogue (*Prose in, a model out -- once per change*,
below). The catalogue ships real rows of a hosted provider, and the operator keeps it on
`in_hand`.

Since 2.3.1 ([#863](https://github.com/mmeyerlein/meclaw/issues/863)) a push the addressed cell refuses comes back: on the road the push came by,
to a third door, `in_refused`, and the subscriber row says `refused` and why until the next push
or a `reset` (*A refused push*, below).

**Upgrading to 2.3.0: the shell's judge and every member's memory now follow this hive.** In
`meclaw-os` `argus/judge` and the four llm cells of a member's memory hive run what the registry
resolves for their need, before the `.env` start value they fall back to. A push carries the
`base_url` of the catalogue row it resolved to, and an `llm` cell takes a run-time `base_url`
only when it is its own start endpoint or its origin is in `params.base_url_allow`; the shipped
cells have no list. Whoever points a cell at an endpoint of their own (`ARGUS_JUDGE_BASE_URL`,
`MEMORY_LLM_BASE_URL`) keeps it there with `pinned: 1`, with a `target` replacement onto a
catalogue row of that endpoint, or by not subscribing it -- `builder/compose`, born on
`LOCAL_LLM_BASE_URL`, is not announced for exactly this reason. Otherwise the cell refuses the
push (`invalid_input`), keeps what it runs, and -- since 2.3.1 -- the refusal comes back to this
hive: `show` names the refused model beside `refused` until the next change. A lock
(`gh858_every_llm_cell_states_its_need`) holds every subscriber the shipped tree announces to an
endpoint the shipped catalogue's pushes can land on, in the default environment.

**Upgrading to 2.3.1: a refusal needs its way back.** The store grows two columns of
`subscribers`, `refused` and `refused_at`, at the next spawn (additive, every row kept). The
refusal travels on edges this hive does not draw: in `meclaw-os` the shell's three mirror edges
(since `meclaw-os@1.10.1`) and, for a generation or a member grown by the builder, one way back
per composite beside its push edges (since `builder@1.15.1`). A generation grown before that has
none; draw one per composite at `/os/orgs` -- `{"from": "./<…>/talky", "to": ".", "condition":
"has(hop.route) && hop.route == 'model_refused'"}` -- or its refusals dead-letter `no_route`, as
loudly as before and still not in `show`. No op and no command changed.

Since [#993](https://github.com/mmeyerlein/meclaw/issues/993) a row's `package` may carry
`supported_params`, the sampling fields its model takes (`temperature`, `top_p`, `reasoning`,
`reasoning_effort`, `thinking_token_budget`). The push hands it to the cell, which then sends only
those and names every sampling field it left out in `hop.dropped`; a row without it pushes a
`$reset` of the key, and the cell sends what it always sent.

Since [#1000](https://github.com/mmeyerlein/meclaw/issues/1000) every `active` row on a chat or
responses wire carries that list, and the list is measured, not written: a conformance tool sends
one request per sampling field to the model's endpoint under strict routing, and a field counts as
taken only when the endpoint accepted it and lists it for the model (a gateway lets a field it does
not know pass unchecked). The record of each row lies in
`crates/meclaw-cells/tests/fixtures/conformance/<model_id with / as __>/measured.json`, and
`h5_the_catalogue_matches_the_measurement` keeps the row's list equal to its `taken` set. To change
a list, measure the model again and replace its record; `docs/cell-types.en.md` § `llm`, provider
conformance, says how. A `decisions` row and a `retired` row carry no list.

## Two layers: the start value and the registry

This is the division of labour, and everything else in this template follows from it:

| | the start value | this hive |
|---|---|---|
| answers | *what is this cell born on?* | *what does it run now, and why?* |
| comes from | the cell's params at instantiation (`${ctx.model}`), a `.env` key at boot (`${MODEL_*}`) | the catalogue, the replacements, the translation of its requirement, the tier index |
| states its need | `requirement`, prose in the template, immutable (since 0.46.0) | the translation of that prose against the catalogue, stored with its reason |
| changes take effect | at the next birth or boot | immediately, as a params-only message |
| holds | one string per cell | the whole model package, and the reason it was chosen |

So the start value is the **birth certificate** and the registry is the **living record**. They
do not compete: a cell is born on its start value, and from then on the registry is the only
thing that moves it without a restart -- and when nothing in the registry applies any more, it
puts the cell back on exactly that start value with a `$reset`, or with that model's package where
the catalogue carries it (*The push*, below). A cell cannot ask what it should
run, because **a cell cannot read the colony**; the registry pushes. Without `meclaw-os` there is
no registry, and a cell keeps its start value and the substrate's params road
(`docs/cell-types.md` § `llm`).

## The model package

A catalogue row is a **model package**: everything a brain needs to run that model and nothing
it is born with.

| package key | where the row keeps it |
|---|---|
| `model` | `model_id` |
| `base_url` | `base_url` (empty = the cell keeps its own endpoint) |
| `wire_dialect` | `wire_dialect` (`chat_completions` or `responses`; empty = the cell's own; `decisions` marks the row's protocol and is never sent; a `messages` row sends `wire_dialect: null`, see below) |
| `provider` | derived from `wire_dialect`, never the `provider` column: `anthropic` on a `messages` row, `openai` on every other llm row; a `decisions` row sends none (GH #1273) |
| `credential_ref` | `cred_ref` -- the vault name of the credential the cell asks the access hive for; empty = not sent, so the cell keeps the credential of its own grant (GH #1273) |
| `model_prompt` | `prompt` -- the lines this model needs in every system prompt and no other model does; the brain puts them FIRST in its system part |
| `cache_mode`, `cache_ttl_s`, `context_window` | the columns of the same names -- how the model's provider caches a prompt prefix and for how many seconds, and its window in tokens; empty or 0 = the cell keeps its own (GH #890) |
| `max_output` | the column of the same name -- the most tokens the model generates in one answer, as its provider lists it (the note names the source); 0 = not stated. A brain that names no cap of its own asks for exactly this, and one that names a cap never asks for more (GH #1037) |
| `input_soft` | the column of the same name -- the prompt size in tokens from which a rebuild of the window pays (25 % of `input_hard` in the shipped rows); 0 = not stated. The brain only stamps it (`hop.input_soft`), the curator reads it (R-HK-15/16) |
| `input_hard` | the column of the same name -- the largest prompt in tokens the brain sends this model; above it the call is refused without a model call (`invalid_input`, kind `input_over_hard`). 0 = no bound |
| `cost_in` | the column of the same name -- list price of a million prompt tokens in cents, stamped as `hop.cost_in` |
| `cost_cached_in` | the column of the same name -- the price of a million prompt tokens read from the provider's cache, in cents and with fractions (`pricing.input_cache_read` of the listing), stamped as `hop.cost_cached_in`. The row's `cost_cache_write` (cache write price) stays in the catalogue and is not pushed |
| `price_tiers` | the column of the same name (GH #1318) -- the price steps of a model that bills a long prompt dearer, above the base step `cost_in`/`cost_out`: a list of `{"above_input", "cost_in", "cost_out"}` with an optional `cost_cached_in`, `above_input` rising (the step applies to a prompt of more tokens), each under the row's window. `model_upsert` refuses a list that is out of order, misses a price or holds a step at or over the window of the row it will stand in (`invalid_model_field`); a step without a cached price is stamped with its input price as the cached one (no discount assumed); `[]` (the default) = one price, and nothing is pushed. The brain stamps the step its prompt falls in as `hop.cost_in`/`hop.cost_cached_in`, so the curator weighs a long window at the price it is billed at. A price lives in the columns, never in the `note`: a test refuses a note that states one |
| `chars_per_token`, `tokens_per_image` | `package` -- the rates the brain's window estimate counts a prompt with against `input_hard` and `context_window`: bytes of text a token (fractions allowed) and tokens an inline image. Every shipped row states them and its note names the source; a row without them leaves the brain its cautious defaults, three bytes and 1024 tokens (GH #1085) |
| `output_tps` | the column of the same name -- the model's measured slow output rate in tokens per second; a row without a measurement brings the rate of the slowest measured row, at most 42 tokens a second (`UNMEASURED_OUTPUT_TPS`, the slowest rate ever measured on a catalogue row, GH #1525), a catalogue without any sends none. A brain that opts in (`external_timeout_from_chain`, `talky/quick` as shipped) derives its operation timeout from it after a push, by the timeout chain of `docs/cell-types.md`; every other brain only shows it in its params line (GH #1350) |
| `tool_choice_required` | `package` -- whether the model's host takes a forced tool call; absent = it does. `false` on a row whose pinned host refuses `tool_choice: "required"` (`openai/gpt-oss-120b` on its pinned host: HTTP 404, the gateway's tool compatibility filter drops the only endpoint): a call whose `tool_scope` requires a tool then goes out on `auto`, and the brain says so once per package and waking (`require_degraded`, GH #1260) |
| `tool_form` | `package` -- the form the model writes its tool calls in; absent = the classic form, one call object per tool. The one value is `code`: the model writes its tool calls as code. `model_upsert` refuses any other value (`invalid_model_field`, field `package.tool_form`). The brain never sends it to the provider; its package line carries it to the curator, which builds the window by it. The core seed sets it on no row; a colony's set does (GH #1665) |
| `reasoning_effort`, `reasoning_wire`, `reasoning`, `thinking_budget`, `max_tokens`, `temperature`, `external_timeout_ms`, `provider_extra` | `package`, a json object; any other key in it is dropped and never reaches a cell |

The key list is the llm cell's own (`MODEL_PACKAGE_KEYS`, GH #853), read at start from this
template's `package-schema.json` in the colony's template tree (`--templates`) (GH #1678, `docs/config.md` § Schema file of the model package),
and a template test holds the hand's copy against it. The registry names model **and** provider (GH #1273): the package
carries the wire the cell speaks (`provider`) and the NAME of the credential (`credential_ref`),
never a key. The cell's grant (`credential_grant_id`, immutable) is only its channel to the
member's vault; the access hive delivers the named credential when its catalogue lists it in the
grant's class (`cred_refs`, class `llm`) and refuses it otherwise. A new provider is therefore a
vault deposit, a `cred_refs` row and a registry row -- no rebirth. `api_key` and the rest of the
auth dimension stay immutable per cell. A package that names a `base_url` is taken only by a
brain whose `base_url_allow` lists that origin (GH #853); a brain without the list refuses the
whole push, loudly, on its error lane. A row with an empty `base_url` is how a catalogue says
*this model lives where the cell already points*.

**Two pools: llm and decisions (GH #957, GH #1273).** A row whose `wire_dialect` is
`decisions` is a typed decisions model (typed questions about one state in, typed answers out),
served only to a cell born with `provider: "decisions"`. Every other row -- chat
(`chat_completions`, `responses`) and native Messages (`messages`, GH #1242) -- is in ONE pool,
`llm`: an llm cell switches between the chat wire and the native wire on a push, so a chat cell
can be moved onto a `messages` row and back. A subscriber states its protocol with
`"protocol": "decisions"` on `subscribe` or in its announcement entry (absent = chat;
`"anthropic"`, the form of GH #1242, stays valid and lands in the llm pool), and every
resolution -- targeted, global, prose, tier -- skips a row of the other pool, so an override can
never hand a decisions cell an llm model or the reverse; `select` takes the same `protocol` key.
A decisions subscriber may state no start model at all: it is born on an empty one and waits for
the registry. Its `base_url` is the service root without `/v1` (example
`https://openrouter.ai/api`; the cell appends `/alpha/decisions`), and its push never carries
`wire_dialect`, `provider` or `credential_ref` (they land in the `$reset`, so the cell keeps
what it was born with). The translator is shown every non-`explicit` llm row.

**A switch of provider is one push (GH #1273).** The push of a `messages` row carries
`provider: "anthropic"`, the row's `base_url`, its `credential_ref` and `wire_dialect: null`
-- `null`, because the `$reset` alone would bring back the dialect the cell was born with, and a
cell on the native wire takes none. The push of a chat row carries `provider: "openai"` and its
gateway `base_url`; with no `cred_ref` on the row, `credential_ref` is in the `$reset` and the
cell asks with its grant's own credential again. The cell takes the switch only onto an origin
in its `base_url_allow` (talky's `brain` and `quick` and cogny's `brain` list the gateway and
the native host); any other cell refuses it on its error lane. The switch applies from the next
call; the cell is not reborn.

## The precedence

`hand` resolves each subscriber with ONE deterministic function over five tables -- `models`,
`tiers`, `overrides`, `subscribers`, `translations` -- and nothing else. Highest rank first:

| rank | what decides | reaches a pinned subscriber? | `reason` |
|---|---|---|---|
| `target` | an active `target` override whose `match` is a path prefix of the subscriber (on segment boundaries; the longest prefix wins, then the newest) | **yes** | `override_target` |
| `global` | an active `global` override whose `match` is the subscriber's BASE model -- its translation, else the tier's model, else its start value | no | `override_global` |
| `prose` | the translation of the subscriber's `requirement` (since 2.3.0); while there is none, the prose model the subscriber already holds | no | `prose_translated` |
| `tier` | the active row of the subscriber's `tier` -- for a subscriber that states no requirement, or one whose requirement has no active translation and holds no prose model | no | `tier_active` |
| `start` | none of the above: the start value the cell was born on | -- | `start_value` |

`prose` replaces `tier` where a requirement stands: a cell that said in prose what it needs is
resolved by what that prose chose, not by a tier. Until a new or changed requirement is
answered -- or while the translator fails, or its answer was refused -- the cell stays on what
it holds: the prose model it was on (`base_model` in `subscribers`, if still active), else its
tier, else its start value. So a change of prose moves a cell ONCE, when the answer is a row,
and never through its start value first. A subscriber without a requirement resolves exactly as
in 2.2.0.

A candidate whose model has no ACTIVE catalogue row is skipped and the next rank decides: a name
without a package would move a cell onto something nobody described. Only the start value needs
no row -- the cell already holds it; where it has one, its package is pushed (*The push*, below).
A `global` replacement replaces the base model and never
the result of another replacement, so `X -> Y` beside `Y -> Z` is two statements, not a chain.

**`pinned: 1` means "the start value, unless addressed".** A pinned subscriber resolves to its
start value or to a targeted replacement, and to nothing else: a tier or a global replacement
passes it over, and one journal line (`hand_skipped_pinned`) records that it did. A **targeted**
replacement reaches it anyway -- it is the operator's statement about exactly this cell, and a
pin is a statement about everything that is not addressed at it. The pin is part of the ONE
deterministic function above, so it does not remember what the cell ran before: pinning a
subscriber that a tier or a global replacement had moved resolves it again and pushes it back to
its start value (a `$reset`). To hold a cell on a particular model, pin it AND target it.

## The push

A push is a **params-only** message -- an empty `system` slot and no `messages` -- sent on `update` with
`hop.subscriber` (the brain's cell path) and `hop.rank`:

```json
{"system": {},
 "params": {"model": "provider-b/model-large", "base_url": "https://gateway.example/api/v1",
            "wire_dialect": "responses", "reasoning_effort": "medium", "max_output": 128000,
            "input_soft": 250000, "input_hard": 1000000, "cost_in": 10, "cost_cached_in": 1,
            "model_prompt": "…", "provider": "openai",
            "$reset": ["reasoning_wire", "reasoning", "thinking_budget", "max_tokens",
                       "temperature", "external_timeout_ms", "provider_extra",
                       "cache_mode", "cache_ttl_s", "context_window",
                       "supported_params", "credential_ref"]}}
```

It carries the WHOLE package and `$reset` for every package key the package does not set, so no
key of an earlier package survives a model change. Falling back to a start value the catalogue
does not carry, or to a pinned subscriber's, is the reset
alone: `{"system": {}, "params": {"$reset": [<every package key>]}}`. A start value that is an
active row of the subscriber's protocol is pushed as that row's package, like any other rank, and
the push goes out with the subscription
([#1261](https://github.com/mmeyerlein/meclaw/issues/1261)): a brain born on a catalogue model
runs on that model's package from its first call -- `cache_mode` and `cache_ttl_s` included,
without which it stamps no `hop.cache_expires_at` -- and not only once its requirement is
translated. A pinned subscriber gets no such push: the pin keeps it on exactly what it was born
with, its own endpoint included. The `llm` cell merges the overlay into
its live params, persists it in its own `cell.db` and emits **nothing** -- no inference, no
provider call, no tokens -- and it survives wake and respawn, because the overlay is replayed
over the birth params.

**Only when the package changed.** Each subscriber row keeps `package_hash`, the hash of what
was last pushed (empty for *nothing pushed, a start value without a package*). An op that resolves a subscriber
to the same bytes sends nothing, so repeating a replacement, re-announcing a known brain or
remapping a tier onto the model it carries already costs no message at all. The empty `system`
slot is what makes the body a valid message at all (`ubf-body.json` wants `system`,
`messages` or `attachments`); a body carrying only `params` would be dead-lettered on the way.

## A refused push

A brain that refuses a push addressed to it -- a `base_url` outside its `base_url_allow`, an
`external_timeout_ms` its backstop does not clear -- keeps its previous params and says so on its
error, which carries two header keys of its own: `hop.refused_subscriber` (its own path, the one
the substrate stamps on its output, never a value from the message) and `hop.refused_model` (the
`model` the push named, empty for a `$reset`). Its composite sends that error out as
`model_refused` instead of on a conversation's or a verdict's edge, the way back the builder
draws beside the push edge brings it to the container, and the shell's mirror of the push edge
restamps it `in_refused` into this hive:

```json
{"from": "./orgs", "to": "./llm-registry",
 "condition": "has(hop.route) && hop.route == 'model_refused' && has(hop.refused_subscriber) && hop.refused_subscriber.startsWith('/os/orgs/')",
 "modifier": {"set_hop": {"route": "'in_refused'"}, "delete_context": ["actor"]}}
```

The door edge `. -> ./hand` on `in_refused` stamps `context.registry_origin 'refusal'`, the one
edge that writes it; the door of `in_hand` clears it, so no command can pose as a refusal and
a refusal is never read as a command -- a tool call on this lane is not looked at, and nothing is
acknowledged. The hand reads the subscriber row of `refused_subscriber` once and decides against
the row as it stands:

- **the push the row last recorded** (`refused_model` equal to its `model_id` while its last push
  carried a package, `package_hash` not empty; or empty while its last push was a pure `$reset`,
  `package_hash` empty): the row gets `refused`, the error's own detail on one line, at most 400
  characters, and `refused_at`; journal `hand_refused_by_cell`. The rank decides nothing here: a
  start value the catalogue carries is pushed as its package
  ([#1261](https://github.com/mmeyerlein/meclaw/issues/1261)), so the refusal of a start row's
  package names its start model and marks it, and `reset` sends it again;
- **an older push** (the registry has sent another package since): nothing is marked, journal
  `hand_refusal_stale`;
- **no row for that path**: `hand_refusal_unknown`; **no path at all**: `hand_refusal_unaddressed`.

**The next push clears it**, whatever moved it; nothing else does. Since the package did not
change, an announcement or any other op leaves a refused row as it is and sends nothing -- no
push and refusal in a loop per mutation receipt. **`reset` sends it again**: on a refused row a
`reset` pushes the package even when its bytes are the ones last sent, which is how an operator
asks a cell to try once more after fixing its allow list.

**What it does not prove.** An empty `refused` means no refusal came back, not that the cell
confirmed -- a cell answers an applied push with nothing, and a road without its way back
dead-letters the refusal before it gets here. And the mark is only as good as the road: with
`code.author` granted, an `add_templates` can register a class whose inner edges stamp both keys,
so a refusal can be forged. It moves nothing but the view, and the next push heals it.

## The view per cell: `show`

`{"op": "show"}` answers on `answer` with one entry per subscriber -- `cell_path`, `model_id`,
`rank`, `reason`, `since`, `pinned`, `tier`, `start_model`, since 2.3.0 `requirement` and
`because` (the translator's one sentence, when the rank is `prose`; while a changed requirement
holds the prose model of the old one, `held until the new requirement is answered` instead of
the old sentence), and since 2.3.1 `refused` and `refused_at` (*A refused push*) -- plus the active overrides
and the precedence literal. `{"op": "show", "cell_path": "<prefix>"}` narrows it to one cell or one
generation. The view is the subscriber rows themselves: every op that resolves a subscriber
writes what it resolved to, so the answer is one read and never a second resolution that could
disagree with the push. It is ONE page of `subscriber_rows` (see *Settings*), and it says so:
`truncated: true` when the bound cut it -- narrow it with `cell_path`, or raise the bound.
`show` reads and changes nothing, so it is the one op that needs no actor.

**`show` says what was sent, and what came back refused.** A brain answers an applied push
with nothing, so the registry never learns what it runs. `model_id` is what the registry
resolved and last sent; `refused` says why the cell refused it -- it keeps running its previous
params until the next push or a `reset` -- and an empty `refused` means no refusal came back, not
that the cell confirmed. The answer carries that sentence in its `view` field, so no reader of
the JSON has to know it from here.

## The ops on `in_hand`

Every command is a `tool_call` turn carrying a JSON object, and the edge that brings it in MUST
promote the deciding identity to `context.actor` -- a command with no actor is refused
(`no_actor`), `show` excepted. Each one is acknowledged on `ack` (`accepted` or `rejected` plus a
`reason_code`) after its pushes, and journalled in `resolutions`. An op that may concern every
subscriber (`remap`, `override_set`, `override_clear`, `model_upsert`, `model_retire`,
`retranslate`) reads them page by page and acknowledges once, after the last page, with the
totals and the number of `pages`. An op that may ask the translator says how many questions it
asked (`translations_asked`); the answers arrive after the ack.

| op | body | does |
|---|---|---|
| `override_set` | `{"scope": "global", "match": "<model X>", "model_id": "<model Y>"}` | "model X everywhere -> Y": every unpinned subscriber whose base model is X moves to Y |
| `override_set` | `{"scope": "target", "match": "<path prefix>", "model_id": "<model Y>"}` | "this brain (or everything under this path) -> Y", pinned or not |
| `override_clear` | `{"id": "<override id>"}` | the replacement goes inactive; every subscriber it reached is resolved again |
| `reset` | `{"cell_path": "<subscriber>"}` | clears the targeted replacements whose `match` is exactly this path and resolves it again. A prefix replacement that also covers siblings stays |
| `remap` | `{"tier": "<tier>", "model_id": "<model>"}` | the tier row supersedes; its subscribers are resolved again |
| `subscribe` | `{"cell_path": "<brain>", "start_model": "<start value>", "requirement"?: "<prose>", "tier"?: "<tier>", "pinned"?: 0 \| 1}` | makes a brain a subscriber, or corrects its start value, requirement, tier or pin. With a requirement the start value may be empty |
| `model_upsert` | `{"model": {"model_id": "<id>", <any catalogue column>…}}` | writes one catalogue row, merged into the stored one; `status` is `active` (the default), `explicit` (reached only by name, never by prose or search; since 2.7.0) or `retired`. Every subscriber is resolved again |
| `model_retire` | `{"model_id": "<id>"}` | an `active` or `explicit` row goes `retired` and is never a result again; every subscriber is resolved again |
| `retranslate` | `{}` | asks the translator every question the current catalogue has not answered -- the retry after a failed round |
| `show` | `{"cell_path"?: "<prefix>"}` | the view per cell, on `answer` |

Two replacements in the neutral form a colony writes them -- one model moved everywhere, and the
conversation brain of one assistant moved on its own:

```json
{"op": "override_set", "scope": "global", "match": "provider-a/model-mid", "model_id": "provider-b/model-large"}
{"op": "override_set", "scope": "target",
 "match": "/os/orgs/acme/members/alex/assistants/scribe/talky/brain", "model_id": "provider-b/model-large"}
```

Setting a replacement for the same `(scope, match)` again supersedes the old row rather than
overwriting it; nothing in `overrides` is ever deleted. The refusals are named: an unknown or
retired model (`unknown_model`), a targeted `match` that covers no subscriber
(`no_subscriber`), an empty `match` or an unknown `scope` (`incomplete_command`), a clear of an id
nobody set (`unknown_override`), a reset of a path that is no subscriber (`no_subscriber`), a
catalogue column that does not exist (`unknown_model_field`) or has the wrong type or size
(`invalid_model_field`: a `prompt` the row's model could never take -- over its `input_hard`
window at the row's `chars_per_token` (three without a row), else over its `context_window`, else over the 4 MiB carrier
ceiling, the rule every llm cell refuses a pushed `model_prompt` by since
[#1085](https://github.com/mmeyerlein/meclaw/issues/1085), the ack naming
`too_long: model_prompt <n> > <max> bytes` --, `strengths` over the 4 MiB carrier ceiling (`too_long: strengths <n> > <max> bytes`; strengths ride in every question to the translator, so they have no size of their own below the carrier since #1085), a `model_id` that is not one token of
`[A-Za-z0-9._:/@+-]` of at most 128 characters; refused, never cut), a retirement of a model that is not active (`unknown_model`), and a
requirement over the 4 MiB carrier ceiling, the llm cell's own bound for `params.requirement`
since [#1085](https://github.com/mmeyerlein/meclaw/issues/1085) (`requirement_too_long`, the ack
naming `too_long: requirement <n> > <max> bytes`).

## Prose in, a model out -- once per change

A requirement is a few sentences of English in the cell's template -- the role, the latency it
can afford, how much context it reads, how deep it has to think, what it may cost -- and never a
model name (`docs/cell-types.md` § `llm`, param `requirement`). The registry turns it into a
model like this:

1. **The key.** A translation is keyed by the pair `(requirement_hash, catalogue_hash)`: the
   first 16 hex digits of the sha256 of the requirement (the cell's stderr line shows the first 8
   of the same digest) and of what the translator is shown of the catalogue -- every ACTIVE row's
   id, provider, context window, prices, `caps`, `traits`, `strengths` and, since GH #1242, the
   measured `response_ms`. The translator judges speed by `response_ms` alone: a row with 0 there
   is not measured and is never chosen for being fast, and a row's `strengths` speak of speed
   only where it is measured. A price change, a new measurement or a retired model is a new
   question; a new package, prompt block, endpoint or note is not.
2. **Asked once.** `subscribe` (and an announcement), `model_upsert`, `model_retire` and
   `retranslate` ask `./translate` exactly for the pairs that have no row -- once per distinct
   requirement, not once per subscriber, and never while a push is delivered. `remap`, the
   replacements and `reset` only read. Once also while a question is OPEN: the op that asks
   writes it into `open_questions` in the same bundle as its other writes, and reads, in that
   bundle and before its own row, whether somebody else holds it -- the store runs one bundle
   after the other, so of two ops asking the same pair only the first one asks; the second one
   finds the question open and asks nothing (its `translations_asked` still counts the claim).
   The answer settles every subscriber of the requirement, whoever asked. An open question
   closes with its answer, its refusal or its failure, and expires 30 s past the
   translator's backstop (`message_timeout`, derived by the timeout chain of `docs/cell-types.md`), so a question alone in the translator's mailbox is answered or
   failed by then, and past that the question may be asked again. The backstop bounds one call,
   not the wait in the mailbox: of several questions queued behind each other a late one can
   outlive its claim, and a trigger in that window asks it twice -- one more call, the same
   result (the second answer finds the first one's row, `translation_duplicate`). A question
   whose catalogue moved between an op's read and its write is asked against the catalogue as
   it stands, and its claim moves with it: the op that moved the catalogue may never have seen
   the subscriber. Nobody checks the moved pair for a question already open or answered, so
   should the mover have asked the same pair for another subscriber of the requirement, it is
   asked twice -- one more call, the same result (the second answer finds the first one's row,
   `translation_duplicate`).
3. **Checked, then stored.** The answer is one JSON object, `{"model_id", "reason"}`. It is a
   candidate: a model the catalogue does not carry as active is refused
   (`translation_outside_catalogue`, the id cut to one line of 128 characters in the journal),
   an answer that is not that object is refused
   (`translation_unreadable`), a failed call is journalled (`translation_failed`), and in all
   three cases nothing is stored and nothing moves. A call that failed for want of its key
   (`meta.error.source == "auth"`) waits for the next boot -- *A question without its key*,
   below. An accepted answer becomes one row in
   `translations` with its reason (on one line: control characters and line breaks become
   spaces, at most 400 characters), and the subscribers of that requirement are resolved again.
4. **Deterministic after that.** Every resolution reads the row for the current catalogue -- of
   two rows for one pair the first stored -- or, while the current catalogue has no answer yet
   or its answer was refused, the newest row of any catalogue whose model is still active. A
   retired model is never a result: without an active translation the cell keeps the prose
   model it holds, if active, else falls to its tier, else to its start value.

`show` names the rank `prose` with the translator's sentence as `because`. The translator itself
is a plain `llm` cell with a **start value** (`${LLM_REGISTRY_TRANSLATOR_MODEL:-…}`,
`${LLM_REGISTRY_TRANSLATOR_BASE_URL:-…}`; the key comes from the vault through a credential
grant, `credential_grant_id`, #801; `http_referer` / `x_title` name the app as on every llm cell); no `update` edge
reaches it and the registry never resolves it, so a broken translator can never stand between the
registry and a repair. Without a key the registry still boots, resolves and pushes, and every
translation fails into the journal. The instructions it is given travel in the question's
`system` slot, and it keeps no history: each question carries the whole catalogue.

### A question without its key

At a birth the announcement fires in the one-shot apply that grows the colony, and a deployment
deposits the translator's key in the vault after that ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)).
The access hive denies the bearer, the translator answers with `meta.error.source == "auth"`,
and no trigger would ask again: the requirement is not new, the catalogue did not move, and a
known brain announced again is nothing. So such a failure is written down, one row per
requirement in `credential_waits` (`requirement_hash`, `catalogue_hash`, `at`, `tries`,
`asked_boot`, `detail`), and journalled `translation_awaits_credential` beside
`translation_failed`.

The next **boot** asks it again. `meclaw-os` turns every mutation receipt that reaches `/os`
into an announcement and restamps only its route, so the boot receipt arrives with
`hop.form == "boot"`; an announcement of a boot reads `credential_waits` and asks every
question that boot has not asked yet, through `retranslate` narrowed to exactly those
requirements. The read stamps the boot's trace into `asked_boot` in the same store bundle, and
the store runs one bundle after the other: the shell announces every receipt twice, and the
second announcement of a boot finds every row stamped and asks nothing. A boot asks at most
`catalog_rows` of them, the oldest first. An answer (or any failure that got past the key)
removes the row; a second `auth` failure keeps it, one try more under this boot and marked
again, and the boot after that asks once more. `tries` counts the failed asks since the last
one outside a boot: an `auth` failure of `subscribe`, `model_upsert` or an operator's
`retranslate` writes the row anew with `tries` 1. Should the colony stop while a boot's
question is open, the next boot takes it over: before its read of the catalogue it drops the
open questions of exactly the requirements it asks, because a question parked in the stopped
translator's RAM did not survive the stop (a replayed one is answered twice at worst and
journalled `translation_duplicate`).

The key can also arrive late without any stop: under load the access chain answers after the
translator's round ran out (`credential_wait_ms`), the question was answered `credential_pending`
and waits, and the box opens a few seconds later. The translator sets `credential_late_notice`,
so it reports that box once (`meta.credential.outcome == "arrived_late"`), and the hand reads the
waiting questions exactly as a boot does, with a mark of its own (`credential:<id>`) in
`asked_boot`, and asks them. So `asked_boot` names the boot or the arrival that asked last.
Nothing else asks: no timer, no poll, and a failure from any other
source (`wire`, `parse`, a refused or unreadable answer) is handled as before -- the next op
that finds the question unanswered, or `retranslate`, asks it. A tree without receipts has no
boot announcement; there `retranslate` is the retry.

Since 2.3.2 ([#886](https://github.com/mmeyerlein/meclaw/issues/886)) `./translate` declares `hop.model`, the model that
answered its translation; nothing else moved.

Since 2.4.0 ([#890](https://github.com/mmeyerlein/meclaw/issues/890)) a model row carries `cache_mode` and `cache_ttl_s`, `./hand`
pushes both with `context_window` in the package, and `./translate` declares every hop key the
`llm` cell writes. A package can now say how its provider caches, so it is the second digit.

Since 2.7.0 ([#1025](https://github.com/mmeyerlein/meclaw/issues/1025)) a catalogue row has a third
status, `explicit`: a cell reaches it only by name -- a targeted or global replacement, a tier, or
the start value it was born with -- and never by prose or by search. `./translate` is not shown
the row, `./hand` refuses a translation that names it anyway (`translation_outside_catalogue`),
and the ranked search of `./select` never offers it, while a named tier that points at it still
resolves to it. The row is outside the catalogue the translator reads, so it is outside the
catalogue hash too: adding, changing or retiring an explicit row asks no requirement again.
`openai/gpt-oss-120b`, the cheapest hosted row with tools, ships as `explicit`. A row can say what no row could before, so it is the
second digit.

## How a brain becomes a subscriber

**From the tree, in `meclaw-os`.** The builder's `grow_level assistant` draws, beside the level,
a declaration at `/os/orgs`: one push edge per brain (`talky`, `talky-chat`, `cogny`) onto the
generation's own `in_model` door (since [#1616](https://github.com/mmeyerlein/meclaw/issues/1616); the level hands it to the rim that holds the brain) -- and one per curator summarizer (GH #877) and, since
[#1559](https://github.com/mmeyerlein/meclaw/issues/1559), one per talky decider (`talky/decide`, `talky-chat/decide`, announced with
`"protocol": "decisions"` and no start value, so its curve comes with its push) --, and one edge that turns every mutation receipt reaching the
generation into an **announcement** -- a message with the brains on
`context.model_announced`, `[{"cell_path": …, "start_model": …, "requirement"?: …}]`, and the generation itself
on `context.model_generation` -- which `meclaw-os` hands to this hive's `in_hand`, stamping
`context.model_announcer`. The hand makes a subscriber of each brain it does not know, pushes at
once if a replacement already covers its start value, and answers nobody: nobody asked, so
nobody waits. A known brain announced again is nothing -- the hand reads each announced path
exactly and writes a new row as delete-then-insert, so two announcements in flight together
still leave one row -- and a lost row comes back with the next receipt or the boot's. That
replaces what used to be this template's most likely fault -- a subscriber list kept by hand,
drifting away from the tree. Since 2.3.0 an entry may carry the brain's `requirement`, as its
template states it: a new or changed one is asked once, an entry without the key leaves the
stored one as it is, and with a requirement an empty start value is taken too (a cell born on an
empty model key is still served by its translation). An empty start value in an announcement
says nothing about the start value, like a missing requirement: it makes a new row with none,
and it never clears one the row holds -- `meclaw-os` announces its own judge that way, since the
shell substitutes nothing, and a start value an operator stated with `subscribe` survives every
later receipt. A requirement over the carrier ceiling (4 MiB) leaves its entry out, journalled
`hand_requirement_too_long`.

**An announcement is never a command, and it speaks for one generation.** Whatever arrives with
`context.model_announcer` is read as an announcement and nothing else: a `tool_call` turn riding
on it is ignored, a chain that still carries an `actor` from upstream is no operator here, and
without `context.model_announced` it is refused (`announcer_carries_no_announcement`). The lane crosses
from the organisations into the shell, and a turn on it could have been written by a model. Only
brains INSIDE `context.model_generation` are taken; a brain it names outside is journalled
(`hand_announce_outside_generation`) and neither subscribed nor rewritten, and an announcement
with no generation is refused (`no_generation`). The generation and the brains are both
context, which only an edge writes, and the submit gate lets exactly the edge the builder
renders through -- so the start value of a brain is corrected only by the road of the generation
it was born in. A list on `hop.subscribe` is never read (it only keeps the message on this lane):
a hop key survives a transit through a hive, so a foreign hive could rewrite it on a genuine
announcement's way back, and until 2.2.0's last fix it was where the brains rode. These
refusals are journalled, never acknowledged.

**What a push can and cannot be made to do.** A push is a params-only message addressed by
`hop.subscriber`, and since 0.47.0 the brain that receives it compares that address with its own
path -- the one the substrate stamps on its output -- and applies the push only when they are
equal ([#862](https://github.com/mmeyerlein/meclaw/issues/862)). The road keeps a push where it
was sent: the push edge carries only the pushes addressed to one cell directly in its composite,
or, on a generation's door, to a cell behind one of its rims that the same manifest announces,
and the submit gate refuses any edge that writes `hop.subscriber`, `hop.subscribe` or the two
keys of a refusal, removes `hop.route`, or stamps a route it cannot list
(`templates/submit/README.md` § The model registry's road is a form too). An edge that leaves
the road's keys and its route as they are -- no modifier, one that writes other keys, or
`set_hop route "hop.route"` -- drawn at the container onto somebody else's composite, or onward
from an addressed one, still copies pushes; the brain it reaches applies none of them and
refuses each copy loudly (`invalid_input`, a warning naming the address), without the two keys
of a refusal, so nothing of it comes back here. With `code.author` granted (off by default) the
road is not held at the gate at all: an `add_templates` registers a class whose inner edges may
write `model_generation`, `model_announced` or `set_hop subscriber`, and the gate reads
`add_edges` only.

**By command, anywhere.** `subscribe` on `in_hand` writes the same row. It is the upgrade step for
a brain grown before 2.2.0, together with its push edge (an announcement edge is drawn only in the
manifest that grows its generation), and the way in for a tree without `meclaw-os`, where each
subscriber also needs its own `update` edge (`hop.route == 'update' &&
hop.subscriber == '<path>'`), restamped onto the lane its receiver takes.

## Cells and lanes

```
llm-registry/                  hive  -- scope marker, internal edges
  store/                       store -- the catalogue (7 tables)
    seed/{models,tiers}.jsonl
  select/                      code  -- read port: tiers -> models -> resolve -> journal
  hand/                        code  -- write hand: one bundled read -> resolve -> writes + pushes
  translate/                   llm   -- translator: requirement + catalogue -> {model_id, reason}
```

A `code` cell has no `cell.db`, so a lane that needs several reads keeps its state on the wire:
`select` and `hand` emit their phase and their carry on the **hop**, the internal edge promotes
both to **context**, and the store's answer brings them back. The store round trip *is* the
cell's memory. `hand` reads everything an op resolves against in ONE store bundle (four
`tool_call` turns and the op's own probes, one reply, GH #295) and writes everything it decided
in one more. A page whose subscribers state requirements is read a second time, with three reads
per requirement in the same bundle (the translation for this catalogue, the newest one with an
active model, and whether the question is open), before anything is written. An op that asks
writes its claims into its write bundle, and the store's echo of that bundle (phase `claimed`)
is where the question leaves. The
translator's round trip is kept the same way (`./hand -> ./translate` promotes phase and carry,
`./translate -> ./hand` brings them back), and the door rule below covers it as well: nothing
from outside can pose as a translation either.

Because those context keys ARE the lane's memory, nothing from outside may carry them in. Since
2.2.1 the two doors (`. -> ./select` on `in_select`, `. -> ./hand` on `in_hand`) delete
`lr_phase`, `lr_carry` and `registry_origin` on the way in. The third door, `. -> ./hand` on
`in_refused` (since 2.3.1), deletes the same two and the announcement's keys and `actor`, and
stamps `registry_origin 'refusal'` itself. Until then a sender at the rim
could set `hop.operation` and, on the edge it draws, `context.lr_phase` -- and the hand ran a
command from `context.lr_carry` against a world the sender wrote itself, with no `context.actor`
behind it, while `select` answered and journalled a resolution of the sender's own. Now such a
message reaches the cell as an echo with no phase and ends there.

`params.ports` is empty (GH #228): every endpoint below is the registry's own path, and what a
caller wants rides on `hop.route`.

| lane | direction | what travels |
|---|---|---|
| `in_select` | in | the request as a `tool_call` turn (`{tier?, capability?, max_cost?, min_context?}`); the edge promotes the asker to `context.asker` |
| `answer` | out | a lookup's result (`hop.resolved` / `hop.reason_code` / `hop.model_id` / `hop.tier`), or the view `show` returns |
| `in_hand` | in | a command (the ops above); the edge **MUST** promote the deciding identity to `context.actor`. Or an announcement from the tree, over an edge that stamps `context.model_announcer` and `context.model_generation` instead; one riding on a boot receipt (`hop.form == "boot"`) also asks the questions that wait for their key (#1225) |
| `ack` | out | `accepted` or `rejected` plus a `reason_code`, and the counts: `pushed`, `unchanged`, `skipped_pinned` (and `subscribers`, `pages` for the ops that page) |
| `update` | out | one model package for one subscriber -- `hop.subscriber` names which, `hop.rank` says why |
| `in_refused` | in | a push a subscriber's own llm cell refused, carried back on the road the push came by: `hop.refused_subscriber`, `hop.refused_model`, the reason in `meta.error.detail`. Marks the row; answers nothing. Since 2.3.1 ([#863](https://github.com/mmeyerlein/meclaw/issues/863)) |
| `error` | out | the lane could not be served. The parent MUST wire it |

`incidents` has no writer among these lanes, and `models` had none until 2.3.0 brought
`model_upsert` and `model_retire`: both can be maintained over a **parent's boot-graph edge
straight into `./store`**. The hive port seal (`params.ports: []`) refuses a
runtime mutation that names an interior path (`hive_port_boundary`), but the bootstrap is
deliberately outside that check, because whoever writes a parent's birth topology has the whole
tree in front of them (`crates/meclaw-colony/src/mutation/port_boundary.rs`, ruling of
2026-08-15). That operator edge is how the tests in this repo file an incident and add a
catalogue row.

### Identity comes from the edge, never from the body

`select` takes its asker from `context.asker` and writes it into the journal line. `hand` takes
its actor from `context.actor` -- and **refuses the command without one** (`no_actor`); the actor
becomes the `decided_by` of every tier row and override it writes. Every op but `show` reaches out
and changes what other cells run, so the identity behind it has to be something an edge wrote;
`show` only reads, and runs without one. A
cell knows no sender; a body is written by whatever produced the message, up to and including a
model. An edge is written by the colony.

## The four limits, plainly

None of these is a bug, and none of them is fixable inside this template.

1. **The registry has to push, so consistency is eventual.** A cell cannot resolve anything
   itself -- cells cannot read the colony. A change reaches its subscribers one message at a
   time, and a call already in flight finishes on the old model. The registry knows what it
   **sent**, and since 2.3.1 what came back **refused** (a `base_url` outside the cell's
   `base_url_allow`); it never knows what a cell **runs** -- an applied push is answered with
   nothing, and an empty `refused` is no confirmation.
2. **A subscriber needs a road.** A row without an edge is a push that dead-letters. In
   `meclaw-os` the builder draws both halves with the generation; anywhere else, and for a
   brain grown before 2.2.0, somebody draws them, and a push for a path with no edge
   dead-letters where the road ends.
3. **The package is the boundary, and the key is outside it.** Everything in the package is
   run-time mutable, `provider` and the credential's NAME (`credential_ref`) included since
   GH #1273; `api_key`, the grant (`credential_grant_id`) and the auth dimension (`auth`,
   `auth_ref`, `oauth_*`) are not, and a `base_url` moves only inside the cell's own
   `base_url_allow`. The registry names a credential, the vault holds it, and the access hive
   decides: registry and vault agree through the access catalogue (`cred_refs`, class `llm`) --
   a row naming a credential the catalogue does not list is refused there, not here.
4. **Costs are cent integers, not prices.** A store column is `text`, `int` or `json` -- there is
   no float. `cost_in` and `cost_out` are **cents per million tokens**, kept that way on purpose:
   a price stored as text would sort lexicographically, which is the wrong answer wearing the
   shape of an order. Actual spend is not here either; token counts live in the `meta` slot of an
   `llm` emission and in the message log.

There is a fifth thing worth saying: **`incidents` is a journal and nothing else.** A row in it
does not move a tier, does not touch `models`, and does not cause a single message to leave the
hive. Acting on it is a decision somebody makes, and it leaves as a command over `in_hand`. A test
pins this: an incident row changes no other table and emits nothing.

## The tables

| table | what it is | who writes it |
|---|---|---|
| `models` | the catalogue: id, provider (the vendor, never pushed), base_url, wire dialect, `cred_ref` (GH #1273, the credential's vault name, pushed as `credential_ref`), context window, `cost_in`/`cost_out` in cents per million, `caps`, curated `traits`, status, note -- since 2.2.0 `package` and `prompt`, since 2.3.0 `strengths` (prose the translator reads), with GH #890 `cache_mode` and `cache_ttl_s`, with GH #1097 `output_tps` (the measured slow floor of the output rate in tokens a second, 0 = not measured; never pushed -- the timeout chain of `docs/cell-types.md` derives a born cell's `external_timeout_ms` from it and `max_output`), with GH #1242 `response_ms` (the measured median time of one answer in milliseconds -- a request to its complete tool call at a small window, not streamed -- 0 = not measured; never pushed, shown to the translator, and the number a cell that must answer first is chosen by) | `seed/models.jsonl` at instantiation, then `hand` (`model_upsert`, `model_retire`) or the **boot-graph edge** |
| `tiers` | the index: `tier -> model_id`, with `since`, `decided_by`, `active` | `seed/tiers.jsonl` at instantiation, then `hand` (`remap`) |
| `overrides` | the replacements: `id`, `scope` (`global` \| `target`), `match`, `model_id`, `since`, `decided_by`, `active`. Since 2.2.0 | `hand` (`override_set`, `override_clear`, `reset`) |
| `subscribers` | which cell is served, its `tier`, `pinned`, `start_model`, since 2.3.0 its `requirement` and `requirement_hash` -- and what it resolved to: `model_id`, `rank`, `reason`, `since`, `package_hash`, the prose base it holds (`base_model`, `base_rank`, `base_source`, `because`), and since 2.3.1 `refused` and `refused_at`, emptied by the next push; `protocol` (`""` = chat, `decisions`, GH #957, `anthropic`, GH #1242) | `hand` (`subscribe`, the announcement, every resolution), or the boot-graph edge |
| `translations` | since 2.3.0: one row per answered `(requirement_hash, catalogue_hash)` -- `model_id`, `reason`, `at` | `hand`, after checking the translator's answer |
| `open_questions` | since 2.3.0: the questions asked and not yet answered -- `requirement_hash`, `catalogue_hash`, `claim`, `at`; a row counts as open until its answer, refusal or failure, at most 30 s past the translator's backstop; an expired row stays until the next claim of its pair removes it | `hand` |
| `credential_waits` | the questions that wait for the translator's key ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)): `requirement_hash`, `catalogue_hash`, `at`, `tries`, `asked_boot` (the trace of the boot that asked last), `detail`; one row per requirement, gone with the first call that got past the key | `hand` |
| `resolutions` | the journal: every lookup and every push, granted, refused or skipped -- with `rank` and `source_id` (the override id, `tier:<name>` or `translation:<requirement_hash>`) since 2.2.0; since 2.3.0 also every translation stored, refused or failed; since 2.3.1 every refusal a cell sent back (`hand_refused_by_cell`, `hand_refusal_stale`, `hand_refusal_unknown`, `hand_refusal_unaddressed`) | `select`, `hand` |
| `incidents` | the field log: `model_id`, `kind` (`rate_limit`, `outage`, `slow`), `at`, `detail` | **boot-graph edge only** |

The new columns and the `overrides`, `translations`, `open_questions` and `credential_waits` tables are added to an existing `cell.db`
at the next spawn (`ALTER TABLE ADD COLUMN`, strictly additive), so a registry that ran 2.1.0 or
2.2.0 keeps its rows -- and keeps its old catalogue too, because a seed applies only to a new
store: bring the shipped rows in with `model_upsert`.

The store bounds the one write the **substrate** would answer on its behalf:
`contract.write_surface: "internal"` (GH #260) refuses a `transfer` `import` whose sender sits
outside `/…/llm-registry`, so nobody can pour a catalogue, a subscriber list or a translation in
past the hand.
The other half, `store`'s own `params.write_surface` (GH #132), stays **open on purpose**: it
would bound `handle()` to senders inside the hive, and `incidents` (and `models`, over the boot
edge) are written by an operator outside it by construction. A test pins both the declaration and the reason.

Nothing here is ever deleted: a tier change and a replacement set again both set the old row
`active: 0` and insert a new one, and a cleared replacement goes inactive, so what a tier or a
replacement used to mean stays readable. As everywhere in this substrate, that is a promise of
the **template** -- the store has a `delete` op and would happily run it.

## The seed

`store/seed/models.jsonl` keeps **one row per model family, the newest the provider lists**
(GH #1525, read 2026-11-14): hosted rows behind one OpenAI-compatible gateway endpoint
(`https://openrouter.ai/api/v1`, `chat_completions`), each with a sentence of `strengths` for the
translator and how its provider caches (`cache_mode`, `cache_ttl_s`, the source in its `note`);
one typed decisions model behind the same gateway (`https://openrouter.ai/api`, `decisions`, since
GH #957); and one local row (`provider` `local`, read 2026-10-07): a model an OpenAI-compatible
server runs on the operator's own hardware, its window the `max_model_len` the server reports, no
endpoint (the cell keeps the `base_url` its set gives it) and no price. A family's older model
leaves the catalogue when its successor is listed, and every row names its successor's sources
in its `note`:

| model | context | in / out (cents per million) | status |
|---|---|---|---|
| `anthropic/claude-opus-5.5` | 1 000 000 | 400 / 2000 | active |
| `anthropic/claude-sonnet-5.5` | 1 000 000 | 200 / 1000 | active |
| `google/gemini-4-hydrogen` | 1 048 576 | 150 / 750 | active |
| `openai/gpt-6-luna` | 1 050 000 | 10 / 50 | active |
| `openai/gpt-6.1-sol` | 1 050 000 | 200 / 1000 (400 / 1500 above 272k) | active |
| `qwen/qwen3.8-flash` | 1 000 000 | 15 / 47 | active |
| `typesafe/jev-1.14` (decisions) | 262 144 | 4 / 0 | active |
| `qwen3.8-27b` (local) | 150 000 | 0 / 0 | explicit |
| `google/gemini-embedding-2` (embeddings) | 8 192 | 20 / 0 | explicit |
| `claude-haiku-5-5` (native Messages) | 1 000 000 | 10 / 50 | explicit |
| `anthropic/claude-haiku-5.5` | 1 000 000 | 10 / 50 | explicit |
| `openai/gpt-oss-120b` | 131 072 | 5 / 25 | explicit |

GH #1525 (2026-11-14) replaced the previous Sonnet, Sol, Gemini Flash and decisions rows by their
successors above (the chat rows measured again with `workshop/tools/llm-conformance`, the
decisions row by one live call),
and struck the rows whose family already had a newer row: the older qwen flash, the retired luna
of the previous generation, and the two GPT-4o rows, whose provider names `openai/gpt-6-luna` as
their replacement. The cells that were born on those two now are born on `openai/gpt-6-luna`.

Since GH #1085 the seed carries one embeddings row, read 2026-10-07: `google/gemini-embedding-2`,
the model the embed cells of the memory hive and the file space call. `wire_dialect` `embeddings`
names its protocol and `explicit` keeps it out of every translation and ranked select; it is in
the catalogue for its window, the number a producer sizes what it embeds by, not to be handed to
a brain.

Since GH #1243 the seed carries one native row, read 2026-10-17 from the provider's public model
overview and price list: `claude-haiku-5-5` on `wire_dialect` `messages`, the model test colonies
and village figures run on. `explicit` and its protocol keep it to the cells that name it; the
price is the base tier for prompts up to 100k tokens, and `input_soft` sits below that step, so
the curator rebuilds a window before its prompts reach the dearer tier. Its sampling list and
`response_ms` are measured (`crates/meclaw-cells/tests/fixtures/conformance/claude-haiku-5-5/`).
How a cell gets onto it is *A native Claude row and its key* below.

## A native Claude row and its key

The catalogue row names the credential, never the key: the native row `claude-haiku-5-5` carries
`base_url` `https://api.anthropic.com/v1` (the cell appends `/messages`) and `cred_ref`
`cred:anthropic`. A push moves an llm cell onto it and back (GH #1273); the cell asks its
member's vault for `cred:anthropic` over the grant it was born with. The recipe, once per
member:

1. Seal the key: `meclaw --vault-add cred:anthropic` (the key on stdin, never as an argument);
   the vault has to be unlockable, as for the translator's key.
2. List it in the access catalogue: a `cred_refs` row `{ref: "cred:anthropic", class: "llm",
   status: "active"}`. The builder writes it with a member's or an assistant's grants when the
   wish names it (`credential.llm_cred_refs: ["cred:anthropic"]`), and every provider grant it
   seeds carries `scope.cred_class: "llm"` -- the channel, not one key.
3. Bear the cell with both origins in `base_url_allow` (immutable, so at birth):
   `["https://openrouter.ai", "https://api.anthropic.com"]` -- talky's `brain` and `quick` and
   cogny's `brain` ship it.

Then `override_set` onto `claude-haiku-5-5` moves the cell to the native wire on its next call,
and `override_set` (or `override_clear`) back moves it to its chat row: one message each way.
No tier and no default points here (the shipped brains stay on their chat rows). A cell on this
row keeps `length_continuations` at 0: a continuation sends the cut text back as the assistant's
turn, which the model refuses. The OpenRouter rows carry no `cred_ref` on purpose: a colony's
grant may name its gateway key `cred:openrouter-<account>`, and a row naming one spelling would
break every other.

`tiers.jsonl` indexes them as `light` (`openai/gpt-6-luna`), `mid` (`anthropic/claude-sonnet-5.5`),
`strong` (`anthropic/claude-opus-5.5`) and `quick` (`openai/gpt-oss-120b`, see *Tier names are data*). Prices and listings move; every row says in its
`note` when it was read, and the operator keeps the catalogue with `model_upsert` and
`model_retire`. No row carries a prompt block, and the package carries what a measurement rests
on, nothing more: how a deployment runs a model (reasoning effort, token budget, the lines a model
needs) is its own decision, and the form is in *The model package* above. Two exceptions. A row
whose endpoint refuses to switch reasoning off (`openai/gpt-oss-120b`, `google/gemini-4-hydrogen`,
`openai/gpt-6.1-sol`, `anthropic/claude-sonnet-5.5`)
sends the effort as the `reasoning` object `{"effort": "medium"}` (measured at `low`; `medium`
since [#1300](https://github.com/mmeyerlein/meclaw/issues/1300), the effort every shipped cell runs
at), not as the `reasoning_effort` shorthand: a push resets every other key to its birth value, and
a cell born with reasoning switched off (talky's `quick`) would otherwise keep the switch, which
outranks the shorthand and which the endpoint answers with HTTP 400. The object outranks a
`reasoning_effort` the cell sets itself as well (a brain runs on such a row at the row's effort). And
`openai/gpt-oss-120b` was measured on one pinned host, so its package also sends `provider_extra`
`{"provider": {"order": ["crusoe/bf16"], "allow_fallbacks": false}}`, the gateway's provider
order with the fallback forbidden (a fallback would serve a slower host under the measured time).
A test holds a pinned row to a measurement on that same provider (`provider_order` in its
`measured.json`, written by the conformance tool's `--provider-order`). The `explicit`
rows are reached by name only (GH #1017, GH #1025): the cheapest hosted row with tools as an active
row would become the translator's answer to every requirement that asks for a low price; as
`explicit` it serves only the cells a replacement or a tier sends to it.
`traits` stays empty -- a curated score is a judgement a deployment makes about its own work.
`subscribers` is deliberately **not** seeded -- an invented subscriber path would push params at
a cell that does not exist -- and neither are `overrides`, `translations`, `open_questions` and `incidents`, which
start empty by definition.

Seed applies only on `OpenStatus::Created`; a re-open never overwrites it.

## Settings

The page bounds are params of the cells that read them, not environment
([#138](https://github.com/mmeyerlein/meclaw/issues/138), ruling R-0904-6). Each exists as a
`params` key of its cell, as a `contract.settings` entry beside it, and as the literal the shipped
script falls back to. What is left in `.env` for this template is the translator's start value
and nothing else: `LLM_REGISTRY_TRANSLATOR_MODEL` (default `anthropic/claude-opus-5.5`),
`LLM_REGISTRY_TRANSLATOR_BASE_URL` (default the gateway above), both
with defaults, so the registry boots without either. The translator's key is no environment
value (#801): `./translate` names a grant (`meclaw-os` seeds
`grant:openrouter@colony-os/llm-registry-translate`) and the key lives in the vault -- deposit it
with `meclaw --vault-add cred:openrouter` (stdin); the vault has to be unlockable (`access/vault`
`key_source` systemd-cred for a unit, plainfile for a local run).

| param | cell | default | what it bounds |
|---|---|---|---|
| `tier_rows` | `./select` | 200 | the tier index read of one lookup |
| `model_rows` | `./select` | 500 | the active-model read of one lookup |
| `subscriber_rows` | `./hand` | 200 | the subscribers one hop reads, resolves and may push to. `remap`, `override_set` and `override_clear` page on until a read comes back short, and `subscribe`, `reset` and an announcement read their own paths exactly, so it bounds the work of a hop, never who is reached; `show` answers one page and says `truncated` |
| `catalog_rows` | `./hand` | 500 | the active models, tiers and overrides one op resolves against, and the waiting questions one boot asks (`credential_waits`, the oldest first) |

```json
{"add_nodes": [{"name": "llm-registry", "template": "llm-registry",
  "override_params": {"select": {"model_rows": 2000}}}]}
```

## Tier names are data

`light`, `mid`, `strong` and `quick` are what the seed carries. They are rows, not code: nothing
in `select` or `hand` knows a tier name, so adding `embed` or `think` is an insert and not an
edit. Pick names for the **role** a tier plays, not for a model class -- *strong* will still mean
something in two years when a particular model class does not.

`quick` is the role of a cell that must answer first -- a reply beside a running tool call, a
fast step of a larger flow (GH #1242). Its row is a measurement's answer, never a judgement: the
row with the smallest `response_ms` among those that hit at least 95 % of the tool calls of the
conformance set. A cell that needs speed binds the tier, not a model name, so a new measurement
moves it with one `remap`. The seed's `quick` is `openai/gpt-oss-120b` pinned to the host
`crusoe/bf16`: measured on 2026-10-19 (`workshop/tools/llm-conformance --latency 20
--provider-order crusoe/bf16`, 20 tool calls each at a window of about 4k tokens) it answered at a
p50 of 231 ms with 20 of 20 hits and a p95 of 333 ms. Pinned to other fast hosts the same model
measured 325 ms (`nebius/fp4`, 19 of 20, one tool argument not valid JSON), 333 ms
(`cerebras/fp16`, p95 1617 ms), 337 ms (`groq`) and 667 ms (`coreweave/fp4`); on the gateway's
default routing 1624 ms. Behind it,
earlier the same day, `anthropic/claude-haiku-5.5` through the gateway (926 ms, 20 of 20). On
2026-11-14 (GH #1525) the successors were timed the same way: `anthropic/claude-sonnet-5.5`
983 ms (16 of 16; the cost guard stopped the run after 16 of 20 calls), `google/gemini-4-hydrogen`
1131 ms (20 of 20) and `openai/gpt-6.1-sol` 1768 ms (19 of 20), all three with reasoning at effort
low, because their endpoints refuse reasoning off; the rows' `note` says so. Earlier measurements of
rows that have left the catalogue are in the git history of this file. The native `claude-haiku-5-5` row is timed as well (857 ms), but it speaks
another protocol that no chat cell is resolved to, so it is never the tier's answer. The
recordings lie under `crates/meclaw-cells/tests/fixtures/conformance/<slug>/latency.json`, and a
test holds the seed's `response_ms` and the `quick` row to them.

## What is deliberately not here

- **No automation.** No probe, no health check, no latency budget, no auto-remap. The hand moves
  when it is told to. See GH #130 for where this goes.
- **No natural language on the read port.** `select` parses a JSON object, not a sentence. Prose
  enters in one place, a subscriber's `requirement`, and it is translated once per change -- a
  question a cell could ask at run time would put a model on the resolution path.
- **No regulating loop around the translator.** It answers when an op finds a question
  unanswered, not on an incident, a timer or a price feed (GH #130). The one retry it gets on
  its own is a question that lacked its key, once per boot of the colony (#1225).
- **No naming scheme for start values.** The keys a cell is born on (`${ctx.model}`,
  `${MODEL_*}`, a judge's own key) stay as they are; the view per cell is `show`, and a model
  changes here rather than in an environment.
- **No embed authority.** The memory hive keeps its own `emb_models` table and stays the
  authority for what it actually runs -- it has a measured degradation behaviour and a
  binarisation generation hanging off that `model_id`. The catalogue may list embedding models;
  it does not steer them.
- **No export lane.** The substrate does have a counterpart to the seed -- the `transfer` body
  slot, `export` and `import`, answered before `handle()` for every cell with a `cell.db`. This
  template declares no lane for it and bounds the `import` half to the hive scope
  (`contract.write_surface`), so a backup from outside is a read: an `export`, or a `select` plus
  a file.
