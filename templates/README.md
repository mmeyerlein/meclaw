# templates/

Reference topologies you can instantiate. Every one of them is pure DSL: directories,
`config.json` files and edges, with no Rust and no plugin API anywhere in them. What a template
is, how instantiation copies it, how versions bind and how an app differs from a template is on
one page, [`../docs/templates-and-apps.md`](../docs/templates-and-apps.md). This folder is the
library that page talks about.

## The library

Every template the export ships has a row here, and that is a gate:
`crates/meclaw-cells/tests/gh235_every_public_template_has_a_row.rs` compares the rows against
the export's allow-list, and `scripts/check_catalogue.py` compares each row's version against
that template's `template.json`. A development tree may hold further directories that the export
does not ship; they carry no compatibility promise and nothing here references them. The
template's own README, linked from the name, carries the version history, the lane contract and
the reasoning.
The runner mode of every shipped `code` cell, with the reason where it is not the default
(`warm` on a turn, `cold` for a rarely called cell), is in
[`RUNNER-MODES.md`](RUNNER-MODES.md).

| Template | Version | What it is |
|---|---|---|
| [`access`](access/) | 2.6.5 | The capability broker as one sealed hive of six cells and no model: an agent asks in natural language, a handle travels on the wire, and a credential leaves the vault beside it only sealed. |
| [`affinity`](affinity/) | 4.0.0 | The curated record of the people and agents a colony knows, as one entry per fact of a class -- with its origin, status and the round it was made in -- plus relations, trust, disclosure and an append-only audit; no document. A proposed entry waits for the judge the colony names, its quote is gone after the verdict, and a class is released as `entry:<class>`. A proposal also says whom it would be released to, a directory audience waits for the member, and an accepted verdict is the release; trust is an order with a level that says no on purpose (`blocked`). A brief names who it is about, with one short participant reference per identity, the same in every channel. Since 4.0.0 the 3.x line with its AIeOS documents is frozen as the directory `affinity@3.13.0/`, which `simple-agent@1.1.4/` still pins. |
| [`archive-bridge`](archive-bridge/) | 1.1.1 | Turns an `llm`'s last answer into a store-native insert and swallows the store's reply echo, so an append-only archive costs one cell and no loop. |
| [`argus`](argus/) | 1.8.1 | The colony's control loop: a charter of goals as rows, a deterministic measurement, a judge that simulates before it decides, and keep-or-revert after the window. |
| [`assistant`](assistant/) | 4.1.5 | One generation of one person's agent as a composition level, holding the reasoning core, the tool surface and one conversation surface per channel that asks for its own, as four refs and no container. |
| [`browser`](browser/) | 1.0.1 | A web page on a screen, as a cell: one browser per member, a context per identity, a page per card, and each page's picture streamed onto a topic of the display's own socket, with pointers and keys coming back the same way. The browser itself is a prerequisite out of the machine's package system, and one whose own sandbox does not hold does not start. |
| [`builder`](builder/) | 2.0.1 | The intake that turns a structural wish into a manifest somebody else submits, on a fast lane of parameterised recipes and a design lane that consults `builder-librarian`. Its `grow_level` recipe renders the transit edges a new level gets from its parent, and the doors of a container level carry `context.org` or `context.member` beside the lane, so a second member of one organisation is a second address. A grown screen hears its channels' failures as system notices, and takes a view down as readily as it puts one up. Its `install_app` recipe installs an application from the declaration the app's template carries under `app`, and `grow_level` can grow an assistant as its member's door, the one that takes every turn naming no agent. In a colony with a model registry, `grow_level` makes a grown assistant's brains its subscribers. Its `simple_agent` recipe grows a `simple-agent@3` with every contract lane, grant and override in one declaration, its identity as `name` and `core` entries, also one level deeper inside another template, and `install_app` draws the same lanes for an app that embeds the agent and takes `handoff` tool offers. |
| [`builder-librarian`](builder-librarian/) | 2.2.125 | Lexical retrieval over the builder's knowledge base in one sealed hive: an FTS5 corpus, a BM25 retriever and a catalogue cell, with no embeddings and no model. A catalogue row carries `CONTRACT --`, `STORES --` and `PARAMS --`, the three demands the mutation door enforces. |
| [`canvy`](canvy/) | 2.4.5 | One interactive canvas of the colony, reached under its own mount on the listener. Deprecated since [#455](https://github.com/mmeyerlein/meclaw/issues/455), which withdraws it: a screen belongs to a person and a view of the colony is one application among many, so use `display` and `colony-view`. |
| [`chat-channel`](chat-channel/) | 1.0.2 | The channel `chat`: one `code` cell that turns a sentence typed on a member's screen into a turn with its own `turn_id` and its own identity, and takes the answer without speaking it. |
| [`clock`](clock/) | 1.0.1 | A periodic tick from one `timer` cell that carries one schedule and decides nothing. |
| [`cogny`](cogny/) | 5.18.1 | One hive holding the agent core, a `collector`, a `dispatcher`, one `llm` brain and a `schemas` cell, for one class of question: synthesis, multi-step work, research. A model package reaches its brain through the `in_model` door. |
| [`collector`](collector/) | 10.0.0 | Context assembly in a hive of three cells (`assemble`, `window`, `clock`): it decides in one place what enters an agent's context window and what leaves it, folds each tool round back in, and ends a turn's wait for its route stamp. The 7.0.x line, without the clock, is frozen since 7.1.0 as the directory `collector@7.0.1/` for the pinners that still need it. |
| [`colony-view`](colony-view/) | 1.2.1 | One app that draws the colony: a committed mutation triggers a topology snapshot, a `code` cell turns it into one component tree, and the view leaves the hive towards a display. |
| [`curator`](curator/) | 4.3.0 | The window of one model in a hive of twelve cells: it owns the system part, the history and the running round, keeps a ledger that rebuilds every call byte for byte, and condenses the older history with a small model of its own when the provider cache has gone cold. |
| [`daily-digest`](daily-digest/) | 2.2.11 | Scheduled fetch-and-forward in one hive, where a timer fires a schedule, a `web_fetch` reads the URL, a `code` cell formats and a proxy delivers, and a caller may also ask out of turn. |
| [`dispatcher`](dispatcher/) | 1.7.0 | The fan-out half of a tool loop in one `code` cell: it turns a brain's bundle of tool calls into messages a graph can route. |
| [`display`](display/) | 2.15.0 | One screen, reached under its own mount on the colony's listener, that many agents and applications write onto at the same time, where a view is a named, owned, optionally expiring piece of that screen; one canvas shows what is in focus, a dock of tiles of one size shows everything present, and an OS mark at the bottom right is the hold-to-talk button that speaks to a mounted `voice` cell over the page's own socket. The screen brings its own design language and a catalogue of thirty components an application may name without defining them, and curates what it shows: a relevance per window, a bar, a due clock and a judge. There is one state per member, held in the curator's memory as a cache over the application rows in the store, one small rest row beside them and the tree the display holds, and computed by a pass that is byte-identical with the reference model of the one document describing this template; every output renders that state by its own profile, and `/<mount>/` is the switch that leads to one of them. |
| [`door`](door/) | 1.0.3 | The first cell of a colony: a `code` cell that names the first lane, because `set_hop` is an edge's job and above the first cell there is no edge. |
| [`fetcher`](fetcher/) | 1.0.1 | One `web_fetch` cell for an outbound HTTP GET, with five knobs and no target. |
| [`figure`](figure/) | 3.0.1 | A character in a shared world: a world adapter and a handset around a referenced `simple-agent@3` that enrols with `name` and `core` entries, the world's tools as client tools of each turn, the handset a human channel to a colony, and a role (`human-sim` or `npc`) that sets the agent's frame. |
| [`file-space`](file-space/) | 1.6.1 | The files of one knowledge space, each a logical file hive under one address (`fh-<id>@<version>`), kept as content-addressed blocks and immutable versions in the space's one store, with a main line that moves by compare-and-swap and workspaces committed in two phases. |
| [`firewall`](firewall/) | 2.5.5 | Deterministic screening on an ingress channel drawn as topology: every inbound turn ends on `pass` with the body byte-identical, or on `reject` naming the rule that fired. |
| [`freeswitch`](freeswitch/) | 3.3.1 | A telephone as one channel of a person, in two halves inside one hive: a `voice` cell carries the media on its mount and a small state machine of a `code` cell keeps the calls. |
| [`graph-space`](graph-space/) | 1.1.4 | The graph of one knowledge space: the nodes of every source and the edges between them, resolved once (`resolved`, `unresolved`, `broken` with the time it broke, `external`), so a cross question (`callers`, `dependents`, `deps`, `path`, `similar`, `broken`) is answered from its own store without waking a file. |
| [`lead`](lead/) | 3.1.0 | The switch of a composite that chooses between targets, in a hive of two cells: for each call of its curator it names the way and the target and keeps the pending errand in its own store; every target is a knob of the composite, shipped empty. |
| [`librarian`](librarian/) | 1.0.5 | The catalogue of one knowledge space: one row per source (path, kind, one line, tags, top-level names), kept current from the space's `source_changed`, so a model finds a file or a symbol by name through the `lib_*` tools (`lib_find`, `lib_symbol`, `lib_related`, `lib_tree`) and reads it with `file_read` at the address it got; a direct address (`fh-<12 hex>`, `ob-<12 hex>`) resolves to its node, and object nodes answer only a round their row covers. |
| [`llm-registry`](llm-registry/) | 2.17.0 | The one way to operate models in a colony: a catalogue of model packages, global and targeted replacements, a tier index and the translation of each cell's prose requirement, resolved per subscribed brain by one precedence (targeted > global > prose > tier > start value) and pushed as a params-only message when the package changed, with the view per cell on `show`. A catalogue row carries its price steps by prompt length (`price_tiers`), and the registry pushes them with the model, so a cell books the cost of the step its prompt falls in. Its translator chooses a model for a requirement once per change and is never on the resolution path. |
| [`meclaw-os`](meclaw-os/) | 2.6.1 | The colony shell: the outermost of the four composition levels, five occupants, one empty container and the transit graph between them, and no cell of its own. The fifth is the model registry, the one way to operate models in the colony. |
| [`member`](member/) | 3.0.1 | One person as a composition level, holding the memory, the curated record, the screen and the keys, plus three open containers for that person's assistants, channels and apps. An app of theirs may put a view up and take it down again. |
| [`memory-drain`](memory-drain/) | 2.1.3 | The adapter between a write batch and the central memory, for bulk import of foreign history, and nothing shipped wires it (ADR-0012). |
| [`memory-hive`](memory-hive/) | 4.1.1 | A member's memory in sixteen cells: every turn becomes an append-only episode written without a model, and the read path answers only with rows the current round could have heard. |
| [`objects`](objects/) | 1.1.2 | The things one person keeps talking about, one row each with a type, aliases and six slots, learned in a round and shown only to the rounds it covers, whose brief goes to the curator, whose aliases go to memory and whose version goes to the graph space. |
| [`operator`](operator/) | 1.3.0 | One front door into the OS and one place a submission lives: a sealed hive at the colony shell with one occupant per subject, reached by naming a lane and never a cell. |
| [`org`](org/) | 2.3.1 | The namespace and nothing else: one hive with one open container and nothing but transit edges, because members of one organisation share a name and a boundary and no more. |
| [`presenter`](presenter/) | 2.1.3 | One app that asks a fast decider on every turn whether something on the screen would help, and shows it only when the decider is sure: a window with a working hint first, then catalogue blocks bound from the owning app's data sets as they arrive, gated by the screen's round and journalled per turn without the turn's text. |
| [`projection`](projection/) | 1.1.3 | One workspace of a `file-space` laid out as a directory under the owner's `base_path`, one permitted program run in it without a shell, and what it changed taken over into the workspace (a formatter at once, everything else as a proposal for `ws_adopt`) -- the child hive `./projection` of every file space. |
| [`receptionist`](receptionist/) | 2.1.3 | One agent per channel, built the moment a channel first speaks, so a shared communicator stops mixing the windows of many chats into one. |
| [`retry`](retry/) | 1.0.1 | A bounded retry loop around one tool in one `code` cell that counts nothing, because the wiring increments the attempt counter and the wiring bounds it. |
| [`scriptlet`](scriptlet/) | 1.0.1 | One `code` cell, shipped blank, for a script an `override_params` names. |
| [`session-keeper`](session-keeper/) | 2.9.0 | A session lifecycle in a hive of five cells, where a session is a channel generation and the model is a phone call: it begins on a channel with a turn, and it ends on that channel. |
| [`shelf`](shelf/) | 1.0.2 | One `store` cell with one table and no opinion about what goes in it. |
| [`simple-agent`](simple-agent/) | 3.0.1 | The agent of a colony in one sealed hive: a system prompt and messages, native tool calling and a loop until the model stops, over its own tools and the client tools its caller adds per turn, a curator and a memory hive; identity, brief, grants and models come from the colony's affinity, access and llm-registry over its contract lanes. The 1.x line, with its own affinity and access, is frozen since 2.0.0 as the directory `simple-agent@1.1.4/` for the pinners that still need it. |
| [`steward`](steward/) | 2.3.1 | The colony's control loop in a hive of seven cells. Deprecated since [#462](https://github.com/mmeyerlein/meclaw/issues/462) and renamed: a new control loop is an `argus`. |
| [`submit`](submit/) | 2.6.0 | Two occupants behind one door, and the only reach onto the mutation door in the whole tree: it asks the broker who may submit, and what it decides itself is the form of a subscribe edge. |
| [`summarizer`](summarizer/) | 2.4.1 | The session handover step in a hive of two cells, so that when a generation closes, its successor wakes up with yesterday. |
| [`talky`](talky/) | 10.0.1 | One template holding a whole conversational agent: `session-keeper`, `collector` and `dispatcher` as referenced units under one hive, plus an `llm` brain, the sidecar splitter, a `schemas` cell declaring the sections its own model is asked for, and one error collector. A model package reaches its brain through the `in_model` door. |
| [`telegram-connector`](telegram-connector/) | 2.2.9 | A Telegram chat behind one `proxy` cell with one credential, one wire in and one wire out, and no persona and no answer of its own. |
| [`terminal`](terminal/) | 1.0.2 | The last cell of a lane: a `code` cell that accepts anything and emits nothing, which turns an undecided destination into a documented stop instead of a dead letter. |
| [`tools`](tools/) | 1.7.4 | The tool surface of one assistant, one node with one contract, `tool_call` in and `tool_result` out, that also hands back the schemas of the tools it serves. |
| [`vault`](vault/) | 1.3.0 | A secret store in one cell with no operation that returns a secret: `use` signs on the broker's behalf so the secret stays home, and `deliver` hands out a ciphertext sealed to a key that dies with the task. |
| [`voice`](voice/) | 2.12.1 | A spoken conversation behind one cell, one WebSocket surface and one pair of provider credentials, where the connection is the session: opening the socket mints an id and closing it ends the session. |
| [`web`](web/) | 2.3.1 | A display in one cell, reached at `/<mount>/` on the colony's one listener, with a token stylesheet shipped as seed data, so a colony opens a second display by instantiating this template again under another mount. |

## Writing one

1. A template is a subtree: `template.json` at the root, one `config.json` per cell, sub-cells
   as nested directories, and no Rust.
2. `template.json` carries the name, the version and the description slots a colony serves over
   `/colony/templates`.
3. No edge leaves the subtree. Wiring the template into a colony is the job of the mutation that
   instantiates it.
4. A hive template seals itself: `params.ports: []`, one door edge per accepted lane, and a
   `params.contract` whose lane names say what the caller wants, never where it lands inside.
5. A bump moves three places in one commit: `template.json`, the H1 of the template's own README,
   and the row above. `scripts/check_catalogue.py` compares the row against `template.json`.
6. An instantiated node lands connected to nothing, and a subtree nothing crosses into derives
   inactive, so the mutation that instantiates it wires it too. To have it wired and not running,
   declare `"birth": "inactive"` on the `add_nodes` entry. Such a cell is
   registered, addressable and persisted inactive, and no task is built for it, not even when the
   same mutation wires it. The next mutation that NAMES it wakes it, and only one that names it:
   a mutation elsewhere in the tree leaves it asleep however far its recompute reaches, and a
   restart brings it back the way it was ([#491](https://github.com/mmeyerlein/meclaw/issues/491)).
7. A class may carry more than one version
   ([#664](https://github.com/mmeyerlein/meclaw/issues/664)). The library is keyed by name and
   version, so a new version registers beside the one already there, in a directory named
   `<name>@<version>`; a bare reference resolves to the highest of them and `<name>@<version>` to
   exactly that one. Refused are the same `name@version` twice, and an unversioned entry beside
   versioned ones of the same name. There is no archive outside the scan and none is planned: it
   would be a second library, and the one in front of you already holds every version.

New templates arrive by the same rule that governs everything else in this repository: a subtree
plus its gates, and the substrate stays as it is. See
[`../CONTRIBUTING.md`](../CONTRIBUTING.md).
