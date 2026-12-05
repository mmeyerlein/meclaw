# examples/organism

An empty folder, the template library, and **five declarations**. Out of that: a colony
shell, an organisation, a person, one generation of that person's agent, and a Telegram
channel that person is reached on — **126 cells and 762 edges**, of which **76 edges were
written by hand**.

`meclaw-os` is the example that grows *one agent* from templates. This one grows the whole
**stack**: four levels of composition, each instantiated into the level above it, each
bringing its own interior with it.

> **Measuring stick (GH #302, set 2026-08-19):** *a rebuild that takes ~30 minutes collapses
> to seconds.* The thirty minutes were not typing — they were instantiating a tree by trial
> and rejection, and re-copying every leaf bump up a chain of byte copies. Five declarations
> and one `curl` each is what is left of it.

## The rule

**A level owns what its siblings must share.**

All four levels are authored under that one sentence, and all four READMEs repeat it in the
same words. GH #302 gives three instances of it, taken from the layout that was already
running before the rule was written down:

- **memory belongs to the member**, because two assistants of one person must know the same
  person;
- **the firewall sits outside the generation**, because two channels need one view of an
  attacker and the rate window must not restart with a generation;
- **the reasoning core and the tools belong to the assistant**, the conversation surface with
  them;
- **the channels belong to the member** (GH #454, ruling R2), because one bot has to reach two
  agents of one person and a screen both of them draw on has no owner one level down.

Read the four levels downward and the rule reads off them: the shell owns the capability
broker and the control loop (every organisation asks the same broker); the organisation owns
a name and a boundary and nothing else (a group is an audience, not a holder); the member
owns the memory, the curated record, the screen and the channels; the assistant owns its
conversation surface, its reasoning core and its tool surface.

## What is checked in

```
organism/
├── seed/                      the --root of the colony. This is the whole tree.
│   ├── colony.json            substrate defaults. two lines.
│   └── main/config.json       type: "hive", and its graph is EMPTY
├── seed-ref/                  the same, plus ONE declaration that grows the shell
│   ├── colony.json            byte-identical to seed/colony.json
│   └── main/
│       ├── config.json        byte-identical to seed/main/config.json
│       └── os/config.json     type: "ref", template: "meclaw-os@2.6.3"
├── grow-os.json               1. the shell.        1 node,  0 edges
├── grow-org.json              2. an organisation.  1 node, 29 edges
├── grow-member.json           3. a person.         1 node, 29 edges
├── grow-assistant.json        4. one generation, keyless. 1 node, 40 edges + 12
│                              credential v-lanes, 6 grants
├── grow-channel.json          5. a Telegram channel. 1 node,  5 edges, born asleep
├── grow-door.json             beyond the five: the front door. 2 nodes, 4 edges
├── grow-member-door.json      beyond the five: 4. grown as the member's door.
│                              1 node, 41 edges
├── grow-screen.json           beyond the five: a screen and an app. 3 declarations,
│                              2 nodes, 7 edges — one storey each and the member's
│                              half, so one manifest
└── grow.manifest.json         all five, in one body, in that order
```

**Zero cells.** Not a door, not a brain, not a store, not a screen — every one of them
arrives from `templates/`, at runtime, into a colony that is already up. That is the seed
principle of GH #26: a tree is grown, not checked in.

## What grows

```
/os                                 meclaw-os@2.6.3   the shell
├── access                            → access@2.6.5        the capability broker
├── argus                             → argus@1.8.1         the control loop
├── llm-registry                      → llm-registry@2.17.0  the model registry
└── orgs                              (empty container)
    └── acme                       org@2.3.3        a namespace and a boundary
        └── members                  (empty container)
            └── alex               member@3.0.3      one person
                ├── affinity          → affinity@4.0.0       identity and meaning
                ├── firewall          → firewall@2.5.5      the screen
                ├── memory-hive       → memory-hive@4.1.3   what was said to them
                ├── channels          (empty container)
                │   └── telegram      telegram-connector@2.2.9   how alex is reached
                └── assistants        (empty container)
                    └── scribe    assistant@4.1.7   one generation of an agent
                        ├── talky       → talky@10.0.3       the conversation surface
                        ├── talky-chat  → talky@10.0.3       the same, for the channel chat
                        ├── cogny       → cogny@5.18.3       the reasoning core
                        └── tools       → tools@1.7.4       the tool surface
```

Five `add_nodes` entries name five templates, and **eighteen** distinct templates end up stamped
on the registry's leaf rows — because a level is a composite and a composite resolves through
`ref`s. The four levels themselves carry no cell at all, so they never appear as a leaf stamp;
they appear in the **chain**. `<scribe>/cogny/collector/assemble` records
`[["assistant","2.1.0"],["cogny","4.3.0"],["collector","3.3.0"]]` — outermost first, its own
template last. An update addressing `assistant` finds that cell through the first hop, one
addressing `collector` through the last. That is the second acceptance bullet of GH #302, and
it is the question GH #277 could not answer at all.

## The five declarations, and why they are five

Each level is instantiated into the **open container** the level above ships for it — `orgs`,
`members`, `assistants`, `channels`. A container is a real hive with no children, no ports and
no contract, and its whole job is to be an address that already exists so the next mutation
has somewhere to put something.

That is also why these are separate mutations rather than one. A container carries **no
`params.contract`** (driver ruling W7-R2), and it carries none precisely so that each level can
stand alone: a lane declared on a container would owe a door to a cell *inside* it, an empty
container has no inside, and from the first instantiation onwards that declaration would refuse
**every** later mutation of the colony until something stood there. A member with no channel
yet is a legitimate intermediate state, and this example is the proof — step 4 commits, step 5
is a separate act.

### 1. `grow-os.json` — the shell

```json
{"scope": "/",
 "diff": {"add_nodes": [{"name": "os", "template": "meclaw-os@2.6.3"}],
          "add_edges": []}}
```

One node, **no edges at all**. The shell is the outermost boundary: what reaches it comes from
outside the colony, and what leaves it leaves the colony. Everything under it — the broker, the
control loop, the seventy-three edges between them and the `orgs` container — came with the template.

### 2. `grow-org.json` — an organisation

Instantiated into `/os/orgs`, with the transit lanes in the **same** mutation, because a hive is
an island until an edge crosses into it. Nine doors down (`in_turn`, `in_recall`, `in_brief`,
`in_propose`, `in_build_result`, `in_export`, since GH #1314 `in_conversations`, since
[#553](https://github.com/mmeyerlein/meclaw/issues/553) `mutation_committed` and, since
[#926](https://github.com/mmeyerlein/meclaw/issues/926), `in_stats`) and twenty
exits back up (`answer`, `bundle`, `ack`, `reject`, `error`, `write`, `turn_write`,
`build`, `close_report`, `export_done`, `dump`, `stats` and, since GH #1314, `stamp`, `opened`,
`closed`, `inner_silent`, `conversations` and, since GH #1552, `entry_proposed`,
`entry_changed`, `entries_result`). Twenty-nine edges, and every one of them
lands on the organisation's **own path** — never on anything inside it.

The nine doors also carry the organisation's **name**, and the twenty exits do not
([#478](https://github.com/mmeyerlein/meclaw/issues/478)). An exit has one destination — the container it came out of — while a
door has as many as there are children, and edges fan out: a lane guarded on
`hop.route` alone delivers to every organisation in the colony at once. The guard
is permissive (`!has(context.org) || context.org == 'acme'`), so a message that
names nobody still travels exactly as it did before there were two. The one strict door is
`in_stats` (`has(context.org) && context.org == 'acme'`, since GH #926): it asks for one
person's counts, so a question that names nobody reaches no organisation.

`in_import` is the one lane `org@2.3.3` accepts that gets no edge, and that is the one
subtraction in this set: a memory part on its way back into a running hive addresses the
member it belongs to **at its own path**, so an edge from the container could never deliver
one. Lane count is not edge count, and this is the direction where it costs a lane rather
than an edge ([#470](https://github.com/mmeyerlein/meclaw/issues/470)).

`mutation_committed` is the eighth door, and it carries the SAME permissive guard as
the other seven ([#553](https://github.com/mmeyerlein/meclaw/issues/553)) — read
`grow-org.json` and you will find `(!has(context.org) || context.org == 'acme')` on it
like on the rest, because two children of one container may never share a door under one
condition. What makes it a **fan-out** anyway is the message: a receipt carries no context
at all, so the permissive half is true for every child and every organisation under this
container hears that the graph moved. That is the difference between the two halves of the
guard, and this is the lane that shows it. `colony.json` of this example opts in
(`"mutation_receipts": {"to": "/os"}`), which is what makes the app under
`alex/apps/colony-view` draw anything at all: since `colony-view@1.1.0` it has no timer
of its own.

```json
{"scope": "/os/orgs",
 "diff": {"add_nodes": [{"name": "acme", "template": "org@2.3.3"}],
          "add_edges": [{"from": ".", "to": "./acme",
                         "condition": "has(hop.route) && hop.route == 'in_turn' && (!has(context.org) || context.org == 'acme')"},
                        {"from": "./acme", "to": ".",
                         "condition": "has(hop.route) && hop.route == 'answer'"}]}}
```

**The spelling matters, and it is the one thing worth copying exactly.** A level
**declares itself AT the container it grows into**: the scope is `/os/orgs`, the node is named
bare, and the two endpoints are `.` — the declaration's own scope — and `./acme`.

*This is a correction, and the sentence it replaces was true when it was written.* Through
`builder@1.4.2` this file said the opposite: scope the level *above* the container, the node's
`name` carrying a `/`, because `"scope": "/os/orgs"` with `"from": "."` was rejected with
`edge_schema` (`from='.' unknown`) — a mutation endpoint was resolved as a node name and no node
is called `.`. [#487](https://github.com/mmeyerlein/meclaw/issues/487) fixed that: `.` and `./`
now resolve to the declaration's own scope in `add_edges`, exactly as they do in a template's
`params.graph`. [#503](https://github.com/mmeyerlein/meclaw/issues/503) is why it matters here.
The scope root is what the capability broker judges, the shipped `colony.mutate.default` rule
permits `/os/orgs` and below, and the FIRST organisation of a colony is grown at `/os` — so this
one declaration, in its old form, was the only level a colony could not build through its own
front door. Both forms grow the same tree; the absolute edges are identical to the byte.

### 3. `grow-member.json` — a person

The same twenty-nine edges, one level down, into `/os/orgs/acme/members`, and the
same address on the nine doors — `context.member == 'alex'` where the organisation
above reads `context.org`. The member brings its three
holders (`affinity`, `firewall`, `memory-hive`) and — since `member@1.5.0` — its own
`access`, its three open containers (`assistants`, `channels` and `apps`) and its own
seventy-six edges with it. Since `member@1.6.1` it brings NO cell of its own: the one that filed
its holders' exports is gone, and every holder's store writes its own seed set
([#555](https://github.com/mmeyerlein/meclaw/issues/555)).

### 4. `grow-assistant.json` — one generation

Thirty-nine edges: seventeen down and twenty-two up, and ten of the thirty-nine are **v-lanes**.

Down are `in_turn` TWICE — the screened turn coming back off the member's firewall, guarded on
`context.assistant`, and the one a view event on this generation's own screen takes, guarded on
`hop.owner` instead because an event carries no assistant (GH #543) —, `mutation_committed` (the
mutation door's receipt, GH #553), `in_build_result` (the builder's answer), `in_tool` and
`in_menu` (the memory's two answers on their way back, GH #552), the two transfer lanes
`in_export` and `in_import` (since GH #475), `in_stats` (since GH #926, addressed the same way), `in_candidate` (a push candidate for the curators, since GH #949, permissive like `in_renewed`), `in_bundle` THREE TIMES — one edge per asker inside
the generation —, `in_briefing` TWICE — one per surface, since
[#834](https://github.com/mmeyerlein/meclaw/issues/834) — and, since `member@1.9.0` wired the level for a channel whose model answers on
its own timeline, `in_delegation`: the handover a duplex channel sends straight past the
firewall, carried the last hop here because a container is not a pass-through
([#803](https://github.com/mmeyerlein/meclaw/issues/803)), and `in_renewed`, the same door for a duplex call renewed at its
provider's limit ([#896](https://github.com/mmeyerlein/meclaw/issues/896)). Up are `answer`, `sidecar` (since
[#607](https://github.com/mmeyerlein/meclaw/issues/607) — one message per section of the
block the answer ends with, carried out undivided because this level reads no section),
`write`, `turn_write`, `error`, `thing_seen` (since GH #949, the things a curator saw, with their round), `answer_check` (since
GH #1255, the sent answer a surface's splitter raises for the checker its knob names), the four lanes a
surface raises behind a knob that ships off -- `stamp`, `opened`, `closed` and `inner_silent` (since GH #1314) --, `build`,
`export_done` and `dump` (since GH #555 the keeper says its own completion word and the lane
that is left carries an import receipt), `stats` (since GH #926, the answer to `in_stats`) and — since GH #552 — `tool` and `schemas`, the
outbound half of that same memory road, plus `recall` three times, again one per asker, and `brief`
twice, one per surface. The member consumes `answer`, `recall`, `brief` and `sidecar` itself and
passes the rest on.

**The six `recall` / `in_bundle` edges do not end on the generation's path** — they end on
`./scribe/talky`, `./scribe/talky-chat` and `./scribe/cogny`, and each names the lane it carries
(`"lane": "recall"`, `"lane": "in_bundle"`). That is a v-lane
([#562](https://github.com/mmeyerlein/meclaw/issues/562), ADR-0020): the generation declares
`at: ["./talky", "./talky-chat", "./cogny"]` for both lanes, which is the permission to end there, and the hop
it used to make is gone. What did NOT change is the member: it declares the same two lanes
WITHOUT a connect point below `./assistants`, so it stays a mandatory hop — its
`./assistants → ./memory-hive` edge is where `recall` becomes `in_query` and picks up
`audience_now`, `channel` and `recall_as_of`, and an author who tried to draw a v-lane straight
from a brain to the memory is refused with `v_lane_mandatory_hop` rather than debugging a
`missing_audience` in the log.
`assistant@4.1.7` emits `pack_ack` (GH #458), and this walkthrough draws no edge
for it: nothing here pushes an identity into the generation, so nothing here produces the
receipt. A colony that wires the push wires the receipt with it, and the member takes every
receipt to its own `./affinity` (GH #877). Since GH #561 both halves are **v-lanes** and neither ends at this level: the push
goes from `<member>/affinity` straight to `<member>/assistants/<agent>/talky`, `…/talky-chat` and `…/cogny`,
the receipts come back from those same three rims, and the generation declares them as the lane's
connect points instead of carrying the pack through its own rim.

**The four `brief` / `in_briefing` edges are the same road one lane over**
([#834](https://github.com/mmeyerlein/meclaw/issues/834)). A turn on a channel with many
counterparts asks the member's `affinity` about the one it is with -- the THIRD leg of a turn,
beside the window and the memory -- and they are v-lanes for the reason the memory road is: the
generation declares `at: ["./talky", "./talky-chat"]`, the member declares the lane with no
connect point and stays the mandatory hop that stamps the asker (`'agent:' + context.assistant`),
the turn and its reply-to token `brief_caller`. They are drawn for BOTH surfaces, as the
memory road is since [#895](https://github.com/mmeyerlein/meclaw/issues/895): the brief is a knob of both surface ref markers, and a surface
whose knob is on and whose road is missing waits for its brief for ever. Each surface stamps
`context.brief_surface` on the way out, the member hands it back on the hop, and the door to
`talky-chat` is guarded on it while the door to `talky` is the default.

**The four transfer edges are what a generation costs beyond a conversation** (GH #475/#476).
A generation holds one store the member cannot recompute — the session ledger of its own
`session-keeper`, four levels down — so an export that names the generation on
`context.assistant` reaches it, and since GH #555 that keeper's own store writes the ledger
into its fence and says `export_done`; `dump` carries the receipt of an applied import part
back the other way. The two doors carry the same guard the turn doors do, because a member with
two generations holds two ledgers and they are not one document; both exits are deliberately
**plain**, since every level between here and the keeper pairs `in_export` with `export_done`
and `in_import` with `dump` in `params.required_drains`, and an edge that also tested a second
hop key would read as no drain at all.

`answer` is where `assistant@2.5.0` differs from its predecessor (GH #454). The old level emitted
`turn`: its connector stood *inside* it, so the raw wire and the reply never crossed the level
boundary. The connector now stands one level up, in the member's `channels`, so the raw wire
never touches this level at all and the finished answer has to leave it. Removing an address and
a lane is a first-digit change — neither rule of `docs/development-rules.md` § 4 covers a removal.

**The three lanes that deliberately do not cross the member** (driver ruling W7-R5): `in_advice`,
`in_sweep` and `in_round_sweep` are operator and timer traffic. Their producer is the
reasoning core inside the assistant, a second agent beside it, or an operator — and each of those
addresses `<member>/assistants/<agent>` **at its own path**. That is legal because neither the
member nor the assistant declares `params.ports`, so both are open, and the port boundary refuses
an outside endpoint only for a *sealed* hive. Housekeeping arrives at the agent, not through the
person.

The two doors are guarded on `context.assistant`, because a member may hold more than one agent
and the container fans in to all of them. The channel stamps the name on the way up and always
stamps *something* — see the address rule below — so a turn reaches none of them only when it
names an agent that is not there, and then it becomes `no_route` in the dead-letter queue:
recorded and self-localising, which is the honest state (2) of GH #284.

The one token that is **not** an address key is `"agent:scribe"` inside `audience_set`. That is
an audience namespace — who was in the round — and it keeps its spelling.

`ctx.model` feeds two brains since 2.0.0, because the conversation surface travels inside the
level now: `<scribe>/talky/brain` and `<scribe>/cogny/brain` both read it. Give the surface a
model of its own with `override_params` on `<assistant>/talky/brain` if the two should differ.

### 5. `grow-channel.json` — a Telegram channel of the person

**One instantiation, one mutation — and one level higher than it used to be.** Since GH #454 a
channel belongs to the person, not to a generation, so this step is declared at the *member's*
`channels` container and the node is `telegram`. The name is no label: it is the value
`context.channel_node` carries, and it is what the answer is routed back by. Nothing stands beside it — the
conversation surface travels inside `assistant@4.1.7` as `talky` -- and, since
2.7.0, a second one called `talky-chat` stands beside it for the channel `chat`, which this
walkthrough does not grow.

**It is born asleep.** The entry carries `"birth": "inactive"` (GH #437), so the node is
registered, addressable and taskless: it exists in the topology before its upstream is real, and
nothing polls Telegram until a second, deliberate act arms it. That is the default the recipe
renders for this level and for no other (GH #472) — a connector opens its upstream the moment it
has a task, and every other level is a composition of cells that wait to be addressed. A wish
that wants the channel awake says so and gets `"birth": "active"` written out.

**The round is told, never derived.** `ctx.member_person` is the one `ctx` key this
level requires, and `alex` in this example is a person who happens to share a
spelling with the folder she stands in. That coincidence is what hid
[#517](https://github.com/mmeyerlein/meclaw/issues/517) for four releases: the
recipe used to read the member's identity off the **directory name**, which is
right until a member folder named after the agent holds a person called something
else — and then the ingress edge declares a round no row of the store carries,
the audience gate refuses every one of them, and the agent answers *"there is
nothing in my memory about that"*. A wish that does not name the person renders
nothing at all and comes back as `wish_incomplete` with the question.

Four edges:

- **up, the turn** — `./telegram → .` on `!has(hop.error_code)`, re-stamped to
  `turn` and carrying the round with it: `context.channel_node` (the node the answer comes
  back to), `context.channel` (the CHAT it is in — `has(hop.chat_id) ? hop.chat_id : ''`,
  GH #522), `chat_id`, `user_id`, `audience_set`
  (built from `ctx.member_person` and the `assistant` the wish named, so the claim
  stands in the manifest a reviewer reads), and `context.assistant`, the name of
  the agent the message was meant for. Every hop key it promotes is read
  `has(...) ? ... : ''`: the connector emits its own failures on this same wire
  and they carry no chat, and a modifier that fails to evaluate skips the whole
  edge;
- **up, the failure** — the same wire on `has(hop.error_code)`, re-stamped to `error`. An
  emission carrying `hop.error_code` is the connector's own failure, one without it is an inbound
  turn (the `telegram-connector` cell, GH #303), and the member re-emits the first on its own
  `error` lane;
- **down, the answer** — `. → ./telegram` on
  `hop.route == 'answer' && context.channel_node == 'telegram'`. It is the NODE name and not
  the chat: `Edge.to` is a static path and a container may hold several channels, so the way
  back has to say which child it is for ([#522](https://github.com/mmeyerlein/meclaw/issues/522)).
  The `chat_id` the first edge promoted is what the reply has to go to.
- **down, the advice** — `. → ./telegram` on
  `hop.route == 'in_advise' && context.channel_node == 'telegram'`, the same address as the
  answer because it is the same question. Since `member@1.9.0` an assistant may append three
  sections beside its answer — `fact`, `context`, `correction` — and the level sends them back to
  the channel that is holding the conversation, for a model on the wire to say in its own words.
  A Telegram connector never receives one: a section is written only when the front model was
  told to write one, and it is told that only for a channel whose engine is `duplex`. The edge is
  rendered all the same, because the edge set of a level is a property of the PARENT and not of
  what the child is filled with — and without it the section dies at the container
  ([#803](https://github.com/mmeyerlein/meclaw/issues/803)).

**The eleven edges between `channels` and its siblings are not among them** — they belong to
`member@3.0.3` and were drawn once, when step 3 ran: `./channels → ./firewall` turns the raw
`turn` into `in_turn`, `./assistants → ./channels` carries a finished answer back to the channel
that asked, `./apps → ./channels` carries an app's `view` — and, since 1.8.0, its `withdraw` —
the same way, `./channels → .` lets a
connector's own failure leave the level, five more place a screen's `event` and `receipt` —
two into `./assistants`, two into `./apps`, and one out on `error` for an owner this level cannot
place — and two arrived with 1.8.0's successor for a channel whose model answers on its own
timeline: `./channels → ./assistants` carries a `delegation` straight across as
`in_delegation`, and `./assistants → ./channels` carries three advice sections back down as
`in_advise`. A second channel does not move that number, which is #303's ruling read one level up.

#### The address rule, v1

One bot, two agents, told apart **by name** — and never by a model. The outbound edge of the
channel stamps `context.assistant` with one CEL expression and three cases:

```text
has(context.assistant) && context.assistant != ''
  ? context.assistant
  : (has(hop.addressed_to) && hop.addressed_to != '' ? hop.addressed_to : 'scribe')
```

1. an `assistant` already on the context wins — that is an operator or a test addressing an agent
   deliberately;
2. otherwise the name the connector parsed out of a prefix or a mention onto `hop.addressed_to`;
3. otherwise the channel's **default agent**, written here as the literal `'scribe'`.

The default is a literal on purpose. A CEL guard is evaluated by the substrate against `hop` and
`context` and cannot read a node's `params`, so "the default of this channel" has nowhere else to
live than the edge that applies it. Change the default and you edit this edge — which is also the
place a reader looks for it.

### 4, continued. The credential v-lanes in `grow-assistant.json`

The generation holds **no key of its own** (GH #1061). The same declaration that
grows it reaches **into** the templates on purpose: two edges per consumer — the
three brains and their three curators' summarizers — and one grant each:

```json
{"scope": "/os/orgs/acme/members/alex",
 "diff": {
   "add_nodes": [{"name": "assistants/scribe", "template": "assistant@4.1.7",
                  "override_params": {"talky/brain": {"api_key": "",
                     "credential_grant_id": "grant:openrouter@member-alex/talky"}, "…": "…"}}],
   "add_edges": [
     "… the level's 40 transit edges …",
     {"from": "./assistants/scribe/talky/brain", "to": "./access",
      "lane": "credential_request", "condition": "…", "modifier": {"…": "…"}},
     {"from": "./access", "to": "./assistants/scribe/talky/brain",
      "lane": "in_sealed", "condition": "…", "modifier": {"…": "…"}}
   ],
   "seed_rows": [{"target": "./access/store", "table": "grants", "rows": ["…"]},
                 {"target": "./access/store", "table": "grant_events", "rows": ["…"]}]}}
```

Since `member@1.5.0` the person carries an `access` of their own (GH #560), and
these are the edges over which a brain gets its provider credential out of it,
**sealed**, on an ordinary broker invocation.

They are **v-lanes** (GH #559). Three levels lie between a brain and the broker —
`./assistants`, the generation, `talky` — and the innermost is sealed, so the edge
lands on a cell inside a sealed hive and is legal anyway: `talky@10.0.3` and
`cogny@5.18.3` name `./brain` as this lane's connect point in their own contract
(`"at": ["./brain"]`), which is the one opening a template pronounces about
itself. The two levels in between declare nothing about the lane and are
therefore transparent. Take the `at` away and the mutation is refused by name,
`v_lane_no_connect_point`.

That is why this declaration stands at the **member's** scope and names its node
`assistants/scribe`: the member is the lowest common ancestor of a brain and the
broker, and an edge lives in the graph of that level. It is exactly what the
builder renders for the credentialled wish (`builder@1.6.1`, GH #567) — node,
edges and grants are judged together and land together or not at all.

**Two acts stay with the operator**, and neither is topology. The vault's
passphrase file: `grow-member.json` sets `key_source: plainfile` and
`key_file: ${MECLAW_VAULT_KEY_FILE:-}` on `access/vault` at the member's birth,
because there is no params-update operation. And the credential itself:
`meclaw --vault-add cred:openrouter`, from stdin, with no colony running on the
root. Until both are done the brains answer `credential_pending`.
`scripts/start.sh` with `MECLAW_EXAMPLE=organism` writes the passphrase file and a
`deposit-key.sh` that does the second act; `examples/vault-pilot/` is the small
runnable version of the round.

## A second agent, a second channel

Both are one instantiation with their own parameters, and neither re-runs anything:

```json
{"scope": "/os/orgs/acme/members/alex/assistants",
 "ctx": {"model": "${MODEL_CORE}", "model_fast": "${MODEL_CORE_FAST}",
         "model_surface": "${MODEL_SURFACE}"},
 "diff": {"add_nodes": [{"name": "aide", "template": "assistant@4.1.7",
                         "override_params": {"cogny/brain": {"temperature": 0.9}}}],
          "add_edges": []}}
```

— plus the same thirty-nine transit edges `grow-assistant.json` draws, with `scribe` read as `aide`
in both the endpoints and the `context.assistant` guards.

**What a second assistant costs: one edge per direction**, inside the `assistants` container and
guarded on `context.assistant == 'aide'`. Edge targets are static in this substrate — `Edge.to` is
a path — so there is no single edge that means "send it wherever the context says", and that is a
rule rather than an accident. The channel does not learn about it: it stamps a name, and the
container decides who that name belongs to.

**What a second channel costs: one node in `channels` plus its four edges**, and the assistant
learns nothing at all. A turn from any channel arrives on the same `in_turn` door and the answer
leaves on the same `answer` lane, with `context.channel_node` telling the member where to send
it back.

The member's own forty-two edges to and from its `assistants` container stay at forty-two, and
its thirteen to and from `channels` stay at thirteen. That is what makes each of them one instantiation.

## The member's door: the agent a turn reaches when it names none

`grow-member-door.json` is `grow-assistant.json` with one switch set, `door: true`, and one edge
more at the end:

```json
{"from": ".", "to": "./scribe", "default": true,
 "condition": "has(hop.route) && hop.route == 'in_turn'",
 "modifier": {"set_context": {"assistant": "'scribe'"}}}
```

A turn that names an agent reaches that agent by its strict guard, as above. A turn that names
none, such as an `in_turn` posted at the member's rim, matched nothing in the container and died
there as `hive_no_route`. This default edge takes every `in_turn` that no regular edge of the
container decided (GH #283): those turns, and a turn naming an agent the member does not have. It
hands them to `scribe` and writes `scribe` onto the turn. It is not the front door of the next section: that one lets a turn into the colony at all,
and this one decides which of a member's agents answers when nobody said.
One per member. `templates/member/README.md` § *The member's door* has the rules, and
`templates/builder/README.md` § *The member's door is one default edge* has the recipe switch
that renders this file.

## A front door, so a person can talk to it

The five declarations grow the stack. They do not grow a way in: the shell accepts `in_turn` and
`meclaw ask` posts a turn with no lane on it, because the HTTP ingress writes `context` and never
a lane (`meclaw-overview.md` § Standard header convention). `grow-door.json` is the two cells
that close that gap, and it is what [`docs/getting-started.md`](../../docs/getting-started.md)
runs before its three steps.

```json
{"scope": "/",
 "diff": {"add_nodes": [{"name": "door", "template": "door@1.0.3"},
                        {"name": "sink", "template": "terminal@1.0.2"}], "…": "…"}}
```

The `door` does what its template says it does: it "puts the turn on a named lane and promotes
the channel identity". The one edge out of it renames that lane to `in_turn` and stamps
`context.assistant`, which is the same act a channel performs — "the channel stamps
`context.assistant` with the name of the agent the person meant … a channel that could not tell
stamps its own default" (`templates/member/assistants/config.json`,
[#454](https://github.com/mmeyerlein/meclaw/issues/454)). Here the default is `scribe`, and a
caller who sets `context.assistant` itself keeps it, so a second generation is reachable without
a second door.

The `sink` is the other half. `answer`, `write` and `turn_write` leave the shell at `/os` with
nothing above it to take them, and a lane that ends nowhere dead-letters. A `terminal` is
"the placeholder for a decision not made yet — where an answer goes while nothing sends it back
out" (`templates/terminal/config.json`), which is exactly the state of a colony whose member has
no channel yet. `error` and `reject` are deliberately not drained: those have two honest states,
a consumer that acts or no edge at all
([#284](https://github.com/mmeyerlein/meclaw/issues/284)).

## A screen, and an app that draws on it

`grow-screen.json` is beyond the five, and it is the same act twice: a **display** into
`channels`, and an **application** into `apps`. Two containers are two storeys, and since
[#503](https://github.com/mmeyerlein/meclaw/issues/503) a level declares itself at the container
it grows into — so what would otherwise be one mutation with two nodes is **one manifest with two
declarations**.

```json
{"manifest": [
  {"scope": "/os/orgs/acme/members/alex/channels",
   "diff": {"add_nodes": [{"name": "display", "template": "display@2.15.0",
                           "override_params": {"web": {"mount": "alex-display"}}}], "…": "…"}},
  {"scope": "/os/orgs/acme/members/alex/apps",
   "diff": {"add_nodes": [{"name": "colony-view", "template": "colony-view@1.2.1"}], "…": "…"}}]}
```

**Since [#543](https://github.com/mmeyerlein/meclaw/issues/543) nobody writes this file by
hand.** It is, byte for byte, the TAIL of the manifest the builder renders for a member wish —
the two declarations behind the person, which since
[#585](https://github.com/mmeyerlein/meclaw/issues/585) ride in the same submission as the
person rather than in a second one: a member always gets a screen and an app, and the
`alex-display` is the name the OS hands out for that member's screen — the screen is then at
`/alex-display/` on the colony's one listener. It stays checked in as
the byte pin of that manifest and as the corpus row a composer retrieves for either level. The
third declaration it used to carry — the route from the member's `assistants` container into one
generation — moved into the assistant level, which is the only place that knows the generation's
name. The third it carries now is the member's half (GH #1597, GH #1598): what the MEMBER
sends the screen and the app — an app's view, and the mutation receipt to both — runs from the
member straight to each of them, so a member without either dead-letters nothing in `channels`
or `apps`.

**A screen is a channel**, and it costs three edges — one fewer than a chat channel since
`member@1.9.0`, because nothing advises a display — though two of
them point down where a connector's point up: `event` and `receipt` up into the container, a
`view` down, and since `builder@1.10.0` the container's `error` down as well. The screen has no
failure of its own to send up (a refused write is a `receipt`, and its code travels in the
body); what it takes down is what the Telegram edges never carry — a view re-stamped to the
display's own `in_view`, and every failure of a channel beside it re-stamped to `in_notice`, so
the person sees *The microphone did not catch that.* where the operator sees `stt_failed`:

```text
. → ./display        (declared at <member>/channels)
  on hop.route == 'view' && context.channel_node == 'display'
  set_hop.route = 'in_view'
. → ./display
  on hop.route == 'error'
  set_hop.route = 'in_notice'
```

**An `answer` is not a view, though.** A view is a body carrying `view_id`, `kind` and
`content`; a talking agent emits `messages[]` and nothing else, and the screen refuses that by
name — `invalid_view`, `"view_id" must match [a-z0-9-]{1,64}`.
[#597](https://github.com/mmeyerlein/meclaw/issues/597) withdrew the claim that used to stand
here (*the smallest view needs no app*): it read the smallest KIND of view, prose, as the
smallest WRITER of one. What draws on this screen is the app below it, or another cell built to
emit `view`. A member with a screen and no such producer has a screen that shows nothing, which
is the ordinary state of a freshly grown member.

**An app has no mount and no surface of its own — it writes views.** Whatever authentication
stands in front of the screen stands in front of it. `colony-view` is also display-*blind*: it
emits `view` and names no display, so the screen it draws on is one literal in the edge that
leaves it (`set_context.channel_node = 'display'`, with `channel` carrying the same word —
a screen is one room, so its address and its conversation partner are the same). Wire it to two screens and it appears on
both, and neither is named in the app.

**The way back is the owner, and only the owner.** The display stamps `hop.owner` — the path of
the cell whose `reply_to` put the view up — on every `event` and every `receipt`. The member
splits on the container (`/assistants/` → the agent, as an ordinary `in_turn` carrying
`hop.kind`; `/apps/` → the app, lane name kept; neither → out on `error`), and the edge that says
*which* one is drawn by whoever owns the name: `hop.owner.contains('/apps/colony-view/')` here,
`hop.owner.contains('/assistants/scribe/')` in `grow-assistant.json`, because the second is a
property of the generation and not of the screen. One edge per recipient, the same
static-`Edge.to` cost a second assistant has
([#459](https://github.com/mmeyerlein/meclaw/issues/459)).

## The numbers, measured

| what | how many |
|---|---:|
| cells checked in | **0** |
| cells after the five declarations | **126** |
| edges after the five declarations | **779** |
| edges written by hand in the five files | **93** |
| edges that came with a template | **686** |
| `add_nodes` entries | **5** |
| distinct templates stamped in the registry | **18** |
| edges between the member's `channels` and its siblings | **12** |
| edges between the member's `assistants` and its siblings | **34** |

Re-measure them with

```text
cargo test -p meclaw-cells --test gh302_the_stack_grows_from_templates \
    print_the_measurement -- --ignored --nocapture
```

Every hand-written edge in the five LEVEL declarations lands either on a node the same
declaration instantiates or on the open container it is instantiated into. **Not one reaches
into an interior**, and that is the first acceptance bullet of GH #302, asserted in
`crates/meclaw-cells/tests/gh302_the_stack_grows_from_templates.rs`. The credential v-lanes of
step 4 are the sanctioned exception and say so in every edge they draw: a v-lane names its
lane, and the template it lands in is what permits the address (GH #559).

## Run it

```bash
# from the repo root, on a fresh release build
cargo build --workspace --release

KEYFILE="$HOME/.config/meclaw/organism.vault-key"
mkdir -p "$(dirname "$KEYFILE")"
( umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$KEYFILE" )

cat > examples/organism/seed/.env <<ENV
MECLAW_VAULT_KEY_FILE=$KEYFILE
MODEL_CORE=openai/gpt-4o
MODEL_CORE_FAST=openai/gpt-4o-mini
MODEL_SURFACE=openai/gpt-4o-mini
MODEL_CLOSER=openai/gpt-4o-mini
MODEL_DIALECTIC=openai/gpt-4o-mini
MODEL_DREAMER=openai/gpt-4o-mini
MODEL_FILE_SPACE=openai/gpt-4o-mini
TELEGRAM_BOT_TOKEN=...
ENV

./target/release/meclaw --root ./examples/organism/seed \
                        --templates ./templates \
                        --daemon --api 127.0.0.1:7777
```

Open `http://127.0.0.1:7777/ui/registry`. **Nothing.** Now grow it, in order:

```bash
for step in os org member assistant channel; do
  curl -s -X POST http://127.0.0.1:7777/colony/mutations \
       -H 'Content-Type: application/json' \
       -d @examples/organism/grow-$step.json
done
```

Reload the registry. One hundred and sixty cells. The brains hold no key: stop the daemon,
seal one into alex's vault from stdin, then start it again with the same command:

```bash
kill <daemon pid>
printf '%s' "$OPENROUTER_API_KEY" | ./target/release/meclaw --root ./examples/organism/seed \
    --vault /main/os/orgs/acme/members/alex/access/vault \
    --vault-key-source plainfile --vault-key-file "$KEYFILE" \
    --vault-add cred:openrouter
```

To talk to the generation, add the front door and ask it something:

```bash
curl -s -X POST http://127.0.0.1:7777/colony/mutations \
     -H 'Content-Type: application/json' \
     -d @examples/organism/grow-door.json
./target/release/meclaw ask --api 127.0.0.1:7777 --target /door \
    "Say hello in one short sentence."
```

Every credential in this folder is a `${VAR}` token and never a value; the substitution reads
`{root}/.env` (or `--env`), not the process environment. A variable with no default has to
exist before the declaration that reads it will commit — `TELEGRAM_BOT_TOKEN` carries none, so
step 5 is rejected with `env_var_missing` until the line is there. Any value gets the mutation
through; a real one is what makes the bot poll. One `getUpdates` consumer per bot token: a
second poller on the same token gets 409 and the two steal each other's updates, so a second
channel wants a second bot.

The broker and the control loop start **inert by design** — every seeded policy row ships
disabled and every charter goal ships disabled — so a fresh shell grants nothing and changes
nothing until an operator turns on exactly what they mean.

## The seed that grows itself

`seed-ref/` is the same seed with one thing added: a `cell.type: "ref"` marker where the shell
shall stand.

```json
{"cell": {"type": "ref", "template": "meclaw-os@2.6.3"}}
```

That is a **declaration, not a cell**. The FIRST `meclaw --root ./examples/organism/seed-ref`
resolves it against the template library and grows it — through the very resolution and staging
a mutation takes, which is why the result is byte-identical to what `grow-os.json` builds
(`crates/meclaw-cells/tests/misc_3/gh424_the_seed_grows_itself.rs`). Then the marker is **gone**: what
stands in its place is the shell it named. Two consequences follow from that rather than being
bookkept — a second boot finds nothing to grow, and a node you later remove with `remove_nodes`
cannot be re-declared into existence by a restart.

**What it is not.** `seed-ref/` does not replace the five declarations, and it cannot. A `ref`
marker declares a **node** and never an **edge** — and 76 of this example's 762 edges are
hand-written: 72 transit lanes hanging off `orgs`, `members`, `assistants` and `channels`, hives
the templates themselves materialise, plus the credential v-lanes of step 4. Until the growth has happened those addresses do not exist, so
there is nowhere to write them down. `seed-ref/` therefore grows exactly the first level, and it
is the honest form of "a tree that boots itself".

The whole stack from one file is the other half, and it is a manifest:

## One file, one command

`grow.manifest.json` is the five declarations verbatim, in the same order, in one body:

```json
{"manifest": [ …grow-os.json…, …grow-org.json…, …grow-member.json…,
               …grow-assistant.json…, …grow-channel.json… ]}
```

The colony rolls it off itself — entry by entry, each through the very validation a single
mutation gets, stopping at the **first** refusal and answering with one receipt. There is
deliberately **no rollback**: what committed stays committed, and the receipt says where to pick
it up again.

```bash
./target/release/meclaw --root ./examples/organism/seed \
                        --templates ./templates \
                        --apply examples/organism/grow.manifest.json
# applied 5 of 5 mutations.
```

Boot, apply, print, shut down — the exit code is the verdict. A refusal reads:

```text
applied 3 of 5 mutations; entry 4 was refused.
  error_code: env_var_missing
  details:    …
  the first 3 entries are committed and stay committed (no rollback).
  to resume: drop the first 3 entries from the manifest and apply it again.
```

Against a colony that is **already running**, `--apply` is refused by the root lease, and that is
the right answer: there you mutate through its HTTP door — which takes the same manifest body, so
it is one `curl` instead of five.

```bash
curl -s -X POST http://127.0.0.1:7777/colony/mutations \
     -H 'Content-Type: application/json' \
     -d @examples/organism/grow.manifest.json
```

## Not in scope

- **No sink.** Nothing here accepts a refusal and emits nothing (ruling Q2, GH #284): a lane
  with no consumer becomes `no_route` in the dead-letter queue, which is recorded and
  self-localising. What it must never have is a cell that accepts it and drops it.
- **No slot.** The substrate's slot governs an address that does **not** exist, and every
  container in this tree does exist — so the declaration would be silent, and the
  `params.ports` it needs would have *sealed* the level that declared it.
- **No second vault.** `access@2.6.5` carries its own interior one (ruling Q20).
- **No live migration.** This folder is a walkthrough for a colony that is grown from nothing.
  Running any of it against a deployed tree is a separate, operator-owned act.
