# `memory-hive@4.1.1`

A **member's** memory as a hive of existing cell types — no new cell type, no Rust. Seventeen cells:
`store` (all durable data), `writer`, `recall`, `extract-glue`, `close-glue`, `closer`,
`dream-glue`, `dreamer`, `judge`, `clock`, `embed`, `dialectic`, `porter`, `tool`, `schemas`,
`entity-glue` (since 3.13.0, see [The entity graph has a producer](#the-entity-graph-has-a-producer-1057)),
`recur` (see [Recurring questions become prewarm candidates](#recurring-questions-become-prewarm-candidates-1249)).

What it delivers today (packages P2–P5 = spec phases 1–4, plus P15 = temporal truth):

- **Write path**: every turn becomes an append-only `episodes` row. LLM-free, immediate, the
  agent never waits.
- **Audience gate**: every durable row says WHO was present when it was learned, and the read
  path answers only with rows the current round could have heard. Fail-closed on both sides —
  see [The audience gate](#the-audience-gate--who-may-be-told-what-244) below.
- **Transfer**: the remembered content can leave this hive as a declared, versioned document and
  enter another RUNNING one, idempotently — see [Taking a memory out, putting it into another](#taking-a-memory-out-putting-it-into-another-243) below.
- **Recall tier 0**: a deterministic, token-budgeted bundle (active beliefs → open foresight
  facts → recent episodes). No LLM, no embedding, fixed latency.
- **Recall tier 1**: four retrieval legs — keyword (`search`), semantic (`similar`), graph
  (`traverse`), temporal (as-of `select`) — fused by RRF in code. Still **LLM-free** and
  deterministic. The message it delivers holds two documents: a bundle written for the model
  that has to answer, and the retrieval's own record beside it, in which every candidate says
  which leg found it — see [One tier-1 message, two documents](#one-tier-1-message-two-documents-gh-296).
- **Recall tier 2**: `dialectic` synthesises one answer over the tier-1 candidates with the
  source priority beliefs → facts → episodes and a **mandatory gap statement**.
- **As-of recall**: any tier can be evaluated at a past instant (`recall_as_of`) — "what was
  true in May" and "what did we believe in May" are parameters, not promises.
- **Supersession at read time (P15, narrowed by W2)**: which fact is in force is decided when the
  question is asked, on the version chain. Order alone decides only within ONE statement (a
  re-assertion of the same canonical claim); across two different values a span ends where an
  explicit closure says so, and `expired_at` is read rather than recomputed. A hit on a closed
  statement answers with the one that closed it and names the claim it replaced (`previously` in
  the bundle, the whole `history` chain in the diagnostic beside it). The
  invariant that buys: the same recall before and after a dream run returns the same candidates,
  byte for byte.
- **Time-range recall (P15)**: `recall_window_from`/`_to` turn the temporal leg from a point
  into an interval. Every version whose derived span intersects the window is a candidate of
  its own and carries the `span` it was valid for.
- **Extraction, one ingress (GitHub #298)**: the front-line model annotates the turn **in the
  answering turn itself** (`in_remember`), and that is the only lane that writes new facts
  mid-conversation. The batched `extractor`, its gate and its flush are gone — a second party
  reading the same turns a second time bought duplicates, not coverage. Two READERS stand behind
  the ingress and neither is a second write path: the night reads what is already in the store,
  and the close pass reads the session whole at its end, with the turns nobody annotated as its
  priority list. That lane is here since 3.0.0 (`close-glue` + `closer`, the `in_close_pass`
  ingress and the `close_report` exit,
  [#300](https://github.com/mmeyerlein/meclaw/issues/300), ruling Q9 of 2026-08-21) — see
  [The close pass](#the-close-pass-one-session-read-whole-gh-300) below.
  * **The annotation is an OBLIGATION with two parts (GitHub #299).** Every turn is annotated:
    `facts`, the delta of world state the turn carried, and `topic`, where the conversation
    stands. A turn that carried nothing is annotated as carrying nothing — an absent call is a
    fault, not a modest answer, because with one lane a turn nobody annotated is a turn nobody
    extracts. The queue is what makes that readable: `pending` now means exactly one thing,
    namely that no annotation ever arrived. Freshness is what the single lane buys back — a
    fact is queryable in the same turn that carried it, instead of after the gate interval the
    batch lane used to impose.
  * **One discipline, and the hive SHIPS it (GitHub #53)**: the contract lives in the front
    model's persona, outside this hive — so the hive ships it, in
    [`inline-contract.md`](inline-contract.md), the way it ships `predicate-core.json`. A
    vocabulary each extractor invents for itself is a vocabulary nothing can hold to account,
    and an extraction discipline each persona invents for itself is the same thing one dimension
    over. Measured without it: two history questions minted their own answers as facts on a
    fresh predicate spelling, each with a `valid_until` taken from the question's date range —
    closed on arrival, so the as-of leg could not see them while keyword and semantic still
    could. The rules state what to DO rather than a run of prohibitions, they are carried on
    every single turn, and their drift lock is
    `crates/meclaw-cells/tests/misc_3/gh299_the_contract_asks_for_both_parts.rs` — one direction now
    that there is one lane, plus a length bound, because what is in that block is paid for once
    per call. **Since 3.4.0 the hive does not merely SHIP the discipline, it OFFERS it**
    ([#606](https://github.com/mmeyerlein/meclaw/issues/606)): `./schemas` hands the
    model-facing copy out on `sidecar[]`, beside the tool schema, so the text a model reads
    comes from the hive that ingests what it produces. *That a persona pastes the block is
    retracted, not quietly reworded* (GH #525, and it was measured: nothing shipped executed
    it), and *that a collector HOLDS the text is retracted with it* — it composes the offers it
    was handed, it no longer owns one. See
    [the sidecar offer](#what-this-memory-asks-in-return-the-sidecar-offer-606).
  * **One turn is annotated once, and the queue says WHAT happened to it (GitHub #52, #298,
    #300)**: an annotation takes the queue rows of the turns it covered out of `pending` with a
    status of its own, and the queue therefore carries **four** values. `pending` — no annotation
    ever arrived, the one exception an operator looks for. `inline` — the front model annotated
    the turn while it was answering it and the block carried content. `nothing` — it annotated
    the turn and its answer was an honest empty one. `close` — the party that answered was the
    close pass rather than the turn itself: either one of its `close_write` blocks covered the
    turn, or its sweep settled a row of that session still sitting in `pending` when the pass
    finished. None of the three settled values is a rejection; the value says which reader
    handled the turn and how, which is what makes the per-turn contract measurable at all — the
    close pass wins over the other two, because booking a whole-session read as `inline` would
    lose exactly that distinction. The dedup cannot do this job: it compares claim bytes, and
    two models never phrase one claim identically, so a re-extraction lands on a NEW predicate
    spelling and the chain arithmetic runs on the wrong collective. A block that is not JSON at
    all, or that cannot be bound to a turn, covers nothing and leaves its row `pending` for the
    close pass — a considered silence and an unreadable block are not the same event.
- **Canonical predicates (0.2.0 P1)**: a predicate is a KEY, not prose — English, `snake_case`,
  the same key for the same relation whatever language the turn is in. The curated core
  vocabulary in [`predicate-core.json`](predicate-core.json) (29 entries, each marked `single` or
  `multi`) travels to the annotating model **inside the shipped contract block**, byte for byte
  and with its cardinality split; the axis hint the batched lane used to read out of the store
  and render into its own prompt went away with that prompt (#298), because the party that mints
  the facts now writes them from a persona this hive does not render. Reuse over minting is what
  makes the version chain fire at all, and what the ingress can still do mechanically it does:
  the written predicate is folded to its key form on arrival (lower case, `snake_case`, camel
  case split), so three spellings of one relation are one axis. Synonyms are NOT merged there —
  that needs the whole axis and belongs to the night. The counterpart rule is **entity
  fidelity**: only the predicate is canonicalised — subjects, objects, values and proper names
  are copied byte for byte, never translated and never spell-corrected, because a name the model
  "fixes" is a fact destroyed. Pinned by
  `crates/meclaw-cells/tests/misc_1/extract_canonicalization.rs` (deterministic) and by the scenarios
  C1 / C2 (model, `--with llm`).
- **The extracting model closes what it can SEE (statement identity W4, GitHub #13, ruling Q2
  option C)**: a **replacement window** — the OPEN statements of the axes touched most recently,
  each with its value, the instant it started and the id it carries — is shown to the model, and
  a fact may then come back with `replaces: <id>`. That becomes exactly the closure the nightly
  judge writes: `expired_at`, `superseded_by`, `closure_source`, one `update` on `facts`. The
  point is the north star of this memory — resolve the conflict IN THE TURN — and the model that
  reads the conversation is the only party present in it. **Since 3.0.0 the window's producer is
  the CLOSE PASS** ([#300](https://github.com/mmeyerlein/meclaw/issues/300), ruling Q9 of
  2026-08-21): the batch prompt that used to render it went with the batch lane (#298), and the
  pass that reads a session whole is the one party that can see an axis whole. **Since
  owner ruling R-39-1 (2026-10-26, GH #1322) the TURN has a window too, and Q9 is changed:** a
  correction of the person ("not Anna, but Anne") works from the turn it is said in. `./recall`
  parks the OPEN facts of the bundle it hands the speaking model as a `scratch` row of kind
  `window`, in the close pass's shape, under `turn-window:<session_id>|<turn_id>` -- both read
  off the context the edges stamped, so no body names a window -- and each of those fact lines
  carries a short `id` (eight hex digits of the row id, longer only where two shown ids share
  them). The inline block of the same round reads that row beside its own (`merge`), resolves a
  short id to the statement it names, and closes through exactly the rails below. No model call
  is added; a recall without a round parks nothing and renders no id, and so does an ask that
  serves someone else (`recall_caller` `outside`, `objects` or `resident`): that model never read
  the bundle. Both edges into the hive stamp `turn_id` off the HOP of the asking cell -- the
  recall ask and the `memory` section's `in_remember` alike (member, simple-agent@2) -- so one
  round id keys the window on both sides. A close pass never reads a turn's window.
  * **The window is the guard rail, and it is mechanical.** A `replaces` naming anything the
    window did not contain is discarded and logged; the window is parked in `scratch` under the
    round's own key and read back when the facts are written, so what is checked is what the
    model was provably shown (ruling Q2 rail 3). `expired_at is_null` in the `where` carries over
    from W3: a closure written on this lane never writes over a judged one.
  * **Being shown is EDGE TRUTH, never a body claim.** Only a block that came through the close
    lane may carry a `shown` array, and the ingress decides that from `context.close_pass` — a
    key the hive's own port edge stamps — not from anything the payload says. A front model does
    not get to declare what it was shown. An absent, unreadable or empty `shown` parks NOTHING: a
    missing window means no closure rather than an unguarded one, and a window that said nothing
    would be the second of those wearing the shape of the first.
  * **One list, by construction.** `open_axes()` in `close-glue` builds the `facts` block of the
    prompt AND the `shown` array of the write blocks out of the same rows, so "what was shown"
    and "what may be closed" cannot drift apart — the only way two lists never disagree is that
    there is only one of them. Its budget is `close_fact_rows` over the open facts of the
    session being closed; what the page left behind is counted and stated on `close_report`
    (`truncated`) rather than guessed at.
  * **A replacement points FORWARDS in time (GH #71).** The window says which statements may be
    closed and never said which of the two is newer, and the first live sample of three such
    closures contained one inversion: a statement ended by a fact three days its senior, which
    cost the run its only wrong answer. So the apply phase compares before it writes — the
    statement being closed must not have been asserted after the fact replacing it — and a
    refused closure is not a refused extraction: the fact is minted exactly as before, both
    statements stay open, and the pair is receipted in `scratch` under the round's key
    (`kind = extract-refusals`, with both values, both instants and the reason) so the night can
    still judge it. The comparison is this lane's own recency, `(valid_from, recorded_at, id)`,
    on the assertion still standing: two statements of ONE instant still replace one another,
    because the row being closed was read out of the store before this round's clock.
  * **Prompt rules** (the P1 discipline one dimension over): replace only when the new value
    updates the SAME matter, never on an axis that ENUMERATES (a second child, one more language,
    another plan), never the statement the fact merely repeats, and when in doubt leave
    `replaces` out — a missed replacement costs one outdated line, a wrong one removes a value
    that was true. A turn that PLANS, WANTS or HOPES something about a shown statement lands on
    that same subject and predicate with `fact_kind: foresight` and an empty `replaces`: an
    intention stands next to the fact it is about, it does not end it.
  * **Receipt and revert.** The reasons of one extraction round are parked in `scratch` under
    that round's own key — the extraction lane's equivalent of the run receipt the night folds
    its closures into — which is exactly what `closure_source` names (`extract:<key>`), so a
    closed fact reads back to the turn that replaced it and one round reverts with one `where`
    (`update facts set closure_source = '' where closure_source = 'extract:<key>'`, plus the next
    re-derive). The key used to be a batch's; since per-turn extraction (#298) it is the key the
    annotation's own round trip minted, so the unit that reverts together is one annotation
    rather than one gate interval. The model's reason is structural rather than prose: the
    replacing value, the value replaced and the episode both came from.
  * **The night validates it** (guard rail 3, second half): the canonicalisation round's axis
    pages also carry statements a RECENT extract closure ended (`canon_extract_lookback_days`),
    and the judge may contradict one. A contradiction clears the attribution and the re-derive of
    that same night withdraws the columns — the W3 revert, one producer over. Only the closures
    this lane wrote are reviewable there: a round that could revoke a JUDGEMENT would make
    "only close, never delete" revocable by the party that wrote it. **Direction needs no
    judgement (GH #71)**: a closure whose `expired_at` lies before the statement it ended was
    written the wrong way round, and the scan of the night takes it back itself — same revert,
    same receipt key in the run's books (`reopenings`), and the closure is not put in front of
    the judge at all, because the round does not buy an opinion about a row it just cleared.
  Pinned by `crates/meclaw-cells/tests/misc_8/w4_extract_replaces.rs` (free) and by scenario C14
  (free, the real window with the close pass's answer handed in, both gate halves). The paid
  twin C15 went with the batch lane it drove (#298) — a live model on this lane is measured by
  the conversation-guide harness now, not by a scenario of its own.
- **A predicate names the subject matter, never the speech act (GH #67)**: `plans_to_beat`,
  `wants_to_move_to` and `hopes_to_visit` are not relations, they are sentences about relations
  this memory already has — and a value that lands on one of them is invisible to every question
  about the matter it updates, because the currency question groups by
  `(canonical_subject, canonical_predicate)`. Measured: one store held `has_experience "setting a
  personal best time of 27:12 …"` and `plans_to_beat "personal best time of 25:50"`, two axes for
  one matter, and answered with the older value across the whole statement identity track.
  * **The intention did not disappear, it MOVED onto the statement.** `fact_kind: foresight` is
    the marker — the column the tier-0 foresight leg has always filtered on — so a plan and the
    fact it is about share an axis and the currency question can finally see them together, while
    nothing that could tell them apart before has lost the ability. The tier-0 foresight leg
    filters `fact_kind = 'foresight'` and is unchanged since P3; a tier-1/2 candidate carries
    `intent: planned` and its line reads `… (planned)`; the nightly currency question sees
    `"intent": "planned"` on the statement, and question 3 says what that means — an intention
    never closes a statement that happened and is never closed by one, while two PLANNED
    statements of an axis may still replace one another.
  * **The rule is prevention, not repair.** A `plans_to_*` key cannot be aliased into
    subject-matter form generically (the matter varies per statement, an alias is per predicate),
    so the fix is what the extracting model is TOLD (`A PREDICATE NAMES THE SUBJECT MATTER,
    NEVER THE SPEECH ACT`, with the named shapes it refuses) plus the guidance in
    [`predicate-core.json`](predicate-core.json). Per-turn extraction (GH #298) retired the
    batch prompt that used to carry that telling, and with it the subject-matter window
    selection; **the telling now sits in the shipped contract block**
    ([`inline-contract.md`](inline-contract.md), GH #299), which is the only thing the annotating
    model is handed and which reaches it as this hive's own `sidecar[]` offer since GH #606 —
    pinned there by
    `crates/meclaw-cells/tests/misc_3/gh299_the_contract_asks_for_both_parts.rs`. Next to it
    [`predicate-core.json`](predicate-core.json) states the fate of the speech-act class and the
    `fact_kind: foresight` each example lands on. No
    speech act is seeded and none ever will be; the subject-matter
    examples there are deliberately seeded with NO cardinality, because a seeded verdict
    outranks the night's own and an over-cap axis of a `multi` relation is answered for good
    (GH #66).
  Pinned by `crates/meclaw-cells/tests/misc_1/f6_subject_matter_axis.rs` (free, 8 — the marker from the
  store column through the bundle to the nightly currency question, plus the seed file). Its
  scenario C22 went with the batch lane (#298): the case's subject was the window SELECTION the
  batch prompt did, and the living half of the issue — a predicate names the subject matter,
  never the speech act — is the seed file and the test above.
- **Predicate identity in the store (0.2.0 P2)**: `facts.predicate` is what was WRITTEN,
  `facts.canonical_predicate` is what it MEANS. The store owns the second one: it derives it on
  every write from the `predicate_aliases` table (`params.canonical` binding), backfills it once
  per `cell.db` at spawn, and re-derives the whole column on demand (`canonicalize`). All three
  identity-sensitive reads consume ONLY the canonical column — FTS indexes it, the axis leg
  anchors on it, the version chain groups by it — so there is one alias-aware place instead of
  three. Nothing is rewritten and nothing is deleted: dropping an alias row and re-deriving puts
  every fact back on its original spelling. Pinned by
  `crates/meclaw-cells/tests/misc_8/p2_canonical_chain.rs`.
- **Entity identity in the store (0.2.0 P4, ruling Q5)**: the same mechanism one dimension over.
  `facts.subject` is what was WRITTEN, `facts.canonical_subject` is WHO it is, derived from the
  `subject_aliases` table by the same binding machinery — so the axis the version chain groups by
  is `(canonical_subject, canonical_predicate)`, and `user` vs `user:alex` no longer splits a
  relation in half. The entity binding adds one thing the predicate binding does not have:
  `normalize`. Two spellings equal after Unicode composition, case fold and whitespace collapse
  are ONE identity at mint time, with no alias and no model — that is the only merge the store
  performs on its own, and it is provable rather than judged. Everything fuzzier than that stays
  a QUESTION: `alias_candidates` scores pairs (trigram Dice, hand-built, no extension) and hands
  them to the nightly GC, which judges with a top-tier model and persists an ordinary
  `set_alias`. Similarity never merges anything by itself — that is the safety net ruling Q2
  asks for, and it is why an unusual place name survives a store that has a similar one in it.
  Pinned by `crates/meclaw-cells/tests/misc_8/p4_entity_axis.rs` and the scenario C4 (free).
- **Statement identity in the store (W2, GitHub #13, ruling Q1)**: the same mechanism a THIRD
  dimension over, and the one that changes what supersedes what. `facts.claim` is what was
  written, `facts.canonical_claim` is WHICH VALUE it is, derived from the `claim_aliases` table by
  the same binding machinery — so the supersession unit becomes the statement
  `(canonical_subject, canonical_predicate, canonical_claim)` while the axis stays the retrieval
  grouping. The binding is deliberately **not** normalising: byte identity of the claim is the
  day-one canonical value, and merging two wordings of one value is a JUDGED alias (W6, below)
  with the same `claim_rejected_pairs` refusal log the other two dimensions have. Pinned
  by `crates/meclaw-cells/tests/misc_8/w2_statement_identity.rs` and
  `crates/meclaw-cells/tests/misc_8/w2_statement_chain.rs`, plus the scenarios C9/C10/C11 (free).
- **Judged claim aliases (W6, GitHub #13, ruling Q1 stage 2)**: what fills those two tables. On
  the axes the currency question already shows it, the nightly judge is asked which of the open
  statements are two WORDINGS of one value; a yes becomes one `set_alias` on the claim dimension
  and the `canonicalize` the round already ends with does the rest — the two rows share a
  canonical claim, become ONE statement, and W2's re-assertion arithmetic turns the older wording
  into history by itself. Nothing in W6 writes a closure. The danger is the mirror image of the
  value, so three things stand against it: the prompt rule that **quantities, dates and sizes are
  never a rewording** (`yoga twice a week` and `yoga three times a week` are two values, and
  merging them deletes the change the memory exists to remember), the `claim_rejected_pairs` log
  that travels back into the next payload as `known_different` so a refused pair is not retried
  every night, and the revert that has been the same since P2 — one `delete` on the alias row plus
  the next re-derive. The keyword index keeps reading the **written** claim, so recall on the
  original wording survives a merge. Pinned by `crates/meclaw-cells/tests/misc_8/w6_claim_aliases.rs`
  plus the scenarios C17 (free, the whole yoga form end to end) and C18 (`--with llm`, a real
  judge on a rewording pair and a quantity trap in one payload).
- **The canonicalisation round (0.2.0 P5, rulings Q1/Q3/Q5)**: the nightly run is the
  **persisting twin of the extractor**. The extractor keeps a NEW turn on the axes that exist;
  this round repairs the axes that already fell apart. Once a night, after the dreamer's
  verdicts are parked and before the supersession arithmetic, `dream-glue` reads back what it
  has already decided (the judged cardinality, and the claim pairs an earlier night refused),
  scans the store, asks `alias_candidates` for entity pairs and puts up to FIVE questions to
  `judge` in ONE payload (since GH #69 only the ones it has data for): which predicate keys name the same relation (with the subjects each key is used
  on, and the core vocabulary as the target anchor), which candidate pairs are the same entity
  (with the facts of both sides), which of the open statements on an axis are still true (W3),
  whether a relation is functional or enumerating (W5) and which statements of one axis are two
  wordings of one value (W6). One call a night, sections that give each other context: the
  currency question needs exactly the identity the first two establish, and the rewording
  question reads the same axes the currency question is built from. What comes back becomes the
  closures first, then the cardinality rows, then `set_alias` per accepted pair (all three
  dimensions), `reject_pair` per refusal, then exactly ONE `canonicalize` — in that order, so no
  reader ever sees a half-written judgement and no closure is written against an identity the
  same round has already moved. **Never a delete, never an
  edit of a written value**, so the whole round reverts with a `delete` on the alias table plus
  a `canonicalize`. Because it runs BEFORE the arithmetic, an axis merged tonight fires its
  chain tonight. Pinned by `crates/meclaw-cells/tests/misc_8/p5_canonical_dream.rs` (free) and the
  scenarios C5 (free, judgement handed in) / C6 (`--with llm`, real judgement).
  * **A closure across two spellings does not hide the merge it proved (GitHub #73)**: when a
    statement written under spelling A is closed by a statement written under spelling B, A is
    open nowhere any more -- and the two identity questions used to be built from open rows only,
    so the alias that would unite the two chains was never proposed, in exactly the case where a
    closure had just proved the two spellings name one thing. The identity questions therefore
    have a **read of their own**: the closed rows, most recently ended first,
    `canon_closed_rows` of them, and up to `canon_max_closed_axes` spellings out of
    that page are merged into the inventory and the entity context at the meeting point. Bounded
    on ROWS and never on a clock, because `expired_at` is an EVENT time -- the instant a
    statement stopped being TRUE -- and it says nothing about when the closure was written, so the
    review lane's lookback (`canon_extract_lookback_days`) is the wrong bound for this
    question and stays where it is. The merge is a union, so it can only ever ADD a spelling no
    open row carries; the open side keeps its slots in the entity context and a closed claim
    fills what is left. Pinned by `crates/meclaw-cells/tests/misc_1/f10_closed_spelling_identity.rs`
    (free) and by C6, where spelling A is closed by spelling B and the next night proposes the
    alias.
- **The refusal is remembered (0.2.0 P5)**: a NO used to cost the same top-tier call every night,
  because only ACCEPTED pairs disappeared from the candidate feed. Each binding may now declare a
  `rejected` table (`params.canonical.rejected`); `reject_pair` upserts the unordered pair and
  `alias_candidates` excludes it. The alias table could not carry it — its `canonical` column is
  `NOT NULL`, and a NULL there would read as "resolves to nothing". Additive migration like every
  other step of this wave: an existing `cell.db` grows the table on the next wake.
- **The gate is split (0.2.0 P5, ruling Q1)**: a dream run is judged by two sets, not one.
  *Invariance set* — a question the run is not about answers **byte-identically** before and
  after it, history fields included (the P15 criterion, unchanged). *Improvement set* — the
  knowledge-update question has to MOVE toward the truth: the current value with its past
  instead of both values side by side. A regression in either half is a red run. Scenario C5
  carries both halves in one case, C6 the same against a real judgement; since W3 the same two
  halves cover the closures as well (C12 free with a mocked verdict, C13 against a real judge) —
  and the invariance half is what a closure on an uninvolved axis would break, which is why such
  a verdict has to be discarded rather than merely regretted.
- **Nightly consolidation**: delta-scoped, idempotent, supersession instead of deletion.
- **Embedding lane**: optional by construction — a dead embedder degrades to a NULL queue and
  never blocks a write or a recall. An embedder on a grant whose credential is still on its way
  (a boot, a waking vault) answers a write call with `credential_pending`; that receipt goes back
  to `./writer`, which sends the item once more (`embed_again`, the item rides in
  `context.embed_item`). The second call opens a new round and runs as soon as the box arrives. A
  second receipt is not answered: the row stays `queued` for the night's backfill (GH #1292).
  The receipt of a query call goes to `./recall` as its query vector, empty, so recall fuses the
  other legs instead of waiting for one that never comes (GH #1338).

The store query layer (P3) and the graph/vector legs (P4) carry the reads: predicates,
`order_by`/`limit`, BM25 `search`, `traverse` and `similar` all run IN the store, so the code
cells rank and fuse instead of fetching everything.

## Lanes

The hive is an **island**: instantiate `add_nodes` and the `add_edges` in ONE mutation,
otherwise the subtree stays inactive and `clock` never spawns (the island-activation pattern:
an island without a crossing edge is never woken, so the mutation that creates the subtree has
to be the mutation that connects it).

**The address is the hive; the lane is the port** (GH #197, ruling 2026-08-18). `config.json`
declares an empty port list and a contract in lanes:

```json
"params": { "ports": [], "contract": { "accepts": […], "emits": […] }, "graph": { … } }
```

A mutation whose `add_edges` reaches ANY cell of this hive from outside — `./memory/store`,
`./memory/writer`, `./memory/recall`, `./memory/extract-glue`, … — is rejected with `error_code:
"hive_port_boundary"`, pre-destructively, in either direction. There is no exception any more:
`writer`, `recall` and `extract-glue` used to be ports, which meant every caller had to know
what the inside was called and no rearrangement of the interior was possible without breaking
them. Wire the **hive path** and put the lane on `hop.route`. Inside the hive nothing changes:
the internal graph wires whatever it likes, at any depth.

**And the store is writable only from inside** (GH #132): `store/config.json` declares
`"write_surface": "internal"`, so a write op (`insert`/`update`/`delete`/`create_table`/
`set_alias`/`reject_pair`/`canonicalize`) whose sender sits outside this hive is refused with
`error_code: "write_denied"` before it reaches the database. **Reads stay free from anywhere** —
which is what keeps a debug probe straight into `./memory/store` a legitimate move. The six
writers (`writer`, `recall`, `extract-glue`, `dream-glue`, `embed`, `porter`) all live in the hive, so
nothing about the shipped topology changes; what changes is that the memory can no longer be
edited past its own lanes.

The same `config.json` also declares `"write_surface": "internal"` in its **`contract`** block
(GH #260). That is the other half, and it is a separate key on purpose: the one above bounds what
the store's own `handle()` runs, while the `transfer` body slot is answered by the substrate
**before** `handle()` — so without the contract key an `import` would write rows straight past
ruling F3. Both halves use the same owning scope, so the store still has exactly one boundary; an
`export` is a read and neither half bounds it.

| Lane | Direction | The edge must carry |
|---|---|---|
| `in_episode` | in → `./memory` | one turn to remember — **one message carries one turn and its own provenance**, which is why `speaker` is answerable at all: identity travels per message, so two turns of one session can name two different people (GH #272). `session_id`/`turn_id` are ingress context keys and travel by themselves; optionally `set_context: {happened_at: "hop.happened_at"}` for historical ingest. **Plus the provenance of the turn, and it is not optional**: `set_context: {audience_set: …, channel: …, speaker: …}` (or `agent_id` on an assistant turn). Missing `audience_set` or `channel` → nothing is written and the turn leaves on `reject` — see [The audience gate](#the-audience-gate--who-may-be-told-what-244) |
| `in_query` | in → `./memory` | `set_context: {recall_query: "hop.recall_query", memory_tier: "hop.memory_tier", recall_as_of: "''", recall_window_from: "hop.recall_window_from", recall_window_to: "hop.recall_window_to"}` — the caller must send all five keys on EVERY hop, empty string = unset (see the trap below). **`recall_as_of` has no producer in the shipped composites**: `collector/assemble`'s `emits.hop` carries `recall_query`, `memory_tier`, `recall_window_from` and `recall_window_to` and no as-of key, so an edge reading `hop.recall_as_of` would fail to evaluate and the colony would skip the whole edge. Promote the constant empty string there — a point recall — unless your own caller has a source for the instant. The `phase: "recall"` hop that starts a fresh chain is stamped by the hive's OWN door edge now, not by the caller. **Three more keys are read and none is required**: `session_id` scopes the session read (the tier-0 leg answers with THAT session's episodes; a question naming none reads a session called `default`), `speaker` names who asks (a `member:` of the round, set by the caller's lane; without it the asker is the one member of a 1:1 `audience_now`, in a group nobody, and an ask of nobody lifts no muted topic), and `recall_caller` is a **reply-to token this hive never reads** -- whatever a caller puts there rides through untouched and comes back on `hop.recall_caller` of the `bundle` and of a `reject`, which is how one hive serves several askers and each of them gets ITS answer ([#532](https://github.com/mmeyerlein/meclaw/issues/532)). It has to change compartment on the way out, and this hive is the only place that can do it for every caller at once: on the hop it would not survive, because the `recall` cell forms its own hop and only context travels (GH #411), and a door guarded on context ALONE is condemned by `crates/meclaw-cells/tests/misc_2/gh173_shipped_hive_contracts.rs`. **Plus the asking round**: `audience_now` and `channel` are required, `channel_open_history` is optional (default closed); without the first two the question is refused rather than answered unfiltered |
| `in_remember` | in → `./memory` | the same `audience_set` and `channel` as `in_episode` — this lane mints facts directly, so it is the one place a missing audience would produce an untagged row with no episode to refuse it first. Beyond that, nothing but the annotation itself: the door stamps `store_origin`/`mem_phase` inside. The form comes from [`inline-contract.md`](inline-contract.md), and **since 3.4.0 this hive hands the model-facing copy out itself**, on `sidecar[]` of `in_schemas` ([#606](https://github.com/mmeyerlein/meclaw/issues/606)) — what arrives here is the `memory` SECTION of one ```` ```sidecar ```` block, cut out by the asker's splitter and carried on a message of its own. *That the model writes a ```` ```memory ```` fence of its own is retracted, not quietly reworded*: one fence with one top-level key per section is the frame now, the asking collector owns it, and this hive owns one key of it. *That the front model's composite CARRIES the contract text is retracted with it* (GH #525 put it there, #606 takes it back to the reader) — the collector composes what it was offered. The old `extraction` shape stays readable at the ingress on purpose, so the rewiring goes in two phases ([#607](https://github.com/mmeyerlein/meclaw/issues/607)). The section has TWO parts (#299): `facts`, the delta of world state the turn carried, and `topic`, where the conversation stands — a `topic` with `movement: "start"` or `"end"` writes the topics row next to the facts, `continue` writes none, and a turn that carried nothing still sends `{"memory":{"nothing_new":true,"facts":[],"topic":{"movement":"continue"}}}` rather than nothing at all. The caller's `session_id` must be in the context (it is, in the `talky` composite): a block that names no episode is BOUND to the newest `user` turn of that session, and one that arrives without a session cannot be bound and is rejected |
| `in_close_pass` | in → `./memory` | a session that just ended, to be read WHOLE once (GH #300, ruling Q9 of 2026-08-21). **Nothing travels in the body but the wall list** — the lane names a session and the hive reads its own turns; a curator's close batch also names the reference of every episode of the session in `wall_refs`, and the pass marks and counts the episodes whose row that list does not hold ([#1664](https://github.com/mmeyerlein/meclaw/issues/1664), see [The wall reference](#the-wall-reference-and-the-check-at-the-close-1664)). The context is the same provenance every write lane of this hive demands and is not optional: `set_context: {session_id: …, audience_set: …, channel: …}`; the pass proposes writes, so a pass without them would mint sharpened rows nobody can filter afterwards. The shipped caller already has all three — `talky`'s `./session-keeper → ./collector` close edge promotes exactly this set. Wire `close_report` in the SAME mutation. The pass costs one strong-model call per session — see [What a close pass costs](#what-a-close-pass-costs-measured) |
| `in_correction` | in → `./memory` | ONE fact or topic of a conversation that a third cell (the counselor) reports as wrong or new (R-39-1). The context is the provenance of every write lane, `set_context: {audience_set: …, channel: …}` — the round of the REPORTER, and the only round whose statements the check is shown. The body is one text turn whose `text` is a JSON object; see [A correction: one axis, at once](#a-correction-one-axis-at-once-gh-1323). Wire `correction_report` in the SAME mutation |
| `in_export` | in → `./memory` | `hop.export_to` names the run's directory, relative to the fence this hive's store declares in `params.transfer.base_path`; without it the hive's own name. The store writes `<dir>/memory-hive/seed/<table>.jsonl` for every table of the walk and `export_final.json` last, and the hive says `export_done` (see [Transfer](#taking-a-memory-out-putting-it-into-another-243)). Wire `export_done` in the SAME mutation — `required_drains` enforces it, and an export nobody drains reads the whole store for nothing |
| `in_import` | in → `./memory` | `hop.import_from` names the same run directory; nothing in the body and nothing in the context. The WHOLE directory is applied in one message and every file of it is parsed before the first row is written, so a document with one broken file writes nothing at all. Applying the same directory twice leaves the same state. A document whose declared schema disagrees with this store by a single column, in either direction, is refused on `reject` with nothing written |
| `tool_call` | in → `./memory` | one `memory_recall` call a brain made (#552), split out by a dispatcher and carried here by the member the asker stands in. The body is the tool_call turn and nothing else; `hop.tool_call_id` is the correlation the asking round waits on, and the hive's own door promotes it to `context.memory_call_id`. **Plus the asking round**, exactly as on `in_query`: `audience_now` and `channel`, and `session_id` if the session leg is to be scoped. The tier is NOT on this lane — how deep a recall runs is `tool`'s own `params.tier`, because a model that could choose its own depth could ask for one the instance was tuned away from. Wire `tool_result` in the SAME mutation |
| `in_schemas` | in → `./memory` | the names a collector declares it uses — `{"tools": ["memory_recall"]}` in the body, or `["*"]` for everything this hive declares, which is one schema. Nothing on the hop but the lane, nothing in the context. It is not a tool round and carries no `tool_name`. **The answer is not only about the names asked for** ([#606](https://github.com/mmeyerlein/meclaw/issues/606)): every answer of this lane also carries `sidecar[]`, what this memory asks of whoever talks to it. Wire `tool_schemas` in the SAME mutation |
| `in_model` | in → `./memory` | a model package for ONE of the four llm cells, pushed by the colony's `llm-registry` ([#858](https://github.com/mmeyerlein/meclaw/issues/858)): a **params-only** body (an empty `system` slot, no `messages`), with `hop.subscriber` naming the cell's path. The door reads the last segment of that path and hands the push to `./closer`, `./dialectic`, `./dreamer` or `./judge`; a message with no `hop.subscriber` at all would reach all four (the permissive guard of GH #478), and only a hop set by hand -- `POST /messages` or an edge the owner applied -- can be one, since the registry always names the cell; the cell merges it into its live params and answers nothing. See [The model door](#the-model-door-and-what-each-cell-needs-858). Since 3.6.0 |
| `model_refused` | out → the registry's road | a model push one of the four llm cells refused: its error, with `hop.refused_subscriber` (that cell's path) and `hop.refused_model`, instead of as a verdict inside the hive. Draw it back to the registry beside the push edge, or it dead-letters `no_route`. Since 3.6.1 ([#863](https://github.com/mmeyerlein/meclaw/issues/863)) |
| `bundle` | out → your consumer | condition `hop.route == 'bundle'` on an edge FROM `./memory`. It carries `hop.recall_caller` back, off the `context.recall_caller` the question came in with and empty when it came with none — a caller with more than one asker routes the answer on it, and one with a single asker ignores it ([#532](https://github.com/mmeyerlein/meclaw/issues/532)) |
| `close_report` | out → your drain | condition `hop.route == 'close_report'` on an edge FROM `./memory`. **Drain it.** It is the ONLY positive signal the close lane has — the pass writes through the inline ingress, which answers nobody, so without this drain a caller cannot tell a pass that ran and changed nothing from a pass that never ran at all. Eight numbers ride on the hop: `added`, `sharpened`, `corrected`, `closed`, `restated`, `unseen_refs`, `exceptions` (the `pending` rows of this session the pass swept) and `truncated` (what the page bounds left behind); since [#1664](https://github.com/mmeyerlein/meclaw/issues/1664) also `wall_unresolved`, the episodes whose row on the curator's wall the close batch does not hold (marked, never deleted). A pass that got no verdict leaves on `reject` instead, with `hop.reject_reason == 'closer_failed'` — nothing was written and the exception list was NOT swept |
| `correction_report` | out → your drain | condition `hop.route == 'correction_report'` on an edge FROM `./memory`. **Drain it.** The receipt of one correction: `hop.result` `closed`, `added` or `refused`, `hop.reason` why, `hop.correction_ref` the report's own `ref` (at most 64 characters, any `|` removed), `hop.correction_key` the run. A store refusal inside a correction leaves on `reject` with `hop.phase == 'correct'` and the same `correction_key` and `correction_ref` |
| `export_done` | out → your drain | condition `hop.route == 'export_done'` on an edge FROM `./memory`, PLAIN: this hive's store has written its whole seed set into `<fence>/<dir>/seed/`, marker and all, and says so itself ([#555](https://github.com/mmeyerlein/meclaw/issues/555)). `hop.seed_dir` names the directory RELATIVE to the fence the store declares (`params.transfer.base_path`), `hop.export_hive` names the hive, `hop.export_of` how many tables travelled and `hop.rows_written` how many rows |
| `dump` | out → your drain | condition `hop.route == 'dump'` on an edge FROM `./memory`, and make it a PLAIN one: an edge that also tests a second hop key evaluates to `false` under the `required_drains` probe and reads as no drain. Since #555 it carries ONE thing, and since [#261](https://github.com/mmeyerlein/meclaw/issues/261) exactly ONE message of it: the receipt of an applied import, for the whole directory rather than per part (`hop.export_of` counts the tables applied, `hop.rows_written` the rows that were new, `hop.export_final` is always `'1'` because a directory is applied whole or not at all) — the export writes its own files and reports on `export_done`, so the `dump_kind` key that told the two apart is gone with the distinction |
| `tool_result` | out → your caller | condition `hop.route == 'tool_result'` on an edge FROM `./memory`. One tool_result turn under the original `hop.tool_call_id`, ready to re-enter the round that made the call. A REFUSAL leaves here too and not on `reject`: `hop.error_code` carries the recall cell's own `reject_reason` verbatim (`missing_audience`, `missing_channel`, `half_open_window`, `store_refused`) plus this hive's own two (`malformed_tool_call`, `memory_not_configured`). A call that is not answered stalls the asking round until its idle window runs out, which is why every case answers |
| `tool_schemas` | out → your caller | condition `hop.route == 'tool_schemas'` on an edge FROM `./memory`. One `{name, description, parameters}` for `memory_recall`, provider-neutral, plus in `unknown[]` the asked names this hive does not serve and in `sidecar[]` the section this hive asks for in return: one `{section, required, schema, instruction}` with `section: "memory"` and `required: true` ([#606](https://github.com/mmeyerlein/meclaw/issues/606)). All three slots are `required: true` in the emitted body — `schemas` carries `contract.version` `1.1.0` for the new one — and `sidecar[]` is filled on EVERY answer of the cell, the `tools_missing` one included, because a section is not a response to a name. A lane of its own and NOT `tool_result`: a result belongs to a call somebody made, this belongs to a start-up question |
| `recurring` | out → any app that subscribes | condition `hop.route == 'recurring'` on an edge FROM `./memory`. Once per dream run, one message per audience set: `{candidates: [{topic, query, tool, triggers, rrule, tz, lead_min, ttl_min, evidence}], audience_set}` — the member's routines as prewarm candidates ([#1249](https://github.com/mmeyerlein/meclaw/issues/1249), see [Recurring questions become prewarm candidates](#recurring-questions-become-prewarm-candidates-1249)). Every candidate carries a `ttl_min` and a tool. Nobody answers it, and it is no required drain |
| `reject` | out → your drain | condition `hop.route == 'reject'` on an edge FROM `./memory`. **Drain it.** `hop.reject_reason` names the case: `missing_audience` and `missing_channel` for a turn, block or question whose provenance was incomplete (#244), `inline_invalid` for a block that did not survive validation (since [#1724](https://github.com/mmeyerlein/meclaw/issues/1724) its text names each dropped item by its place in the block and its reason), `inline_partial` ([#1724](https://github.com/mmeyerlein/meclaw/issues/1724)) for the items `extract-glue` dropped from a block that filed others -- one receipt per block, place and reason per item, never echoing, beside what the block did file; `subject_missing` ([#1728](https://github.com/mmeyerlein/meclaw/issues/1728)) for facts whose subject was filled in with the member but whose turn your person did not speak (a peer's or the agent's) -- counted, beside what the block did file; `ambiguous_speaker` (since 3.5.0, [#849](https://github.com/mmeyerlein/meclaw/issues/849)) for facts that name no source while the turns they may answer name more than one -- they are not filed inline and the close pass speaks for the turn, and `unknown_source` for facts that name a source who is not behind a turn they can be bound to (the receipt shows a dropped source only in reference form and counts any other value, since the name is the model's text); both may leave next to what the same block did file. `quote_missing` ([#1079](https://github.com/mmeyerlein/meclaw/issues/1079)) is for facts without a `quote` while `require_quote` is on: one receipt per block, counting and never echoing, beside what the block did file. `verify_failed` ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)) is for facts the curator's word-for-word check refused and kept (`sidecar_verify` with `"mode": "mark"`, the item carries `failed`): such a fact is filed under no source -- a quote of the advice labelled `person` would otherwise become the person's -- and the receipt counts them, never echoing. `stance_unknown`, `via_without_reported`, `answers_not_inline` and `answers_not_self` ([#1421](https://github.com/mmeyerlein/meclaw/issues/1421)) are the receipts of the three stance columns, counting and never echoing, beside what the block did file (section *How firmly the source said it* below). The transfer lane adds exactly two of its own since [#261](https://github.com/mmeyerlein/meclaw/issues/261) — `export_write_failed` (the store would not write its seed set: no marker, so the directory is not a document) and `import_failed` — and carries the substrate's own code beside them on `hop.store_error` (`transfer_seed_malformed`, `transfer_io_error`, `transfer_path_out_of_bounds`, `import_schema_drift`, …) with `hop.store_operation` naming the operation, for the reason this hive states everywhere else: that code list is OPEN, and a reason enum that had to grow with it would turn the next new code into a failed emit. Beyond those, two older things arrive here and the body says which: an inline block the hive could not bind, and a HALF window (exactly one of `recall_window_from`/`_to` non-empty), which is a caller bug and leaves at request entry before the leg fan. Undrained, a refused block is an unrouted dead end — nobody ever learns the memory was not written — and a refused question leaves the caller waiting for a bundle that never comes. A colony that ran the inline lane for weeks with only the recall half drained is where that lesson comes from. **Since 2.3.1 the same lane also carries what this hive's own STORE would not do** (`hop.reject_reason == 'store_refused'`, `hop.store_error` = the store's `error_code`, `hop.store_operation` = the op it refused): a read or a write that came back refused stops its lane there instead of being read as zero rows. The nightly consolidation reports here too -- it has no caller of its own, and the alternative was reporting nowhere. `op_not_accepted` ([#1229](https://github.com/mmeyerlein/meclaw/issues/1229)) is the writer refusing a `clock_op` that is not a `trigger` of the night: the lane ends at `./writer`, and an `add`, `modify` or `remove` from outside never reaches the clock (section *The night* below). See [When the store says no](#when-the-store-says-no-gh-343-since-231) |

**The drain is enforced, and it is enforced in lanes** ([#237](https://github.com/mmeyerlein/meclaw/issues/237)).
`params.required_drains` used to pair a PORT with the route it must drain, and it fired when
something outside wired that port — which a sealed hive has no way of letting happen, so the
declaration could never fire again and was removed with the seal rather than left as decoration.
It is back in the vocabulary the seal left standing, and this hive declares eleven entries:

```json
{"accepts": "in_episode",    "emits": "reject",       "because": "…"}
{"accepts": "in_remember",   "emits": "reject",       "because": "…"}
{"accepts": "in_query",      "emits": "reject",       "because": "…"}
{"accepts": "in_close_pass", "emits": "close_report", "because": "…"}
{"accepts": "in_close_pass", "emits": "reject",       "because": "…"}
{"accepts": "in_correction", "emits": "correction_report", "because": "…"}
{"accepts": "in_correction", "emits": "reject",       "because": "…"}
{"accepts": "in_export",     "emits": "export_done",  "because": "…"}
{"accepts": "in_export",     "emits": "reject",       "because": "…"}
{"accepts": "in_import",     "emits": "dump",         "because": "…"}
{"accepts": "in_import",     "emits": "reject",       "because": "…"}
{"accepts": "tool_call",     "emits": "tool_result",  "because": "…"}
{"accepts": "in_schemas",    "emits": "tool_schemas", "because": "…"}
```

Read as: *a caller that sends me `in_remember` must subscribe to `reject`.* A mutation that wires
either ingress without the drain comes back `required_drain_missing` and changes nothing; the
hive's own sentence travels into the refusal. The boot path only WARNS — a birth topology is
authorship, and a colony that cannot boot is worse than one that says so in its log.

One limit, stated so nobody meets it as a surprise: the check probes your subscription with the
lane alone. An edge that tells lanes apart by a second `has()`-guarded hop key evaluates to a
clean `false` under that probe and is read as no drain. Give the reject lane an edge of its own.

`recall_query`, `memory_tier`, `recall_as_of`, `recall_window_from`, `recall_window_to`,
`happened_at`, `store_origin` are **not** ingress context keys (that list is closed: `turn_id`,
`session_id`, `user_id`, `chat_id`, `locale`). They are promoted from `hop` by the caller's edge onto
the hive — the `rag_question` pattern. Since 3.4.1 every exit edge of this hive deletes all five
again, so a question does not ride past the hive's own rim
([#823](https://github.com/mmeyerlein/meclaw/issues/823), `docs/development-rules.md` § 8c).

**A second consumer is where the hive's own bookkeeping starts to travel** (GH #152).
`mem_phase` and `recall_id` belong to this hive and are *persistent* context: once a consumer
has asked once, they ride along in everything that consumer emits afterwards — including an
errand it hands to a **second** agent, whose collector then asks this hive with a phase it never
set. The request entry recognises that case by the hop the hive's own door edge stamps
(`phase: "recall"`) and starts a fresh chain regardless of what the context carried, so a caller
does not have to know about keys it does not own. Since GH #197 that stamp is genuinely the
hive's business: the door `. -> ./recall` sets it, and no caller can get it wrong. **Nothing is
required of the caller here** — but if you want to be explicit, `delete_context: ["mem_phase",
"recall_id"]` says the same thing at the wiring level. Before the fix this was a *silent* stall:
the request parked, the caller waited for a bundle that never came, and there was no error, no
dead letter and no log line to find.

**Trap worth knowing:** a `set_context` whose CEL expression reads a hop key that is *absent*
fails to evaluate, and a failed modifier makes the colony **skip the whole edge**. Any optional
hop key must therefore always be present (empty string = "unset"), or the modifier must not
mention it at all. Both P5 lanes hit this: the `happened_at` probe emits the key unconditionally,
and the `embed → recall` edge deliberately does not re-promote `recall_id` (context is persistent
anyway).

**That trap is the whole contract of the two window keys.** `recall_window_from` and
`recall_window_to` are optional in MEANING, never in PRESENCE: a `set_context` whose CEL
expression reads a missing hop key fails, and a failed modifier makes the colony skip the whole
edge — so the caller must ALWAYS send both keys, if need be as an empty string. Omitting them
does not fall back to a point query; it silently drops the entire recall request. Empty +
empty = point query on `recall_as_of` (or "now"), both filled = interval, exactly one filled =
`hop.route == 'reject'` out of the hive on the `reject` lane. Both filled **on a tier-0 request** is
the one case the lane cannot answer: the bundle comes back on the `bundle` lane as usual
and says so, with `hop.window_ignored = "1"` and a `window_ignored` block in the body (0.2.0 P7).

**Who derives the window is CURRENT DESIGN, not a settled boundary.** The rule above — the hive
does not guess, the consumer derives the window — is deliberate and it is also the reason the
window machinery has, so far, no caller: a consumer that pins both keys to the empty string runs
every question as a point recall, including the explicit time-range ones the window was built
for. Moving the derivation to the hive side is tracked in
[#55](https://github.com/mmeyerlein/meclaw/issues/55); the keys, the reject rule and the tier-0
notice are unaffected either way.

## The recall tool ([#552](https://github.com/mmeyerlein/meclaw/issues/552))

Everything above is the AMBIENT leg: a collector asks this memory once per turn, before the
model has seen anything, and the bundle is in front of the first call. That leg cannot answer a
question about a time RANGE, because nothing has decided yet that there is one. The tool is the
other half — the deliberate lookup a model asks for by name — and since 3.2.0 it is served here.

**It used to be served somewhere else, and that is the whole point of the change.** Until this
version the name `memory_recall` was answered by the COLLECTOR out of its own recall port: a
private composite edge carried the call into `collector/assemble`, the bundle came back on a
second private lane, and the schema the model read was typed by hand — as a projection of THIS
hive's `in_query` contract, in a template that answers no recall, and a second time as a seed row
in a brain. Three copies of one contract, each able to drift on its own, held together by a test.
Now the hive that enforces the rules writes them down: one declaration, in the file that refuses
a half-open window.

Two cells do it, and neither of them retrieves anything:

- **`schemas`** answers `in_schemas` with one `{name, description, parameters}`. It is the
  `tools` hive's cell, byte for byte in lane pair and answer shape (GH #548), so a collector cuts
  this answer together with a tools hive's and a core's without knowing which was which.
- **`tool`** is the translation. One way it turns a `tool_call` — arguments as a JSON string, one
  correlation id — into the ask `./recall` already understands, stamping the tier out of its own
  `params.tier`. The other way it turns the bundle, or the refusal, into one `tool_result` turn
  under the original call id.

**The tier is configuration and stays configuration.** `tool`'s `params.tier` is what the ask
carries; a model that could choose its own depth could ask for one the instance was tuned away
from. Empty switches the tool off, and a call then comes back as `memory_not_configured` rather
than being asked into a void — an unanswered call stalls the asking round until its idle window
runs out.

**A refusal is an answer.** `missing_audience`, `missing_channel`, `half_open_window` and
`store_refused` reach the caller as `hop.error_code` on a `tool_result`, not on `reject`. The
vocabulary is the recall cell's own, handed on verbatim: a second set of names for the same four
cases would be a translation nobody maintains.

**Wiring it takes four edges at the member rim**, and they are template edges rather than
v-lanes on purpose — the member is a mandatory hop anyway, because it is the level that stamps
`audience_now` and `channel`, and an edge on disk is an edge an audit can read:

```json
{"from": "./assistants", "to": "./memory-hive",
 "condition": "hop.route == 'tool' && hop.tool_name == 'memory_recall'",
 "modifier": {"set_hop": {"route": "'tool_call'"}, "set_context": {…}}}
{"from": "./memory-hive", "to": "./assistants",
 "condition": "hop.route == 'tool_result'",
 "modifier": {"set_hop": {"route": "'in_tool'"}}}
{"from": "./assistants", "to": "./memory-hive",
 "condition": "hop.route == 'schemas'",
 "modifier": {"set_hop": {"route": "'in_schemas'"}}}
{"from": "./memory-hive", "to": "./assistants",
 "condition": "hop.route == 'tool_schemas'",
 "modifier": {"set_hop": {"route": "'in_menu'"},
              "set_context": {"tool_answerer": "'memory'"}}}
```

The answerer is called `memory` — short, no hyphen, the spelling `tools` and `cogny` already
use. It is what the menu merge keys its store table on, so a third answerer joins the menu
instead of overwriting it.

### What this memory asks in return: the sidecar offer ([#606](https://github.com/mmeyerlein/meclaw/issues/606))

`in_schemas` is the lane on which **whoever is reached declares themselves**, and #552 read that
sentence one word too narrowly. It moved the *tool* declaration into the hive that serves the
tool and left the *extraction* declaration exactly where it had always been: as a literal,
`EXTRACTION_CONTRACT`, inside `collector/assemble` — one composite away, in a cell that enforces
not one of the rules it was reciting, held to this hive's ingress by nothing but a test. Same
defect as #552, one dimension over, and the fix is the same shape: **since 3.4.0 `./schemas`
answers with `sidecar[]` as well.** One offer, `{"section": "memory", "required": true,
"schema": …, "instruction": …}` — the shape of the section object as a JSON Schema, and the
discipline that goes with it as text.

**The offer travels on EVERY answer of that cell**, including the one that served none of the
names it was asked for and the `tools_missing` one. A section is not a response to a name: it is
what this hive asks of anybody who talks to it at all, so an asker that declared no tool of ours
still learns what has to be written into its model's answers. `schemas` therefore carries
`contract.version` `1.1.0` and a third `required: true` body slot beside `schemas[]` and
`unknown[]`: an answer that were allowed to arrive without the offer would read as a hive that
asks nothing of anybody, and the answers that would be allowed to drop it are precisely the two
an asker gets when its wiring is not yet right.

**The fence is not named in the offer, and that is the whole shape of #606.** Until it, this
text opened by telling a model to write ```` ```memory ````: one section, one fence, one
consumer, and a second consumer of the same fence would have cost a second block. *That
instruction is retracted, not quietly reworded.* The frame belongs to the asking collector now
— ONE ```` ```sidecar ```` block holding ONE JSON object with one top-level key per section. It
merges the offers of everyone it asked the way it already merges a tool menu (GH #529) and
writes the rendering to `system.instructions.sidecar` on the MENU message; the asker's own
splitter takes the block back out and hands each section on separately. This hive says only what
belongs under the key `memory`, so a second reader now costs an offer rather than a fence. The
`nothing` form moved with the frame and is now
`{"memory":{"nothing_new":true,"facts":[],"topic":{"movement":"continue"}}}`.

**[`inline-contract.md`](inline-contract.md) stays the AUTHORITY.** The offer carries the copy
that actually reaches a model; the file is where the reasoning behind every line of it is
written down, and a drift lock asserts that the two are one text (`gh299`, `gh525`). That
division is the point rather than a convenience: a rule whose only home is a prompt is a rule
nobody can audit, and a rule whose only home is a document is a rule nothing delivers.

**Every fact names the words it rests on** ([#1079](https://github.com/mmeyerlein/meclaw/issues/1079)).
The fact form carries `quote` -- the person's words the fact rests on, copied exactly -- and it
is `required`, so the rendered example shows it on every fact. This hive does not check those
words against the turn: the ingress never sees the turn's text in the phase that reads the
block. The asking side does, where the turn is still in hand. What the ingress can hold is the
presence, behind `require_quote` (§ *The params of `./extract-glue`*). The quote is evidence for
the asker and never memory: no table has a column for it, so the sixteen tables and the
transfer lane are untouched.

## The close pass: one session, read whole (GH #300)

Per-turn annotation is blind in one direction: the front model annotates the turn it has just
answered and cannot know the turn after it. So a value the conversation only settled at the end, a
correction three turns later and a claim the session itself retracted are all invisible to it. The
close pass is the answer, and ruling Q9 (2026-08-21) decided its shape: **one strong-model call
per closed session, reading the session whole**, not a cheap sweep and not a second continuous
writer.

Send a session to `in_close_pass` when it ends. Nothing travels in the body — the lane names a
session and the hive reads its own turns. Inside, `close-glue` reads four sets out of its own
store (the turns, the records those turns left standing, the topics still open and the
`pending` rows nobody annotated), parks them, renders one prompt per round, and `closer` — the
hive's `MODEL_CLOSER` slot — answers each with a verdict. A round is the set of turns with one
audience (GH #933): its prompt holds only those turns and only the open records and topics of that
same audience, every fact it writes carries that audience, and a turn without an audience is in
no prompt. The closer writes every record in the language its turns are written in, and the
dreamer every belief in the language of its facts -- never in a default English. The verdict costs one extra store round trip on
purpose: a `code` cell is stateless, and every one of the four points needs something only the
READ phases saw, so the verdict parks itself next to those four sets and is read back with them.

**Four points, and they are obligations** (they are the prompt's own words, and each is checked
mechanically afterwards):

1. Add only what is missing.
2. Correct only by superseding the record you name.
3. A sharpening points at a record and never replaces it.
4. Do not restate what is already there — "nothing to add" is the expected answer for a
   well-annotated session.

Point 4 is checked **twice**: here against the session's own open records, and again at the
ingress, whose `claim_hash` dedup drops a restatement whatever this pass believes about it. The
turns marked `"annotated": false` are the priority list — the exception rows of
[the queue](#idempotency) — and a pass that reaches its verdict sweeps them; a pass that does
**not** reach one leaves them exactly where they were, because a turn nobody looked at must not
be booked as looked at.

Everything the pass writes goes out through the ordinary inline ingress — there is no second
write path in this hive. What separates it from a front model's annotation is one context key the
hive's own port edge stamps (`close_pass`), and that key buys exactly one privilege: the block may
carry a `shown` window, so its `replaces` can be honoured — see the replacement window in the
opening list above.

What the pass did leaves on `close_report` with fourteen numbers on the hop (`added`, `sharpened`,
`corrected`, `closed`, `restated`, `unseen_refs`, `exceptions`, `truncated`, `groups`,
`unaudienced`, since 3.11.0 `retracted`, `named`, and since [#1095](https://github.com/mmeyerlein/meclaw/issues/1095)
`muted`, `mute_searched` and `unmuted`, which replace `forgotten` and `forget_searched`), and since
[#1423](https://github.com/mmeyerlein/meclaw/issues/1423) two more: `countered` and `stance_sharpened`
(section *Both voices at the close* below). Since [#1664](https://github.com/mmeyerlein/meclaw/issues/1664) one more, `wall_unresolved` (section *The wall reference and the check at the close* below).
`muted` counts the requests the pass muted by the ids the closer named, `mute_searched` the
requests whose searches it sent, `unmuted` the mutes it lifted; each search answers on a `close_report` of its own with `phase: forget`,
the request, the search (`f` facts of other sessions, `s` of this session, `o` of the request's own turn, `e` episodes, `p` facts by provenance) and
`muted` or `mute_unmatched` (they replace `forgotten`, `forget_too_broad` and `forget_unmatched`).
`mute_skipped` lists every request the pass found and did not mute, each `{request, reason}`
(`already_muted`: an earlier run of the session muted it; `taken_up`: the member took the topic up
again later in the same session), and is absent where there is none. A refused op of the upgrade
of an older store (below) never stops the pass: it reports on a `close_report` with
`phase: mute-up`, `mute_up_refused` and `store_error`, and the next pass tries again. **Drain it**: the
writes answer nobody, so without the report a caller cannot tell a pass that ran and changed
nothing from a pass that never ran at all. A pass with no verdict — the call errored, the answer
was not JSON, or the parked verdict was gone — leaves on `reject` with
`hop.reject_reason == 'closer_failed'` and writes nothing.

Nothing here forbids closing one session twice. A second close hands the model the same turns
with the facts of the first already in the record set, so point 4 plus the ingress dedup make it
cheap and harmless rather than duplicating — but it is a whole model call, and no guard exists.
Left unguarded deliberately for this release; if a real topology produces double closes, a
`close:<session_id>` marker in `scratch` is one op.

### What a close pass costs (measured)

**≈ 0.077 EUR per closed session**, on `anthropic/claude-opus-5` with
`provider_extra.reasoning.effort = "medium"` on `./closer`. That is a measurement, not an estimate: three full runs of the
conversation-guide harness on 2026-08-23 (26 turns each, one close each) cost 0.0774 / 0.0768 /
0.0766 EUR for their close call, priced from `scripts/prices-openrouter-2026-08-22.json`. Over
those three runs the close call was **0.2308 EUR of 0.2899 EUR — about 80 % of everything the
colony spent**, front model, tool loop and all. The cost class follows from the shape rather than
from the model: one call per round (almost always one per session), the round whole in the prompt,
a strong model by ruling. Budget one
such call per closed session and size `close_turn_rows` / `close_fact_rows` knowing
that both bound what the prompt pays for.

### The wall reference and the check at the close ([#1664](https://github.com/mmeyerlein/meclaw/issues/1664))

A curator's wall is the source of truth; an episode is its copy. Every episode that came down a
curator's `turn_write` names the row it was copied from in the column `wall_ref`: JSON text
`{curator, seq, hash, nth}` -- the curator's path in the member, the wall's `seq`, the block
`hash` and `nth`. It arrives the way `turn_id` does (the member's edge onto `in_episode`
promotes `hop.wall_ref`), and on that lane an own turn without a whole reference is refused
(`missing_wall_ref`). A turn of the other side of a peer channel and an episode that reaches
`in_episode` on another road (an import's drain, a direct feed) carry `""` and owe none. Facts
carry the reference through their episode; there is no column of their own.

The curator's close batch names the same reference for every episode of the session, in its body
slot `wall_refs` (one `{curator, seq, hash, nth}` per message, `seq`/`nth` as numbers or digit
text). The close pass parks that list in the same store bundle as its window read -- no hop more
than a close without it -- and at the apply holds every episode of the window that filed a
reference and that the close round may see against it, by `(curator, seq, nth)`. The round sees
what the curator's own close read of its wall sees (`covers`: the episode names `*` or holds the
round; a declared empty round sees only `[]` and `["*"]`), so an episode of another room of the
same session, whose row the batch cannot name, is neither marked nor counted. The shipped wiring
closes one round per session (the session keeper seals the generation at a change of round,
GH #940), so there the round sees every episode of the window. An episode held against the list:

- the list does not name the row: the episode is marked `wall_unresolved: "missing"` (another
  curator wrote it, the wall lost it);
- the list names the row under another hash: `wall_unresolved: "hash"`.

Nothing is deleted and nothing else of the row changes; the episode stays readable. Each marked
episode is counted on `hop.wall_unresolved` of the pass's `close_report`, and of the
`closer_failed` reject as well -- the marks need no verdict. A batch without the slot (a
hand-wired close, a caller older than the slot) names nothing, so nothing is checked and the count
is `0`; an episode that filed no reference is never checked. A store from before either column
grows it at boot (`ALTER TABLE`, default `""`); export and import carry both.

The recall hands the reference on with the episode, as a field of the bundle's JSON and never as a
word of its text: `wall_ref` (`{curator, seq, hash, nth}`) on an item of `episodes` at tier 0 and
on an episode candidate at tier 1, so a reader can go back to the row the copy came from. The text
lines stay byte for byte what they were (the curator's `recall_in_wall` reads them as quotes). An
episode without a reference carries no key; a fact carries none of its own. The key counts against
the bundle's token budget like every other key the model reads.

## A correction: one axis, at once ([#1323](https://github.com/mmeyerlein/meclaw/issues/1323))

The close pass waits for the end of a session. A third cell that hears a fact go wrong — the
counselor, reading along — does not have to: `in_correction` runs the close pass one axis wide,
at once (ruling R-39-1, point 2). It uses the close pass's parts and none of its own:
`./close-glue` reads the OPEN statements of the named predicate, keeps those of the named subject
and of the reporter's own round (the equality rule of GH #933), builds prompt block and `shown`
window with the same `open_axes()`, parks the window under the run's key and asks `./closer`
with a prompt of its own. The write goes through the ordinary inline ingress with every guard it
has — `expired_at is_null`, never across sources, the direction check of GH #71 — and the
closure is named `correction:<key>`, so one run reverts with one `where`, like `extract:<batch>`.

The body is ONE text turn whose `text` is a JSON object:

```json
{"subject": "member", "predicate": "lives_in", "quote": "I moved to Berlin last month.",
 "claim": "Berlin", "kind": "fact", "turn": "<episode id>", "ref": "r1", "note": "…"}
```

`subject`, `predicate` and `quote` are required — `quote` is the conversation's own words the
report rests on, and the model decides from it alone. `kind` is `fact` (default) or `topic`; a
topic is checked like a fact on the named axis, the topic table is not touched. `turn` names the
episode a NEW fact hangs on and is required for an `add`; it must exist and belong to the reporter's
round, or the report is refused; a replacement hangs on the turn of the
statement it ends and inherits its event time and its round. `ref` is echoed on the receipt, cut to 64 characters and without `|`.

The model answers `replace` (a statement it was SHOWN), `add` or `refuse`. What leaves is one
`correction_report` with `hop.result`:

| `result` | `reason` | meaning |
|---|---|---|
| `closed` | `replace` | a shown statement is superseded; `hop.replaces` names it |
| `added` | `add` | a new fact is written on the reported turn |
| `sharpened` | `sharpen` | only the `stance`/`via` of a shown statement changed ([#1423](https://github.com/mmeyerlein/meclaw/issues/1423)); `hop.fact_id` names it, `hop.stance` is the new value |
| `refused` | `model_refused` | the model would not follow the report; `hop.why` is its sentence |
| `refused` | `unseen` | the verdict named a statement outside the window; nothing is closed |
| `refused` | `restated` | the claim is already standing on the axis |
| `refused` | `model_failed`, `no_claim`, `no_turn`, `no_stance`, `invalid_report`, `missing_audience`, `report_lost`, `window_lost` | nothing is written (`no_stance`: a `sharpen` without one of the three stances) |

Like `close_report`, the receipt counts what LEFT on the inline ingress, not what landed: the
ingress may still refuse a closure on its direction or its source and says so in `scratch`. A
correction speaks for one axis of a turn, never for the turn, so it takes no turn out of the
extraction queue. The window is bounded by `correction_fact_rows` (default 64) on `./close-glue`.

An answer of the speaking model that withdraws its own earlier turn ([#1524](https://github.com/mmeyerlein/meclaw/issues/1524)) names that turn in the field `withdraws` of its episode, and `./writer` closes the episodes of the withdrawn assistant turn in the same write (`closure_source` `withdrawn:<turn>`), so `./recall` leaves them out like a forgotten turn.

## A conversation, read whole ([#1309](https://github.com/mmeyerlein/meclaw/issues/1309))

Tier 0 reads a session as a budgeted mix of beliefs, preview and at most a dozen episodes without
ids. An evaluation of a conversation and the check of a quote need every turn, in order, with an
id to cite. `./sessions` serves both, without a model, from one store read:

- **`in_query` with `memory_tier: "session"`** answers the asking round (`audience_now`,
  `channel`, as every question) with a `bundle` whose JSON is `{tier: "session", session_id,
  episodes: [{episode_ref, role, speaker?, speaker_name?, text, happened_at, cut?}], truncated,
  withheld}`. No beliefs, no preview. `role` is `person`, `assistant` or `peer`. `hop.max_chars`
  bounds the text (default `session_max_chars`, 24000).
- **`in_conversations`** answers a reader outside the round. The body carries `{reader,
  audience_set, session_id? | channel? + since?, max_chars?}`; the answer leaves on
  `conversations`, one `{session_id, channel, episodes}` per session in order, `hop.reader`
  naming the reader. Only sessions on conversation channels answer: a channel's class is the
  part before its first `:`, and `conversation_channels` (default every class but `role`,
  `ask` and `inner`) decides. A reader never sees role runs, asks or inner turns.

Both doors refuse without a round (`missing_audience`), read a row recorded without
participants for nobody, and count a forgotten or muted turn as `withheld` instead of
showing it. A cut (the character bound or a full store page of `session_page` rows) says
`truncated: true`; an episode that does not fit even first is cut and marked `cut`.

## The audience gate — who may be told what (#244)

Every durable row of this hive says **who was present when it was learned**, and the read path
answers only with rows the current round could have heard. The rule and its vocabulary are the
ones `affinity` already uses (`member:<name>`, `agent:<name>`, `*` for universal); the two halves
of one rule speak one language on purpose.

**One name for the round, one minter for the names inside it** ([#330](https://github.com/mmeyerlein/meclaw/issues/330)).
The round is `audience_set` everywhere -- on the hop, in the context, in the column -- and
no template may ever introduce a second name for it: a second spelling is a second gate
that can stand open while the first one reads shut, which is exactly how `affinity` spent
a release reading a key nobody wrote. The references inside the set are `affinity`'s alone
to mint and map; this hive stores the string it was handed **byte for byte** and never
looks an identity up. A subset test over two vocabularies is not a test, it is a
coincidence -- so translating a connector's own user id into that vocabulary happens once,
on the talky edge (ADR-0002 E8), and nowhere else.

The reasoning behind each decision is recorded on
[GH #244](https://github.com/mmeyerlein/meclaw/issues/244) and, for the topology half — one talky
per channel, generations that end when the participant set changes, and the memory hive belonging
to a member rather than to an agent — on [GH #122](https://github.com/mmeyerlein/meclaw/issues/122).

### The columns

```
episodes      speaker       who spoke, as an identity (`member:alex`), NOT the role
              channel       the room it was said in
              audience_set  JSON list of who was present

facts         channel, audience_set        inherited from their episode
entity_edges  channel, audience_set        inherited from their episode
beliefs       audience_set                 INTERSECTION of their source facts'
skills        audience_set                 INTERSECTION of their source episodes'
entities      — nothing, deliberately
```

`sender` (`user`/`assistant`) stays what it was: a **role**. `speaker` is the **identity**, and
the two answer different questions. Translating a connector's own user id into the participant
vocabulary happens on the edge of the talky, never in here — this hive looks nothing up.

`channel` is stored **explicitly** and never parsed out of the `session_id` prefix. That prefix
is a convention of the `session-keeper`, not a promise to this hive.

`entities` carries no audience because an entity is only ever reached through an edge or a fact,
and both of those are filtered. A row you cannot reach visibly, you do not see.

### The context keys

| Lane | Key | Required | Meaning |
|---|---|---|---|
| `in_episode`, `in_remember` | `audience_set` | **yes** | JSON list of who was present. Missing, empty or not a list → `reject` |
| `in_episode`, `in_remember` | `channel` | **yes** | the room. Missing → `reject` |
| `in_episode` | `speaker` | no | who spoke, on a `user` turn. Absent, the `speaker` column stays **empty** — never the role, which lives in `sender` |
| `in_episode` | `agent_id` | no | which agent answered, on an `assistant` turn. Read instead of `speaker` on that role, so a lane carrying a constant `speaker` does not attribute the agent's answers to a person; absent, it too stays empty rather than reaching for the `speaker` beside it |
| `in_query` | `audience_now` | **yes** | JSON list of who is present right now |
| `in_query` | `channel` | **yes** | where the question is being asked |
| `in_query` | `channel_open_history` | no, default closed | true for `1`/`true`/`yes`/`on`; anything else, absence included, is closed |
| `in_query` | `speaker` | no | who asks, a `member:` of the round, set by the caller's lane. Absent, the asker is the one member of a 1:1 `audience_now`; in a group it is nobody, and an ask of nobody lifts no muted topic |

Sets travel as a **JSON string** (the store column is text); a native list in the context is
accepted too. The stored form is always the string.

`speaker` and `agent_id` are deliberately optional: the audience is the security-bearing field
and the speaker is provenance detail. Refusing a turn because a participant id has not been
mapped to a person yet would make ingress brittle exactly where mapping is hardest — at the
newcomer nobody has named. Better the episode with the right audience and an empty speaker than
no episode.

### Fail-closed, on both sides

A write lane that does not get an audience or a channel **writes nothing at all** and emits one
message on `reject` with `hop.reject_reason` set to `missing_audience` or `missing_channel`. It
does not guess and it does not write silently. The reason is that an untagged row cannot be
tagged later honestly: the audience of a fact is the participant set of the conversation it was
learned in, and once the turn is gone nobody can reconstruct it. Both readings of an untagged
row are wrong — fail-closed makes it a fact nothing may ever use, lenient makes it a fact
anything may use — so the row is refused instead of created.

A read lane without `audience_now` or `channel` is **refused, not filtered**: a recall without an
audience is not a recall with an empty one.

The `reject` lane already exists and `params.required_drains` already makes callers of
`in_remember` and `in_query` subscribe to it. **Drain it on `in_episode` too**, or a refused turn
is an unrouted dead end and nobody learns the memory was not written.

### The rule, in the order it is evaluated

```python
def visible(row_audience_set, row_channel, now_set, now_channel, open_history):
    aud = set(json.loads(row_audience_set or "[]"))
    if not aud:
        return False              # untagged is invisible — FIRST, before everything else
    if "*" in aud:
        return True               # universal
    if now_set <= aud:            # the subset rule, same as affinity/brief
        return True
    if open_history and row_channel and row_channel == now_channel:
        return True               # this room has shown it anyway
    return False
```

The order matters and is normative. If the open-history clause ran first, the one row that got
through would be the row whose provenance we do not have — an open channel says "the room showed
it anyway", but for a row without an audience we do not know **whether** the room showed it. The
clause is a loosening for rows whose provenance we hold, never a rescue for rows whose
provenance is missing.

Two properties worth stating separately:

1. **The open-history clause never crosses a channel boundary.** `row_channel == now_channel` is
   a condition, not a nicety. The dangerous direction — a private two-person channel leaking into
   a group channel — stays closed in every case.
2. **A row without an `audience_set` is invisible**, not visible. The empty set is the empty set:
   no non-empty round is a subset of it.

What that produces:

| Case | said before | present now | result |
|---|---|---|---|
| someone joins | `{A,B}` | `{A,B,C}` | **silence** (`{A,B,C} ⊄ {A,B}`) |
| someone leaves | `{A,B,C}` | `{A,B}` | allowed (`{A,B} ⊆ {A,B,C}`) |
| same circle | `{A,B}` | `{A,B}` | allowed |
| other channel, open history | `{A,B}` in K1 | `{A,B,C}` in K2 | **silence** |
| same channel, open history | `{A,B}` in K1 | `{A,B,C}` in K1 | allowed |
| universal | `{*}` | anyone | allowed |
| untagged | `[]` | anyone | **silence** |

### Derived rows get the INTERSECTION, never the union

This is the part that is easy to get wrong. A belief rests on several facts. It may only be told
to whoever could have heard **every one** of them — the intersection of their audiences. Anything
wider is a laundry: two private facts go in and one shareable claim comes out.

- An **empty intersection is a legitimate result**. The belief is then visible to nobody. It is
  not widened to `["*"]` and not resolved into a union.
- `"*"` in one source is **neutral** — universal cuts nothing away.
- A source that is **missing, or carries no `audience_set`, contributes the empty set**, not
  "don't care". Nothing derived from an invisible fact may be more visible than the fact.

Mechanically: the nightly run reads the audiences of the source facts through the phase pair
`belief-audience` / `belief-audience-park` and parks them as a `scratch` row of kind
`fact_audience`, which meets the verdicts in the apply hop. A cell reads no foreign row — it asks.

A belief carries **no channel**, which means the open-history clause can never rescue one. That
is intentional: a belief is not something a room showed anybody.

`skills.audience_set` exists as a column but nothing populates or reads it yet (skills are spec
phase 5). It is there so a later consumer does not find a table full of untagged rows.

### Provenance is never rewritten

`audience_set` says **who was present**. No code path changes that afterwards — no dream run, no
consolidation, no channel that later opens its history. The policy lives in the rule; the data is
evidence. (The one apparent exception is not one: a belief's audience is recomputed when its
source list changes, because it is a *function of* those sources rather than a record of a turn.)

### When the gate costs certainty, it says so (`supersession_unknown`)

The temporal leg filters **before** it builds a version chain, and that order is deliberate. The
other way round — chain first, filter after — would let the *existence* of an invisible version
show through a validity span: ask often enough and you map out **when** something was said in a
room you were never in. A side channel that compounds with every question.

Filtering first closes that, but it has a price. A claim whose successor is invisible falls back
to the older version and would otherwise be presented as current — and answering wrongly is worse
than answering narrowly. So the surviving candidate carries `supersession_unknown: true`, and
neither the tier-0 bundle nor tier 2 asserts currency for it. The rendered line says
`(currency unknown: cannot vouch that this still holds)`, and the tier-2 prompt is told never to
let such a candidate decide a present-tense question on its own, and to name the uncertainty in
the gap statement it already owes.

**It is a boolean and nothing more.** Not a count, not an instant, not a channel of what was
removed — any of those would put the side channel back, only finer. What the asker learns is not
something about the other room; it is something about this memory's own certainty, and that is
what a memory owes the person asking.

The flag is absent unless true, so a bundle no invisible version touched is byte-identical to
what it was before the gate, and an unaffected candidate costs no token budget.


## Peer and group channels: remembered in full, attributed to the speaker ([#849](https://github.com/mmeyerlein/meclaw/issues/849))

A channel with more than two participants carries turns of `origin: "peer"`: another person's
or another agent's words, framed on the wire and never the member's own. The hive remembers them
as fully as the member's own turns, under two rules the owner set for group channels.

The set. Every episode and every fact of such a turn carries the channel's `audience_set`, the
same as any other row. It may be used only while the current participants are a subset of it, so
a claim made in a group is never told to someone who was not there.

The source. The writer files the turn with `sender: "peer"` and `speaker` = the participant
reference affinity mints (`speaker_ref` on the turn: 8 hex characters, 12 when two participants
of an org would collide on 8). A fact extracted from it carries that reference in
`facts.source`. The member's own side and the agent's own answers leave the column empty. A peer
turn without a reference keeps an empty speaker, never the agent's id, and no fact is minted
from it: an empty source would make a peer's words the member's own.

Which turn a block answers. A sidecar or `remember` block names no episode, so the ingress binds
it to the newest `user` or `peer` episode of the session, as it always did. It reads the recent
episodes of all three roles for that, not one row. When they name a single source (a one-to-one
channel, or a group with one speaker) nothing changes. When the turns the block may be answering
name more than one source, a block whose facts name no source is not filed: the ingress refuses
it with `ambiguous_speaker`. That happens when two participants arrive together, when a peer
speaks next to the member, or when a turn arrives above an assistant episode that may be this
answer's own. A peer turn without a reference refuses the same way, and so does a full page (32
episodes) whose unanswered run reaches its end, one speaker or not: the run may go on below the
page. One limit stays: the bind trusts that the answered turn is stored before the block arrives
(the collector writes a turn before it calls the brain). A block that overtakes a turn still on
its way is bound to the turn before it. The turn keeps its `pending` row, and the close pass,
which names one episode per fact, speaks for it.

When the session holds no turn of a person. Since 3.11.2
([#1042](https://github.com/mmeyerlein/meclaw/issues/1042)) a session page without a single
`user` or `peer` episode is followed by one read of the ROOM. That is the case of a duplex phone
call. Its delegation round comes straight from the channel and carries the call id as
`session_id`, while the person's turns of the same call pass the session-keeper and are written
under its generation, which outlives one call. The block binds only inside the room's OPEN
generation of its own round, the one the keeper would stamp the next turn with. A generation ends
in exactly two ways: a turn of another round seals it, or the room stays silent past the keeper's
idle window (`session-keeper/close` `idle_ms`, two hours). So the room page reaches back no further
than that window (`generation_idle_ms`, the keeper's value, the call's own session left out), the
generation is the one of the room's newest turn of a person, and that turn must be of the block's
round. A newer turn of another round, or a room whose last turn is older than the window, is the
old refusal: the turn the block answers is not written yet, and the turns that are belong to a
generation that ended. Measured on the member that showed the defect: the evening's generation
ended at 21:19, the next one opened at 06:25, and without the bound a block of the morning's
first call bound to a turn nine hours old. The round is never widened: a fact inherits the cast
of the episode it hangs on, so only rows of the block's round are ever bound, and the page reads
metadata, never `content`. A `topic` the block moves is filed under the generation too, where the
generation's close pass reads topics. Every channel whose turns and answers share one session
binds exactly as before, and a close pass never reads the room.

A fact that names its speaker does not wait. The model sees the frame `[peer <ref> · <name>]` on
the first line of every peer turn, and the contract asks it to copy that reference into the fact
as `source`; a fact of the member's own side carries none. The ingress binds a named fact to the
newest turn of exactly that participant among the turns the block may be answering, the same
turns the ambiguity check counts. A name that is not among them drops the fact and receipts it
on `reject` with `unknown_source`; it is never filed under the participant who happened to be
there, or under the member. What the ingress vouches for is that the named participant spoke
among those turns, not that the words were theirs. A frame one participant writes into the text
of their turn is text, and the contract names the mark on the first line for that reason; a
model that copies the quoted reference anyway files the fact under the participant it quotes.
That risk stays with the model. Unnamed facts keep the rule above: one source binds, several
leave them to the close pass, receipted as `ambiguous_speaker` next to what was filed. The turns
a fact was bound to leave `pending`. On a page with one source, so does the answered turn as
soon as anything of the block is filed, an entity alone included; a turn only an unfiled item
may belong to keeps its row. On the road where a block names its own episode (the close pass), a
named source that is not that episode's speaker drops the fact the same way.

What was said stays what was said. A fact with a source is that participant's statement, not a
statement of the person it is about. `subject` stays what the claim is about; the attribution
lives in the column. If `3a47fe3e` says the member agreed to drive, the memory holds
`3a47fe3e says: the member agreed to drive` next to whatever the member said themselves.
Recall renders it exactly so, in the text and as `source` in the JSON. The `roster` legend of
the round turns the reference into a name.

No closure crosses sources. A fact of one source never ends a statement of another, in either
direction. The ingress refuses such a `replaces` and receipts the refusal, the write itself
pins the source in its `where`, the close pass is told the rule, the night's judge sees the
source on every page, and the night's chain arithmetic withdraws any closure that crossed
anyway, including on an axis page too full to derive anything else. The statement identity of the chain includes the source, so two sources saying the same
thing are two statements, never one statement asserted twice.

No closure crosses an audience either (since 3.6.2, [#873](https://github.com/mmeyerlein/meclaw/issues/873)).
Source and audience are two axes: what the member says in a room and what the member says in private share a
source, so the source rule lets the private statement close the room's. The room would then read its fact as
superseded by something it may not see. So the night's `sup-axes` phase reads `audience_set` along and withdraws
a closure unless every participant who could hear the closed fact can also hear its successor: the closed fact's
audience is a subset of the successor's, or the successor carries `*`. A successor heard by more people still
closes the private statement. The same boundary holds for the night's second way to close, the same statement
said again later: the room's words repeated in private leave the room's fact open, and the next assertion the
room can hear closes it. A row written before audiences existed (NULL, blank or empty set) draws no boundary
on either side, deliberately unlike belief derivation ([#244](https://github.com/mmeyerlein/meclaw/issues/244)),
which reads an untagged fact as heard by nobody. The withdrawal works like the one across sources, on a full axis page too: both closure columns
fall back to NULL, the attribution is cleared, the run goes on, and stderr carries one count line,
`dream-glue: N closure(s) across audiences withdrawn` (a closure that crosses sources as well is counted there
only), never a claim or a participant. The judge's payload is unchanged, because the judge decides what is true
and not who may see it.

Beliefs keep the source too. The night derives a belief's source from the facts it rests on, by
code and the way it derives the audience. A belief over facts of more than one source is not
written, and the run receipt lists it under `belief_refusals`. A belief over one participant's
facts carries their reference in `observer`, and recall renders it as `<ref> says: <statement>`.
An episode hit from a peer turn is shown as `peer <ref>`.

The per-turn contract tells a front model the same: a turn marked `[peer <ref> · <name>]` is
recorded as what that participant stated (`inline-contract.md`).

### Every fact names its source ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225))

The `memory` section asks every fact and its topic for `source`: `person`, `peer:<ref>` (the bare
reference above still reads as a peer's) or `agent:<name>` -- `self` for the model's own words,
`cogny` for the reasoning core's advice, `voice` for a delegation, `app:<id>` and `timer:<id>`
for a round an app or a timer started. Before, a round with no person row of its own bound its
facts to the newest person turn, and a quote of the advice or of the model's own promise was
filed as something the person said. `extract-glue` now files each named fact under exactly that
source: `person` on the newest person turn the block may answer, column `source` empty as for
the own side; `peer:<ref>` like the bare reference; `agent:<name>` in column `source` as
`agent:<name>`, on the turn the block answers (else the newest one it may answer), never as the
own side and never as a peer's self-statement (`subject` stays as written). A name nobody answers
to is dropped on `reject` (`unknown_source`) and never moved to another source; a fact without a
`source` takes the old road byte for byte. Recall renders an agent's fact like any statement with
a source, `agent:<name> says: <claim>`. The store schema does not change.

### How firmly the source said it: `stance`, `via`, `answers` ([#1421](https://github.com/mmeyerlein/meclaw/issues/1421))

The memory does not decide what is true. It keeps who said what, how firmly, and what was said
back. `facts` carries three additive columns for that, each `text` with the default `""`, so a
row from before them, an old export and an old seed set all read as they did:

| Column | Values | Meaning |
|---|---|---|
| `stance` | `asserted`, `believed`, `reported`; empty reads as `asserted` | how firmly the SOURCE commits: says it, hopes or believes it, passes on a third party's words |
| `via` | free text, as written | the third party a `reported` fact rests on ("the doctor", "the paper"); only beside `reported` |
| `answers` | a fact id | the statement this fact replies to; only on a fact of `source` `agent:self`, only from the close pass |

`extract-glue` judges the three per fact before it files the block, with one counting receipt
on `reject` per case, never echoing the model's words: a `stance` that is none of the three drops
its fact (`stance_unknown`); a `via` beside any other stance falls away and the fact is filed
(`via_without_reported`); an `answers` in a per-turn block falls away (`answers_not_inline` -- the
front model speaking for its own turn files no reply), and in a close-pass block on any source
but `agent:self` too (`answers_not_self`). A fact naming none of the three takes the old road
byte for byte. `stance` and `via` belong to the statement identity: `claim_hash` takes them in, so
"hopes it is harmless" and "the doctor says it is harmless" are two statements and the dedup
keeps both; `asserted` adds nothing to the hash, so an explicit `asserted` is the same statement
as a fact without a stance. `confidence` stays what it was and is never a truth signal.

A mute reaches the replies: when a forget request mutes a fact (below), every fact whose
`answers` names it is muted in the same emission, with the same mark, next to the beliefs made of
it; a reply written later to a statement the close pass showed muted is born with that mute, and
lifting the mark lifts it on the replies too. The transfer carries the three columns like every
other one (the walk projects whole rows), and a part written before them imports with the
columns empty.

What the model is told ([#1422](https://github.com/mmeyerlein/meclaw/issues/1422)). The `memory`
section carries one paragraph on it, with the case that matters most: "The doctor says it is
harmless" is `reported` via "the doctor", never a fact about the knee; a hope or a guess is
`believed`; everything else is `asserted`. The offered schema declares `stance` (the three values)
and `via`, both optional, so the example every turn copies is unchanged and a missing stance
reads as `asserted`. `answers` is not offered and not mentioned: in the turn `agent:self` is
still only the model's own promise, and a rebuttal of its own is the close pass's to write. The
rules grew from 2,081 to 2,341 characters, under a bound of 2,350.

### How the person is doing: `wellbeing` ([#1456](https://github.com/mmeyerlein/meclaw/issues/1456))

A fact may carry the closed class `wellbeing: true` when it says how the person is doing right
now, in body or mind ("my back twinges a little today" is `has_symptom` with it; "the neighbour
brought me tomatoes" is `visited`, without it). The model sets it at the fact; predicates stay
open keys, so no predicate could stand in for it -- the curator's wellbeing line keyed on
`health`, which no sidecar ever wrote. The offered schema declares it as an optional boolean, so
the example every turn copies is unchanged and a missing class reads as false. `extract-glue`
stages it only as the boolean `true` and interprets nothing: `false`, a word or a number stage
the fact without the key, and no fact is dropped for it. The store keeps no column for it -- the
reader takes the class off the sidecar item itself: since [#1479](https://github.com/mmeyerlein/meclaw/issues/1479)
`assistant/followup`, which asks after the concern once; the curator only carries a class it
is told to keep on the `fact` mark and knows no class by name. The rules grew from 2,341 to 2,598 characters, under a bound
of 2,600.

### Who a fact is about: `subject` ([#1724](https://github.com/mmeyerlein/meclaw/issues/1724))

`subject` is required on every fact, yet the rules never named it and the collector rendered it
out of a schema property without a description, so the example every turn copies showed
`"subject":""`. A model copied the form: Haiku left the subject out of five facts in five, and
`extract-glue` refused each one (`inline_invalid`). The rules now say it in one line -- who or
what the fact is about, by name, on every fact, never empty -- with one example, and the schema
gives `subject` the description `<who or what this fact is about, by name>`, which the example
shows in its place. No model call is added and the ingress is unchanged. The rules grew from
2,598 to 2,724 characters, under a bound of 2,730.

A second measurement on Haiku found the subject on three facts in five and a name on two: one
fact read `"Person"`, and the two about the person themselves (their pills, their grandson) had
none. The rules now show that case -- a fact about your person carries the name the window gives
them -- and say in one line that a subject is never generic, never `"Person"`, `"user"` or
another role word (2,869 characters, under a bound of 2,875). The ingress no longer refuses the
second kind: a fact whose `source` is `person` and whose `subject` is missing, empty or only
blank takes the member who speaks, when the round names exactly one `member:` -- the same
reading recall makes of a turn without its speaker -- and the fact row says so in the new column
`facts.subject_origin` (`speaker_default`; empty on every other row). Since
[#1728](https://github.com/mmeyerlein/meclaw/issues/1728) a fact that names no `source` at all
(missing or empty) may be your person's too and is filled in the same way, and a close-pass
block fills in the one `member:` of the group audience it carries itself (`audience_set` of the
block), never of the round that asked for the close (#933). Such a fact hangs on the turn its
block answered, which no name is checked against, so the apply phase keeps the member only where
that turn is your person's own: on a peer's turn (the episode's source) or the agent's (its
sender) the fact is dropped and receipted as `subject_missing` on `reject`, with a journal line.
In a round or group of several members, in a close-pass block without a group audience and on a
fact that names a peer or an agent nothing is filled in, and the fact is dropped with
`subject_missing` on the receipts below. Any value that is not empty stays as the model wrote it, a name the hive has
never seen included; a generic word is not recognised in code -- the rule line is the only place
that speaks about it.

A block that keeps some of its items no longer loses the others in silence. Every item
`extract-glue` drops is named with its place and the field that failed -- `subject_missing`,
`predicate_missing`, `claim_missing`, `fact_kind_invalid`, `source_not_text`, `stance_unknown`,
`not_an_object`, `entity_invalid`, `edge_invalid` -- in one journal line each
(`extract-glue: inline item dropped: facts[1] claim_missing`). When other items were filed, the
block leaves a receipt on `reject` beside them, `reject_reason: inline_partial`, not terminal like
`quote_missing`: `inline payload: dropped 1 item(s), filed the rest -- facts[1] claim_missing`. A
block that kept nothing is refused as before (`inline_invalid`), and its text now names the same
places and reasons. Neither ever echoes the model's words. The `reject` lane already carried
non-terminal receipts and no consumer branches on the reason, so a new reason value changes
nothing for a drain.

### Both voices at the close: `counter`, a stance `sharpen`, the correction ([#1423](https://github.com/mmeyerlein/meclaw/issues/1423))

The per-turn block files how firmly the person said something; the close pass also keeps what the
companion said back. Its prompt carries a fifth point:

> 5. Keep both voices. A claim the person only hoped, guessed or heard from someone is recorded
> with that `stance`, never as settled. When the assistant disagreed with or qualified such a
> claim, record that reply under `counter`; it never replaces the claim, and the claim never
> absorbs it.

The verdict grows three things. An `add` may name `stance` and `via`; they ride to the ingress,
which judges them like any block (section above). A `sharpen` that names a `stance` changes only
that: `./close-glue` writes one update of `stance` and `via` (kept only beside `reported`) on the
record by its id while it is open -- no replacement, no new claim, nothing closed. A `sharpen`
without a stance is the better-worded replacement it always was. And a new list:

```json
"counter": [{"fact_id": "", "episode_id": "", "claim": "", "why": ""}]
```

Each item becomes one fact through the inline ingress: `source` `agent:self`, `stance`
`asserted`, `answers` = `fact_id`, on the subject and predicate of the record it answers, hung on
the companion's turn. The rails are in the code, whatever the verdict says: `fact_id` is a record
the round was shown and not the agent's own, `episode_id` is a turn of the companion (`sender`
`assistant`) in the same round -- never the person's or a peer's turn, so a person's fact is never
answered out of a person's mouth and a reply is never filed as theirs. A counter ends nothing:
no `replaces`, no `expired_at`. A broken item is dropped alone and counted under `unseen_refs`;
one that restates a standing record under `restated`. `close_report` counts `countered` and
`stance_sharpened`.

The pass also points the closer at the likely places. `reporting_cues` (a param of
`./close-glue`, one list per language) holds the expressions that introduce a source or hedge a
claim ("says", "according to", "I hope"); a shown record whose own turn holds one, as whole
words, is paired with the companion's next turn of the round under `candidates` in the prompt.
That is an order, not a verdict -- the closer reads every turn and decides; a round without a pair
renders the prompt document it always did.

A correction (`in_correction`, section *A correction* above) may name `stance` and `via` beside its
quote ("stored as a fact, but it was a hope"); a value that is none of the three is not carried.
The closer may answer `sharpen` with the `fact_id` of a shown statement and the stance, and the
run writes the same one update of the status -- the receipt is `sharpened`, never a replacement.

### Reading what was said as said ([#1424](https://github.com/mmeyerlein/meclaw/issues/1424))

`recall` renders the stance into the fact's line, out of the phrase table `stance_lang.<lang>`
in the one language `stance_language` names (shipped: `en`; the table carries `en` and `de`):

```text
  user has_mole = the person believes/hopes: harmless   since 2026-11-01
    ↳ you replied on 2026-11-05: a doctor should look at it
  user mole = the person reports that the doctor said: harmless   since 2026-11-02
```

`<who>` is the participant the way a peer's fact has always been named, and the table's `member`
word on a fact of the own side. A `reported` fact without a `via` takes `reported_unnamed`. A
firm statement (`asserted`, or no stance) reads exactly as before while `attribute_asserted` is
off (the shipped value, R-39-2); on, it takes the table's `asserted` phrase. `memory_caveat`
(shipped off) puts one caveat line over the facts. Both switches change the rendering and
nothing else: every read and every store op of a request is the same in both positions.

A reply (`answers`) never stands as a hit of its own -- it would read like a world fact of the
agent's. It is shown only as the indented line under its statement, in the tier-1 bundle and in
the subject answer; a reply whose statement is not in the bundle is left out, and tier 0 shows
none. A reply takes no place of the fusion: every leg drops it before the ranking is cut, and
the tier-1 hydration fetches the open replies of the statements it hydrates in the same bundle,
so a statement brings its reply along whether or not the reply matched the question (the
subject answer shows the replies on the subject's own page). The gate decides as it always
does: a reply the round may not see is not shown, and a reply whose statement the round may
not see has no line to stand under. A reply that is closed or replaced is no longer shown, and
the night reads "open" the same way. A reply is also never a version of the statement it
answers on a shared axis. A `stance_language` without a table, or a table without a phrase a
fact needs, renders that fact as before and says so in one journal line.
The JSON beside the text carries `stance`, `via` and `replies`, each absent unless it holds.

The dialectic prompt carries a mandatory rule in the manner of the said-section caveat: a
candidate that is believed, reported or answered is evidence of what was said, never an answer
to a question about the world. The night does the same for beliefs: its prompt asks the
narrative to say who said it, and a belief resting on such a fact whose text names nobody who
said it -- the `via`, a participant reference, the local part of a `user:` holder, or a name of
`person_names` (shipped empty) -- is not written; it lands in `belief_refusals` next to the
beliefs over mixed sources. The check is on names only, never on wording.

## A peer known by name ([#1039](https://github.com/mmeyerlein/meclaw/issues/1039))

Until 3.11.0 a peer was a reference and nothing else. In a six-month synthetic history 174 of 235
facts from peer turns read "the peer ...", "they ..." or "Peer a8e021ae ...", `subject_aliases` held no
row, and a question that named the person found what others had said about them and never their
own words. Two thirds of the wrong answers came from there.

Since 3.11.0 two ways bind a reference to a name, and both write the same row of
`subject_aliases`: the spelling `peer <ref>` means the name.

- **The channel's display name.** The collector hands a peer turn on with `speaker` (the name the
  channel knows the participant by) beside `speaker_ref`. The writer keeps it on the episode
  (`episodes.speaker_name`) and binds `peer <ref>` to it in the same store bundle.
- **The member naming the peer** ("this is my nephew Rufus"). Only a reader of the whole session
  sees that, so the close pass answers it with `names: [{ref, name, episode_id}]`. The turn has to
  be the member's own, and the reference the speaker of a peer turn of the round. A peer
  introducing themselves binds nothing: the name a peer gives for themselves is their claim, and
  the colony's name for them arrives through the writer. Before it binds, the pass reads the
  `peer <ref>` rows of `subject_aliases`; a name another reference already answers to is not
  handed to a second one (a journal line `name_taken`). Then it re-derives the subject column, so
  facts filed before the name was known answer to it too.
- **The colony's name wins.** The writer's binding is an upsert, so the display name a trusted
  gate or the affinity record gives overrides whatever a close pass bound. The close pass writes
  `if_absent` and never bends a binding that is there. Both use `resolve`, which lands a name that
  is itself an alias on what it means.

The ingress files every fact a peer states about themselves under `peer <ref>`, whatever pronoun the
model wrote (`They`, `I`, `the peer`, the bare reference). A subject that names somebody else stays
as written. The store derives `canonical_subject` from the alias table on every write, so a
self-statement carries the name as its canonical subject. That makes it findable by name in both
places that look for one: the subject query (`in_query {subject}`) and the full text index, which
covers `canonical_subject`.

The reference stays the source. The audience rule, the closure rules and the belief rules read
`source`, and a name is a label, not an identity. Recall renders a bound self-statement as
`Rufus Rietdorf (peer a8e021ae) says: ...` and a peer's episode as
`Rufus Rietdorf (peer a8e021ae)` when the turn carried a display name. An unbound reference, and a
peer's statement about somebody else, keep the bare reference; the round's `roster` legend still
names it.

## Forgetting on request: the topic is muted ([#1039](https://github.com/mmeyerlein/meclaw/issues/1039), [#1095](https://github.com/mmeyerlein/meclaw/issues/1095))

"Forget that" used to be stored as a turn and not acted on: the secret's fact stayed open and both
episodes kept reaching the bundle. Since 3.11.0 the close pass answers such a turn with
`forget: [{episode_id, words, fact_ids}]`. Since [#1095](https://github.com/mmeyerlein/meclaw/issues/1095)
the request **mutes** the topic instead of closing it: a member who says "forget what I told you
about X" wants X not brought up again unasked, and still answered when they ask for it themselves.
Deleting is not this feature.

- Only the person asks, never a peer or the agent. The cited turn has to be the member's own,
  and its own text has to carry a forget cue ("forget", "don't remember", "delete" and their kin).
  The cues, the filler words, the forms of an ask and the narrative frames are language data beside
  the cell, one file per language (`close-glue/lang/en.json`, `close-glue/lang/de.json`), carried
  into `params.forget_lang`; every language is tried, and without the block nothing is muted. The closer reads
  a peer's turns too, so its verdict alone proves nothing; a request without the cue is counted
  as unseen.
- The pass mutes the facts it names and searches for the rest: at least two distinct words of three
  letters or more that are not filler (one where the sentence says the thing was told), matched in
  a fact's `claim` (never its subject, so a name alone reaches nobody's every fact) or an episode's
  `content`, only open facts, and nothing from after the request turn (a fact by its `valid_from`,
  an episode by its `happened_at`). The search reaches every row the person asking was present
  for (`covers` names the speaker alone): the rooms of the round and the speaker's own 1:1 rooms
  too, so "forget X" said in the group keeps X aside when the member talks alone with the agent
  ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)). The rows of the other members' rooms
  stay theirs; a turn without a speaker of the round falls back to the round. It is not bounded: a mute hides nothing from a
  question and one turn lifts it, so "forget everything about the doctor" mutes every row that
  names the doctor (the 64-row `forget_too_broad` cut of the closing semantics is gone).
- The mute is four columns on `episodes`, `facts` and `beliefs`: `muted_at` (when the member asked),
  `mute_source` (`forget_request:<turn id>@<speaker>`, the one who asked: the request's speaker
  where its round has one, else the one member of a 1:1 request; a group request without a
  speaker names nobody and is written `forget_request:<turn id>`), `mute_words` (the words of the thing) and
  `unmuted_at`. `closed_at`, `expired_at` and `closure_source` are never touched, and nothing is
  deleted: the rows stay, so the log stays the audit.
- Recall raises no muted row unasked, on the gate every leg already passes (`visible_row`): the
  tier-0 bundle, built per turn without a question, never shows one, and an ask shows one only
  where its words carry every word of the row's `mute_words`, or, where the asker's own words are
  a question (a `?`, or a sentence that opens with a word of the language's `question_words`, so a
  transcript without punctuation still asks), all of them but one and at least one -- the member's "how much does my
  neighbour still owe me?" about "money neighbour owes", "what did the doctor say?" about a
  two-word topic with the doctor in it, or the model's `memory_recall` naming the thing. A
  statement that names part of a topic raises nothing. The mode is the asker's words, not a knob,
  so no caller can forget to set it. A mute without words (none is written since kfm M1c) answers
  every ask that has words and still stays out of the tier-0 bundle: muted, never unanswerable.
  A word counts in another inflection too: two words are one where they share a prefix of
  max(4, the shorter word less two) letters, a word of five letters or fewer all of it but its
  last, never fewer than three ("owes" / "owe" / "owed", "neighbour" / "neighbours",
  "repaid" / "repaying"; "own" is no "owe"). Only the asker's own words count: the bracket the curator's push puts in front of them
  (`[topic: ...; mentioned: ...; refers to: ...]`) is its guess at the conversation, not a
  question, so an open topic that happens to name the thing raises nothing. A subject question
  (`in_query` with `subject`) answers a muted fact only where the subject itself names the thing.
- The member lifts a mute by taking the topic up again: a turn of their own after the request,
  not itself asking to forget, that carries every word of `mute_words` (inflected as above) sets `unmuted_at` on every
  row of that request in the next close pass (`unmuted` on the report), even where the closer
  fails: the lift needs no verdict, so a pass that ends in `closer_failed` still carries `unmuted`
  ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225)). Recall reads the same rule
  (`takes_up`, the same bytes as the close pass), so the member who takes the topic up sees it at
  once in the same session; other sessions see it after the close. Only the member who asked
  lifts: the speaker the mark names (`@<speaker>`); another member of the round naming the topic
  lifts nothing, in the group or anywhere the mute reached. A turn, an ask or a request without a
  speaker is the one member of its `audience_set` where that is a 1:1 (recall reads the ask's
  `speaker` context key and its `audience_now`); in a group it is nobody, and nobody lifts and is
  lifted: a turn or an ask of nobody takes nothing up, and a request of nobody stays muted.
  A mark without a speaker (written before the speaker rode on it, or a group request of nobody)
  takes who said the request turn it names where that turn is among the session's turns.
  Where it is not (a request of an earlier session) and a turn names the topic, the lift reads that
  one request turn (`speaker`, `audience_set`), once, and the same rule applies: only the one who
  asked lifts, in the group and in any 1:1. The close pass rewrites such a mark into its new form
  on every table it reached (`forget_request:<turn id>@<who asked>`, or `forget_request:<turn id>@`
  for a request of nobody, which stays muted), so it is read once; recall only reads. A read that fails or finds no turn leaves the
  mark muted and says so (`lift_unread` = the store's `error_code` or `request_not_found`: on the
  tier-0 answer, in the tier-1 cut note, and on a `close_report` of phase `mute-up`, which names
  the request turns in `lift_unread_requests`).
  How far the lift reads is bounded: recall reads the newest `lift_turns` turns of the
  session and `lift_marks` live mutes (both 512, close-glue's `close_turn_rows`), and a page that
  comes back full is said (`lift_cut` on the tier-0 answer, `complete_reason` on tier 1), never
  silent. Tier 0 reads the session once: its episode leg is made as deep as the lift needs.
  The words are compared first; the grammar below runs only on a turn that names the topic.
  The agent naming it, a peer, a turn before the request or a part of the words lift nothing. Neither does a turn that
  keeps the topic aside ("don't bring up the money my neighbour owes me again", the language's
  `keeps_muted`; where the grammar reads such a sentence it is a request of its own) or a yes to
  the other side's question which topic was meant (a turn opening with the language's `affirms`
  right after a question). Mute and turn times are compared as times (UTC), never as strings. A request the member takes up again later in its own session is not
  muted at all, and a request already muted is not honoured twice (the pass reads the live mutes
  before it meets, `mutes` among its parked sets, and the session's own turns carry their mark).
  Both reads run on an index (`episodes(mute_source)`, `episodes(closure_source)`; the store
  creates a declared index on boot, on an existing store too).
- A fact the closer sharpens or corrects keeps the mute of the fact it replaces: the window the
  pass hands the ingress (`shown`) says which statement is muted, and the replacement takes the
  mute over.

Since 3.13.0 ([#1074](https://github.com/mmeyerlein/meclaw/issues/1074)) the pass can honour the
request even when the closer leaves it out: the member's own sentence is the request, and its
words narrow the search exactly like a closer's `words`. This fallback is the switch
`forget_fallback`; since the mute semantics it ships on (a blanked line, null or a typo keep it on),
and `false` honours only a request the closer cites, still checked against the turn's own text. Since kfm M1c it
honours only the verbs of the language's `fallback_verbs` (forget, and "don't bring up / mention ... again"): "delete
the reminder for the dentist" speaks to an appointment, so delete and erase mute only where the closer cites the
turn. Only an ask counts, a sentence that
starts with the verb or puts "please", "can you" or "I want you to" before it and names a thing,
or one of the everyday forms of the language's `asks` ("Please don't talk about X anymore",
"Stop bringing up X", or in German "X, no more talking please" and "Can you forget the thing with X?");
"I always forget my keys" states something and "forget it" names nothing, so neither mutes a row.
The facts of a muted episode go with it through their provenance (`episode_id`), and a fact
is searched in the window of its `valid_from`, so a fact said before the request is reached even
when it was recorded after it.

Since 3.13.1 a correction never mutes its new value. In "forget what I said, the appointment is on
Wednesday" the clause after the request is what the member says now: the thing ends
before it, the object search needs every one of its words, and on such a continuation the object
search and the request's own episode are left out. That holds for a request the closer quotes,
too. "Forget that about my son" is a narrative frame like "what I told you": the search is for
"son". The episode search reaches the member's own side of the conversation (`sender` is not a
peer), so the agent's turn that repeated the secret goes with it and another member's turn stays.

A belief made of a muted fact is muted with it: the close pass mutes every belief whose
`source_fact_ids` holds a fact it mutes, and the night gives a belief it derives from a muted fact
that fact's mute (`active` untouched either way).

A store written by a closing release still holds requests as closures (`closure_source`
`forget_request:<turn>`, `closed_at` on the episodes, `expired_at` on the facts). Every close pass
converts the requests of one page of such episodes into mutes on all three tables (the closure
undone, the words taken from the request turn, or, where that turn is not on the page, the words
its closed turns share), so the upgrade needs no step of its own; until a
row is converted recall keeps it hidden as before. A request that closed facts but no episode keeps
its closure.

The same release gives the pass a `retract` verb: `retract: [{fact_id, episode_id, why}]` ends a
record its own speaker took back with nothing in its place (`closure_source` `close:<session>:retract`).
Before it, the only way to end a record was `correct`, which needs a replacement claim, so a claim
taken back stayed open.

Why the pass corrected nothing in 75 days: it is shown only the records of the session it closes.
A correction in a later session of something said in an earlier one is the night's job (the
supersession phases), and a peer's correction never ends another speaker's statement (the source
rule above). With the name binding the person's own, newer statement now reaches the bundle next
to the rumour.

## An affect mark on an episode ([#936](https://github.com/mmeyerlein/meclaw/issues/936))

`episodes.affect` holds one mark of how a turn read -- `{valence: -1..1, arousal: 0..1, confidence: 0..1,
source, at}` as JSON text, `NULL` = unknown -- written through the `in_affect` lane by a recognizer elsewhere in
the colony (this hive recognizes nothing). The body addresses the episode by `episode_id` or by `session_id` +
`turn_id` (the incoming turn, never the agent's answer); the round is `audience_now`, and the mark is written only
on an episode that round may read, so unknown and unreadable both answer `affect_ack` with `error_code:
not_visible`, and no answer carries the episode text; the last write wins. `in_query` hands each candidate's
source-episode mark back (`affect`, null = unknown or an episode the round may not read, one more call in the hydration bundle and no extra store
message) and takes an optional `hop.affect_filter` (`valence_max`, `valence_min`, `arousal_min`, `min_confidence`)
that is applied after the audience gate and drops candidates without a mark, beliefs included; the mark is never a ranking signal.

## What the window holds is not recalled again ([#1662](https://github.com/mmeyerlein/meclaw/issues/1662))

The curator's ask may name `hop.recall_held_since`: the time of the oldest raw turn of the asking session in the window
it built last. The door promotes it to `context.recall_held_since`, and `recall` reads the session's own turns (the read
a lift needs anyway) to find every episode of that session at or after it, in the episodes' own time (`happened_at`,
`recorded_at` where there is none). Those episodes, and every fact drawn from one of them (`episode_id`), are dropped by
the gate on every leg, before rank, budget and count. The keyword, temporal, self and foresight legs ask the store so
that the held turns take no place on its page either: one page for every other session and one for this session
before that time (a fact, whose time is when it was written, also one for this session from then on, sorted out by its
episode), put together again in the leg's own order and cut to its limit, so a full page is still full after the drop
and the seats go to the next candidates. The semantic leg cannot leave them off the store's page (an embedding row names
no session), so it asks deeper instead: twice as deep as it votes, and four rows more for every held turn (its episode and
the facts drawn from it), dropped before the cut to its page. Older turns of the
same session stay recallable: what fell out of the window may come back. Another session is untouched, an asker that
serves someone else (`outside`, `objects`, a resident) is never filtered, and the lift of a muted topic still reads the
whole session. Without the key the answer is the old one, byte for byte. The curator's own `recall_in_wall` check stays
as a second layer.

## Aliases from another part of the colony ([#948](https://github.com/mmeyerlein/meclaw/issues/948))

A hive that keeps rows about things names the spellings a thing is talked about under and the id it carries there:
`in_alias {aliases: [{alias, canonical}], force?}` (1..32 entries, `canonical` an id `<prefix>-<rest>` from
`[a-z0-9_-]`, at most 64 characters; `hop.alias_tag` is echoed). Each spelling becomes a row of `subject_aliases`,
keyed in the store's normal form, and one `canonicalize` of the subject column follows -- so the facts said under
that spelling, before the binding and after it, carry the id as `canonical_subject`, and none is rewritten. A
spelling that already means another id is refused with `alias_taken` unless `force` is true; the answer `alias_ack
{done, refused}` never names the previous id, because a target may be a subject the night derived from conversations,
and the alias table has no audience to ask. Without `force` the write is an `insert` on the table's key, closed by a
`select` in the same store bundle, so two requests in flight for one spelling never both bind. The nightly identity
round still writes its own aliases unchecked (`set_alias` is an upsert). The same hive then asks `in_query` with
`subject` (and `limit` 1..20) in the body: the newest facts of that canonical subject, not expired, not replaced,
under the asking round (`audience_now` required; a round declared `[]` reads only what was released to `*`), answered
as one `bundle` that names the `subject`.

## The entity graph has a producer ([#1057](https://github.com/mmeyerlein/meclaw/issues/1057))

`entities` and `entity_edges` are what the graph leg of recall walks, and since the batched extractor went (#298)
nothing wrote either table: a hive grown since then walked an empty graph on every question. Measured on a
six-month synthetic history, 877 facts and 26 subject aliases stood beside 0 entities and 0 edges, and half of the
two-hop questions were answered wrong because the second hop never reached the bundle. **Since 3.13.0** the new
cell `./entity-glue` writes both tables, deterministically and without a model call, in two ticks:

- **After every fact write** (`entity-new`): `./extract-glue` hands the ids it just wrote on route `entity`, and the
  cell works on those facts only. A subject that is no entity yet is counted; an entity is never counted again and
  a hub's facts are never read. Every edge the new facts evidence is read by its deterministic id and written only
  when it gains evidence. The tick only adds, and it never reopens an edge or an entity the night closed.
  A tick ends in a message either way: its writes (`ent-written`) or, when it has nothing to write, one store
  bundle `ent-idle` (a read of the night's marker row by its key), and the cell parks on the store's answer.
  A reader of the rows waits on that answer in the message log instead of a window
  ([#1214](https://github.com/mmeyerlein/meclaw/issues/1214)).
- **At the end of every dream run** (`entity-night`): `./dream-glue` hands the run's window end on route `entity`,
  and the cell takes the delta since the run before (`consolidation_log`): facts recorded since, facts closed since
  (a forget, a retraction), entities a new `subject_aliases` row joined (the absorbed one keeps its row and gets
  `merged_into`), and the facts that mention an entity born since. Each of those facts is derived again and its
  evidence brought to exactly that; what lost its evidence is closed with `valid_until`, never deleted. Since 3.13.1 the
  window goes a page at a time (the backfill's fact page, 200 facts in id order, after a cursor in the step state), and each
  page is written before the next is read; evidence is a set of fact ids, so the pages end where one derivation of
  the whole window ends. The facts closed since are read from the start of the window before (one window of
  overlap: a tick that wrote between the night's read and its write puts no forgotten fact back for good); a hive
  whose runs were all `skipped` starts the window at the newest run of any status. A store refusal ends the hop
  with a journal line (`store_error`) instead of reading as an empty answer, and a mention search of a newborn
  entity that comes back full (`newborn_hits`) is said in the journal. So a night
  after a day of ticks leaves the rows a night alone leaves, and a night run twice over one window writes nothing
  the second time. A hive whose graph was never backfilled (an upgrade) is filled by a backfill instead, subjects and
  then facts a page at a time. A marker row in `scratch` (`entity-glue:graph`, without `created_at`, so the sweep
  leaves it) says whether that backfill is done -- not the presence of entities, which a tick before the first
  night already writes -- and a backfill longer than one night pauses before its step limit, keeps its mode and
  cursor in the marker and goes on the next night. A backfill that runs again over a graph whose hubs are settled (an interrupted one
  leaves an entity `pending`, and the next night starts it over) takes each edge's kind from its target's
  `kind`, so it keeps every `co-hub` and writes no edge the graph already holds.

Both edges into `./entity-glue` restore the TTL (a **door**, `docs/meclaw-overview.md` § Edge model, GH #929): a
tick is at most four store bundles (plus the `ent-idle` bundle of a tick without a write) and routes nothing back
to its sender, but it starts at the tail of the chain
that wrote the facts. Behind a close pass that tail sat at 47 of 48 routing decisions, and the job took it to 50
(`gh933_the_close_pass_never_crosses_a_round`, check (f)). The night writes in bundles of at most 500 ops, and
every write and every backfill page is a step of its own over the counted **round** edge
`./entity-glue -> ./entity-glue` (`hop.ent_step` < 1024), which restores the budget the step's store bundles
spend. Measured on a synthetic 10k facts and 500 entities, the first cut put 15 306 ops into one night bundle
against a 15 s cell timeout and read 2 032 facts on a single tick.

What the derivation reads, and what it writes:

- **An entity** is a subject with at least `min_facts` facts from at least `min_episodes` episodes (both `2`), or a
  speaker reference (`peer <ref>`). Its `subject_key` is the subject's normal form after `subject_aliases`, its
  `canonical_name` the most frequent spelling. Spellings resolve **only** through `subject_aliases`: two unlinked
  spellings stay two entities until an alias row links them, and nothing merges on similarity. A subject that
  joins names (`and`, `und`, `or`, `oder`, `&`, a comma) is never an entity, however many facts it has: its
  spelling would be the longest match over both names and hide them.
- **A mention** is one of an entity's spellings -- its key and the alias rows that resolve to it, nothing else --
  as whole words in a claim. The longest spelling wins, so "Mahler" inside "Moritz Mahler" (a subject or an alias
  of its own) is no mention of Mahler; a subject that joins names ("Frieda Quastberg and Greta Grimmbach", a comma,
  "&") is no name and hides none of them. A name written with a capital counts only with its capital, so "a rose"
  is no mention of Rose. A retracted fact or one a closing release forgot (`closure_source`
  `close:<session>:retract` or `forget_request:...`) is no evidence; a superseded or a muted one still is.
- **An edge** joins two entities one fact names together -- its subject, the entities its claim mentions, its
  speaker; for a subject that joins names, the entities that subject spells, matched like a mention -- one row per direction and per channel and audience, which it inherits from the evidencing facts.
  `relation` is the newest such claim (`relation_at` keeps its instant), `weight` the count, `evidence` the fact
  ids.
- **A hub** is an entity with more than `hub_degree` (`12`) distinct neighbours -- the member, whom every question
  touches. It gets `kind` `hub`, and every edge into it `edge_kind` `co-hub`.

The graph leg of recall reads the produced graph in three new ways. Its **anchors** are the word runs of the
question and of the keyword hits' claims (two and three words) as well as the single tokens and the hits' subjects,
because a person is a name of two or more words and a single query token never matched one. A run is only a key to
look up: which run is a name is what the extraction model named and the store holds, never a capital and never a word
list (GH #1663); an anchor still matches exactly, on the `canonical_name` or on the `subject_key`. The cut keeps the
question's words and the hits' subjects; the runs of the hits' claims are keys the join looks up uncut (at most one
keyword page of claims), so a name in a later hit's claim is not cut by the alphabet; at most 32 start, the names the
question spells first. The walk **never
enters a hub** and never starts at one or at a closed entity, because a hub anchor is true of every question, and
a path counts only when **every edge on it** passed the audience gate, not only the last one. And it **ranks**: a
node where several anchors meet, or that is an anchor itself, goes first, then the relations the question shares,
and inside a node at most `tier1_graph_node_facts` (`3`) facts enter the leg, ranked by their source first (a
first-hand fact before hearsay), then by the word stems they share with the question (names, `peer` and `now` are
no question words), then by a value the best of them states (its own words past its subject and predicate), then
newest first. Where a first-hand fact answers, hearsay gets no seat; for a question about
now, a replaced value of the same axis gets none; a node the question does not name gets seats only when its edge
brings a question word -- so a node with fifteen facts cannot take every seat. That rule needs a node the question
names: a walk whose anchors the question does not name ranks its nodes' facts without it. A fact without
`valid_from` counts as of unknown age, never as the oldest. A path's episode, too, needs a word of the question in
its edge's relation, and it stands behind the facts. A full node page (`tier1_graph_node_page`, `40`) is reported as
`capped_at`, and since 3.13.1 so is a walk that reached more nodes than get a page of their own (`tier1_graph_fact_pages`, `16`).
The entity join looks up at most `tier1_graph_anchors` (`96` at factor 1) name anchors and the walk starts at most at
`tier1_graph_start` (`32` at factor 1) entities, the ones the question names first. Since 3.13.4 (GH #1098) both grow with
the asker's window like `tier1_leg_limit`, the starts never past `tier1_graph_nodes` // (`tier1_graph_depth` + 1) -- the
starts one walk page can leave --, and a cut there is said in the journal and in the bundle's `complete_reason`
(`the entity join looked up 96 of 120 name anchors`, `the graph walk started at 32 of 40 anchor entities`).

New in the store: `entities.subject_key`, `entities.valid_until`, `entities.merged_into`, `entities.valid_from`
(the instant the subject met the rule), `entity_edges.relation`, `entity_edges.relation_at`,
`entity_edges.evidence`, unique indexes on both ids and indexes on `entities.subject_key` and the edge endpoints.
Pinned in
`crates/meclaw-cells/tests/misc_1/gh1057_entities_come_from_the_facts.rs`.

## Recurring questions become prewarm candidates ([#1249](https://github.com/mmeyerlein/meclaw/issues/1249))

Once per dream run, when the night has booked its receipt in `consolidation_log` (phase `closed`),
`./dream-glue` sends `recur` to `./recur` — the same receipt that starts the entity night. The pass has no
clock of its own: a day nobody wrote arms no night, and a night arms one pass. The edge restores the TTL (a
**door**, GH #929): the pass starts at the tail of the night's chain and routes nothing back into it.

`./recur` reads this hive's store and nothing else: the member's own turns (`episodes` with `sender` `user`,
neither muted nor forgotten) of the `window_days` before the night by `happened_at`, and their vectors
(`embeddings` with `owner_table` `episodes` and `status` `ready`, of the generation most of them belong to).
Both reads take the newest rows first, so a full page leaves out the oldest turns of the window.
The grouping costs no model call. A turn joins the group whose first turn is nearest and was asked in the
same audience, if the cosine of the two embeddings reaches `cosine_min`. That is the float cosine; the store
keeps the vectors as sign bits, and two sign vectors of embeddings at angle θ differ in θ/π of their bits on
average, so the pass compares `1 - 2 · hamming / bits` against `1 - 2 · acos(cosine_min) / π` (0.82 → 0.61).
A group is a routine when it came back on at least `min_days` distinct local days at one time of day: every
occurrence within `tolerance_min` of the routine's time, read in the time zone `tz`. Its time profile becomes
an RFC 5545 rule, `FREQ=WEEKLY;BYDAY=MO,WE;BYHOUR=7;BYMINUTE=30`, or `FREQ=DAILY;…` when every weekday is in it.

The routines go to `./dreamer` in one call (route `recur-ask`, at most `max_routines`). It names for each a
`topic`, the `query` to fetch ahead, the `tool` whose fresh result answers it (or `none`), `lead_min` and
`ttl_min`. How long a fetched answer stays fresh is the dreamer's call per routine: `ttl_min` has no
default, and a candidate without it, or with `tool: none`, is not sent. Episodes keep no tool calls, so
`tool` is the dreamer's reading of the question, not a replay of a call. The routines and the answer wait in
`scratch` (kinds `recur-routines` and `recur-answer`, swept like every lane's rows).

What is left leaves the hive on `recurring`, one message per audience set:

```json
{"candidates": [{"topic": "weather", "query": "weather in Berlin today", "tool": "weather",
                 "triggers": ["weather today?"], "rrule": "FREQ=WEEKLY;BYDAY=MO,WE;BYHOUR=7;BYMINUTE=30",
                 "tz": "Europe/Berlin", "lead_min": 15, "ttl_min": 60,
                 "evidence": {"episode_ids": ["…"], "days": 4, "window_days": 14}}],
 "audience_set": ["member:m"]}
```

Any app may subscribe with `hop.route == 'recurring'` on an edge from the hive path. Nobody answers the lane,
and it is no required drain.

## Taking a memory out, putting it into another (#243)

Until 2.2.0 there was no way to get the content a hive had accumulated *out* of it, and no way
to put such content *into* another one. The only substrate-native content path was the JSONL
seeder, and that is **birth-only**: `seed_cell_db_if_present` runs during staging, and a
`cell.db` that already exists means an inert seed. So a memory could be born with content and
never receive any afterwards — every migration, every backup, every "run the benchmark against
the same remembered state" was a hand-built `sqlite3` pipeline reaching around the very
boundary [#132](https://github.com/mmeyerlein/meclaw/issues/132) and
[#160](https://github.com/mmeyerlein/meclaw/issues/160) exist to keep closed.

Two lanes close it. `in_export` writes the content out, `in_import` takes it back into a
**running** hive.

### The substrate does the transfer; this hive names the walk

Read this section as *what `memory-hive` does*, and read it knowing that since
[#261](https://github.com/mmeyerlein/meclaw/issues/261) it does almost nothing. Every store in
the library has the same need — `affinity`'s curated record, `canvy`'s layout, the firewall's
rules, a collector's window — so the answer belongs one level down, and that is where it now is:
the substrate answers a `transfer` body slot for every cell that has a `cell.db`, above the cell
type and before `handle()` runs ([#253](https://github.com/mmeyerlein/meclaw/issues/253), and
since [#555](https://github.com/mmeyerlein/meclaw/issues/555) it writes and reads DIRECTORIES).

`memory-hive@4.1.1` therefore carries a **walk** and nothing else. Two messages, one each way:

```json
{"operation": "export", "to": "<dir>/memory-hive", "tables": [ …the sixteen… ]}
{"operation": "import", "from": "<dir>/memory-hive", "tables": [ …the sixteen… ],
 "keys": {"episodes": ["id"], "predicate_cardinality": ["canonical_predicate"], …}}
```

Everything else the porter used to carry is gone, and each of the four was a second mechanism
beside the substrate's, doing the same job less well:

| what the porter carried until 3.2.0 | what the slot does instead |
|---|---|
| a hand-maintained Python `SCHEMA` mirror, policed by a drift test (#243) | `export` reports the schema from the database itself |
| a four-round-trip `scratch` probe to establish idempotence | one message, one transaction over the whole document |
| a provenance name-list, checked by name | structural: column-set equality in both directions, or the part is refused |
| per-row inserts that could fail halfway into `import_write_failed` | a table applies whole or is refused whole |
| a document format, a part sequence and a `final` marker of its own | `seed/<table>.jsonl` plus `export_final.json`, written last by one rename |

What stays is what nobody else can know: the ORDER of the walk, the KEYS that say what makes a
row the same row, and the three machine tables that are deliberately not memory. Plus the one
repair the walk owes at the end — `canonicalize`, once per identity dimension.

**The proof this was allowed to happen.** #261 named its own precondition: a full round trip over
a **real, grown** hive, exported to a directory and imported into an empty one, compared row for
row across all sixteen tables with `audience_set`, `channel` and `speaker` compared as data and
not as presence. It was run before the porter was touched.
`crates/meclaw-cells/tests/misc_2/gh261_a_grown_memory_walks_the_slot.rs` is the public form of it: it
grows its own hive through this hive's own lanes and measures the same equality.

Two substrate properties this path had to work **around** before, and both are gone:

1. **The FTS index cannot be maintained from outside the cell.** `episodes` and `facts` carry
   FTS5 indexes built with `meclaw_stem_v1`, a tokenizer that lives in the Rust store cell, and
   their triggers are `AFTER INSERT/UPDATE/DELETE ON <table>` — not column-scoped. Any write
   from a plain `sqlite3` client fires a trigger that cannot resolve its tokenizer and fails;
   the 0.16.0 audience backfill ([#244](https://github.com/mmeyerlein/meclaw/issues/244)) had to
   detach and reattach those triggers inside one transaction to get a backfill through. **The
   slot simply does not have the problem**: it runs on the cell's OWN connection, so the
   triggers fire where the tokenizer is registered and an imported row is searchable the moment
   it lands.
2. **`params.schema` cannot express a key.** It still cannot, and that is exactly why the walk
   carries `keys`: the six store-owned identity tables have a `PRIMARY KEY` the store creates
   itself, the ten content tables have none, and no amount of reading the database tells the
   substrate what makes two rows of `episodes` the same episode. The order of the walk and the
   identity of its rows are the same kind of knowledge, and they travel the same way — as
   arguments of the one call.

### The seeder is an import — what this does that it cannot

Fair question, and the short answer ("birth-only") is not the useful one. The mechanism:

`seed_cell_db_if_present` runs during **staging**, and only when the `cell.db` was freshly
created. An existing database opens as `Resumed` and the seed is **inert** — not merged, not
appended, not diffed; it is not read. There is no message, no operation and no flag that makes a
running cell load one, and there is no second staging for a cell that already exists. So:

| | JSONL seeder | `in_import` |
|---|---|---|
| target | a hive that does not exist yet | a **running** hive |
| a table that already has rows | seed is not read at all | inserts what is missing, skips what is there |
| repeat application | there is no second application | same state, every time |
| keys | table built from the header line: `CREATE TABLE IF NOT EXISTS "<t>" (<col> <type>)` — **no key**, and the store asserts the real one at its first wake (#255) | the walk names the key per table, and the substrate merges on it |
| FTS | rebuilt after the load (`INSERT INTO <idx>(<idx>) VALUES ('rebuild')`) | maintained by the triggers, per row |
| failure mode | a stale header stops the **boot** | a broken file stops the **whole document**, on the reject lane, with nothing written |

The two are complements, not competitors: the seeder births, the lane transfers. The files are
the same files, which is what makes that true.

### The three import decisions

They are the substrate's, and they are stated here because a transfer of a MEMORY is where they
are felt (`docs/cell-types.md` § Content transfer carries the reasoning):

- **Collision on an existing key: the target wins, always.** An import never updates and never
  overwrites. Provenance is never rewritten (ADR-0002 E12) — a row the target already decided,
  including its participant set, is not something a document from elsewhere may replace. The
  operation is therefore a **merge**, and "which of the two is right" stays a question for the
  nightly identity round, which is where every other identity question in this hive lives.
- **Additive, never replacing.** No delete, no update, no truncate-and-load. A replacing import
  is a different operation and would need the no-delete policy's blessing before it could exist.
- **Whole or nothing, per document.** Every `seed/<table>.jsonl` of the directory is parsed
  before the first row of the first one is written, and every table of the call is then applied
  inside ONE transaction. So a document that is refused anywhere writes nothing at all — not
  even the tables ahead of the refusal, and that holds for a broken file (caught in the parse)
  as well as for a table whose columns no longer agree with this store (caught while the rows
  are applied). That property is the whole reason the walk travels in one message: sixteen
  calls are sixteen transactions, and ten of them would have committed before the eleventh
  said no.

### The document is a directory

```
<fence>/<dir>/memory-hive/seed/
    predicate_aliases.jsonl   subject_aliases.jsonl   claim_aliases.jsonl
    …                         episodes.jsonl          facts.jsonl
    consolidation_log.jsonl
    export_final.json
```

Each `<table>.jsonl` is line 1 `{"schema": {"id": "text", …}}` and one row per line after it —
which **is** a `seed/<table>.jsonl` the birth path reads without knowing this lane exists. That
is what makes "export the old hive, birth a new one from it" a mechanical operation instead of a
script that has to understand the memory.

`export_final.json` is the completeness marker, written **last** and by one `rename(2)`: a
reader that watches it never meets a directory that is still filling. A directory without it is
not a document, and `export_done` is only said when it stands.

A table the source remembered nothing in is a file with its schema line and no rows. There is no
`absent` any more and there does not need to be one: the export writes every table it was asked
for, so a missing file is a broken document rather than an empty table, and it is refused as
such.

### What travels, and what deliberately does not

Sixteen tables, in this order — and the order is load-bearing on the way in:

```
predicate_aliases  subject_aliases  claim_aliases
predicate_rejected_pairs  subject_rejected_pairs  claim_rejected_pairs
predicate_cardinality
entities  episodes  topics  facts  entity_edges  beliefs  skills  embeddings
consolidation_log
```

The six store-owned identity tables come first so that by the time a `facts` row is inserted,
the alias tables its canonical columns derive from are already there. `topics` holds what a
stretch of conversation was about — one row per thread, with the episode it opened on, the
episode it closed on and an empty `closed_at` while it is still open — and travels after
`episodes` because that is what its two episode references point at.

Two exclusions, each a decision:

- **`pending_extraction`, `recall_scratch`, `scratch`** are lane state, not memory. Carrying
  them over would restart another hive's half-finished extraction runs in a colony that never
  had them.
- **`emb_models`** is the *receiving* hive's configuration — which generation is live, behind
  which endpoint. Two rows with `active = 1` is a recall that picks its embedding generation at
  random, and rotating the model is an operator job this template deliberately does not do.

`facts.canonical_subject` / `_predicate` / `_claim` travel and are written **as they stand**
since 3.3.0. They used to be stripped and re-derived; the substrate writes values as they
arrive, and the walk closes with one `canonicalize` per dimension against the alias tables that
travelled with them — the same result, reached by repair rather than by omission, and one less
place where this hive could decide something it was only supposed to transfer.

### The audience on the way through

This is the part that had to be got right, because a transfer is exactly where a participant set
can quietly fall off a row (#244, ADR-0002 E12). Since 3.3.0 it is answered **structurally**
rather than by a list of column names:

- **On the way out**, the export projects every column of every table. A column nobody selects
  is a column that never leaves the store, and "every" is the only list that cannot go stale.
- **On the way in**, the declared schema of a part and the target table must agree as a SET, in
  **both** directions. A part that lost a column dropped it in transit; a part that carries one
  the target does not have comes from a newer source, where growing a schema is a template
  change rather than something an import may do silently. Either way the whole DOCUMENT is
  refused with nothing written — the tables ahead of the refused one are rolled back with it —
  and it comes back as `hop.reject_reason = "import_failed"` with
  `hop.store_error = "import_schema_drift"`. A name list would have covered the columns somebody
  wrote down; this covers every column of every table.
- **An audience that is present but empty stays empty.** Empty means invisible (contract ruling
  R2, evaluated first), which is the honest fate of a row from before the gate. Inventing one
  would *be* the laundering.
- **Nothing is recomputed.** A belief's `audience_set` is the intersection its dream run
  decided; the import copies it byte for byte and never intersects again. `speaker` is copied
  as it stands and never falls back to the role.

The fail-closed direction is *loss in transit*, not *absence at the source*. A hive full of
pre-gate untagged rows can still be moved; those rows arrive untagged and stay invisible.

### Idempotency, and the keys of the walk

`params.schema` declares column names and types and **no keys**, so a repeated insert of the
same `episodes` row would simply duplicate it. The walk therefore says what a row IS:

`key` per table is `id`, except the three alias families (`alias`), the three refusal families
(`left_value`, `right_value`), `predicate_cardinality` (`canonical_predicate`) and
`consolidation_log` (`run_id`).

The substrate probes each key before it inserts and skips a row the target already carries, in
the same transaction that applies the table. **The same directory applied twice leaves the same
state** — which is what makes it a backup and a merge rather than only a birth seed, and it is
the receipt that says so: the second run answers `hop.rows_written = 0`.

After the last table the porter emits one `canonicalize` per identity dimension, so a document
whose aliases and facts disagree still lands on the identities the source decided.
`rows_affected` counts the identities that moved — zero on a target that already agreed.

### What a migration looks like end to end

```bash
# 1. declare the fence on BOTH stores -- params.transfer.base_path, absolute --
#    and drain `export_done`, `dump` and `reject` off both hives (one mutation)
#    { "from": "./memory", "to": "./transfer-drain", "condition": "hop.route == 'export_done'" }
# 2. send one message to the SOURCE hive path with hop.route == 'in_export'
#    (hop.export_to names the run's directory; without it the hive's own name)
# 3. the STORE writes <fence>/<dir>/memory-hive/seed/<table>.jsonl itself, one per
#    table of the walk, and seed/export_final.json last. `export_done` says where.
#
# 4a. INTO A FRESH HIVE AT BIRTH: the files ARE the seed set. Copy the directory
#     under <template>/store/seed/ and instantiate -- there is nothing to convert,
#     which is the whole of #555. `examples/memory-import/build_import.py` writes
#     that manifest for you.
#
# 4b. INTO A RUNNING HIVE: ONE message at the target hive's `in_import`, with
#     hop.import_from naming the same run directory. Nothing in the body.
#     The whole document is applied or none of it is.
#
# 5. the acceptance test: put the same question to both hives with the same
#    audience_now and channel. Same bundle, or the transfer was wrong.
```

**Where the export lands.** The shipped fence is the relative `export`, a directory of this
hive (GH #1234): what lands under it is a member's WHOLE MEMORY — every episode, every fact,
every claim this hive holds — and it stays inside the hive that holds it, never in a directory
the machine shares. An absolute path via `override_params` on `"memory-hive/store"` still works;
collect the holders' directories into one place before `build_import.py`.

Nothing in that sequence touches a `cell.db`. There is no `sqlite3`, no trigger surgery, no
schema header to lift by hand: the FTS indexes of `episodes` and `facts` are maintained by
`AFTER INSERT` triggers whose tokenizer lives in the store cell, so a row that arrives through
this lane is searchable the moment it lands — which is the exact obstacle
the 0.16.0 audience backfill ([#244](https://github.com/mmeyerlein/meclaw/issues/244)) had to detach and reattach triggers around.

### The import at birth, and a retraction (#255, #467)

**Retraction.** Until 3.3.0 three sentences above said the birth seeder cannot
carry the store-keyed identity families, and gave the reason: a seed header
carries column names and a coarse type and no key, so the seeder builds
`claim_aliases` and its five siblings **without** one, and
`apply_canonical_ddl`'s `IF NOT EXISTS` then finds the keyless table and leaves
it — which does not duplicate an upsert, it makes it FAIL. All three are gone
from the text above with the porter that motivated them; the retraction stays,
because a promise is retired in writing rather than rewritten away.

The mechanism they describe was real and is fixed.
[#255](https://github.com/mmeyerlein/meclaw/issues/255) made the store **assert**
the key at its first wake instead of assuming it: a store-owned table found
standing without its primary key is rebuilt with it, every row carried over,
duplicates collapsed onto the key, and a column the old table had and the
declared shape has not is carried over too. So a seeded alias table keeps its
upsert property, and the exception in 4b is retired. What stays true of those
sentences is everything else: a seed header still cannot express a key, and it is
the store that repairs the consequence rather than the seeder that avoids it.

**What that buys.** The WHOLE document is a birth seed — all sixteen tables, the
identity families included. Since #555 there is nothing to write at all: the
directory the export produced IS `<template>/store/seed/`, file for file, and
instantiating from it is the complete import at birth without a message.

**The one thing it still cannot be.** The seed is read when the `cell.db` is
created and is inert for ever after. A hive that is already running is `in_import`
territory and nothing else, which is why the two lanes are complements rather
than a choice: **the seeder births, the lane transfers.**

**Where the tree does it.** A member reaches this hive through a `ref`, and a
reference carries no files, so the seed set cannot be handed to it directly. The
reference has to be written out into a derived template that is registered and
instantiated in one diff — [`examples/memory-import/`](../../examples/memory-import/)
is that recipe end to end, and
`crates/meclaw-cells/tests/misc_4/gh467_a_member_is_born_with_its_history.rs` drives it
against a colony that never saw the memory written.

### Limits, stated so nobody meets them as a surprise

- **A file is a whole table.** There is no paging: a truncated file would lie about being a
  table. Since #555 that costs nothing in message size — a table leaves as bytes on disk rather
  than as a message — but the store still reads it into memory in one go, on both sides.
- **Embeddings transfer, but only usefully within one generation, and the failure is SILENT.**
  `embeddings` rows carry their `model_id`, and `emb_models` deliberately does not travel — it
  is the receiving hive's own configuration. So a document that arrives in a colony whose
  ACTIVE embedding generation is a different one brings vectors nothing will ever read: the
  semantic leg queries the active generation only, the imported facts are **not** re-queued for
  embedding, and nothing anywhere says so — the recall simply runs on three legs for that
  material and looks like a recall that found less. Nobody is told, because from the inside a
  vector for a generation nobody asks about is indistinguishable from no vector at all. Check
  `emb_models` on BOTH sides before a transfer; re-embedding is an operator job and this
  template deliberately does not do it. Same-generation transfer — the common case, same
  template and same embedding model — is exact and saves the model bill entirely.
- **An import is confirmed by asking the hive.** The receipt on `dump` says how many rows the
  whole document added; a refusal arrives on `reject` as `import_failed` with the substrate's
  own code on `hop.store_error`. Re-applying the whole directory is the repair, and it is safe
  by construction.
- **Two hives merged this way keep both sets of rows.** Nothing dedupes across identities — two
  hives that learned the same thing from different turns hold two facts about it afterwards, and
  it is the nightly identity round that decides whether they are one. That is the same division
  of labour as everywhere else here: the store never merges on similarity, the judge decides.

## The model door, and what each cell needs ([#858](https://github.com/mmeyerlein/meclaw/issues/858))

**A model package reaches a model cell of this hive through `in_model` and nothing else.** The
seal that keeps every cell out of reach (`hive_port_boundary`) keeps the colony's model registry
out too, and until 3.6.0 that was complete: `llm-registry` could resolve a package for `judge` and
had no edge to send it along. Since 3.6.0 the hive has four door edges on one lane, one per llm
cell, each reading the cell path the registry addresses the push by:

```json
{"from": ".", "to": "./judge",
 "condition": "has(hop.route) && hop.route == 'in_model' && (!has(hop.subscriber) || hop.subscriber.endsWith('/judge'))"}
```

The guard is permissive, the form of GH #478: a message with no `hop.subscriber` at all would
reach all four cells. The registry never sends one; what the form buys is that the substrate's
lane check, which probes a door with the lane alone, sees one for `in_model`.

The body is a params-only message -- `{"system": {}, "params": {"model": ..., "$reset": [...]}}`
-- which the `llm` cell merges into its live params, persists in its own `cell.db` and answers
with nothing (`docs/cell-types.md` § `llm`). No other door of this hive takes the lane, so a push
addressed to `closer` moves `closer` and nothing beside it. What arrives on any other lane cannot
change a model: the cell takes package keys from a params-only message only (GH #853).

**Each of the four cells says what it needs, in prose.** `params.requirement` is an immutable
param of the `llm` cell since 0.46.0: two to four sentences on the role, the latency, the context,
the depth of reasoning and the price the cell can bear, and never a model name. The registry
translates it against its catalogue once per change of the need or the catalogue and keeps the
result; without a registry the param is inert and the cell runs its start value.

| cell | what it states it needs, in short |
|---|---|
| `closer` | careful reasoning over a whole transcript, strict structured output; once per session, nobody waits -- quality before speed or price |
| `dialectic` | faithful weighing of a few candidates, a short structured answer; a conversation waits -- seconds, moderate price |
| `dreamer` | precise summarising of structured input; once a night -- may be slow |
| `judge` | the most careful judgement available, strict output; once a night -- speed and price matter little |

**In a colony with a registry, a member's memory is a subscriber from the day it is grown.** The
builder's `grow_level member` renders, beside the member, one push edge per cell from the
registry's scope onto this hive's path, and one announcement edge that turns the member's
mutation receipt into a `model_subscribe` naming the four cells, the token each is born on
(`${MODEL_CLOSER:-}`, `${MODEL_DIALECTIC:-}`, `${MODEL_DREAMER:-}`, and `MODEL_JUDGE` with its
default) and the need each states (`templates/builder/README.md` § The model registry's road).
The tokens are bound once, when the growth is applied: after an edit of the `.env` the cells boot
on the new value while the registry keeps the old `start_model` until the member is grown again.
Whether an operator's `subscribe` outlasts that depends on the bound value: the member's
announcement edge carries it and fires on every mutation receipt, and an announcement moves a
start value only when it states one. `MODEL_JUDGE` has a default, so the next receipt anywhere in
the colony states the old value again; `MODEL_CLOSER`, `MODEL_DIALECTIC` and `MODEL_DREAMER` are
bound as `${VAR:-}` and, left unset at growth, announce an empty start value -- then the operator's
`subscribe` outlasts every receipt. Set at growth, they behave like `MODEL_JUDGE`.
The `.env` keys below stay what they are: the start value every cell is born on and falls back to.

**The four cells now follow the registry before their start value.** A grown member's memory
runs what the registry resolves for its need, and the `.env` value is what it falls back to.
The registry pushes the `base_url` of the catalogue row it chose, and an `llm` cell takes a
run-time `base_url` only when it is its own start endpoint or its origin is in
`params.base_url_allow` -- the shipped cells have no list, and every shipped catalogue row names
the hosted provider the default `MEMORY_LLM_BASE_URL` names. Whoever points `MEMORY_LLM_BASE_URL`
at an endpoint of their own keeps each cell there with `pinned: 1` (`subscribe`, which holds the
start value against every change not addressed at the cell), with a `target` replacement onto a
catalogue row of that endpoint (`model_upsert` first), or by unsetting
`recipes.model_registry_scope` on the shell's builder ref -- a setting of the whole colony: no
member or assistant grown afterwards subscribes. Otherwise the cell refuses the push (`invalid_input`, answered as
an error on the cell's own exit) and keeps what it runs. Since 3.6.1 the refusal goes back to the registry (below), and `show` names
the refused model beside `refused` -- why -- until the next push or a `reset`.

**A refused push goes back** (since 3.6.1, [#863](https://github.com/mmeyerlein/meclaw/issues/863)). A push one of the four llm cells refuses -- a `base_url` outside its
`base_url_allow`, a timeout its backstop does not clear -- is no verdict, and before 3.6.1 the four cells' out-edges carried no condition, so it reached the glue or `./recall` as one. The refusal of a push
addressed to the cell itself carries two header keys of its own, `hop.refused_subscriber` (the
cell's path) and `hop.refused_model` (the model the push named); every other out-edge of the
cell excludes it, and one way back per cell leaves the hive with it as `model_refused`:

```json
{"from": "./closer", "to": ".", "condition": "has(hop.refused_subscriber)",
 "modifier": {"set_hop": {"route": "'model_refused'"}}}
{"from": "./dialectic", "to": ".", "condition": "has(hop.refused_subscriber)",
 "modifier": {"set_hop": {"route": "'model_refused'"}}}
{"from": "./dreamer", "to": ".", "condition": "has(hop.refused_subscriber)",
 "modifier": {"set_hop": {"route": "'model_refused'"}}}
{"from": "./judge", "to": ".", "condition": "has(hop.refused_subscriber)",
 "modifier": {"set_hop": {"route": "'model_refused'"}}}
```

Each way back also clears the interior context keys every exit of this hive clears.

In `meclaw-os` the builder draws the way back beside the push edge (`grow_level`, one edge from
this hive to the container, one for all four cells), and the shell carries it on to its registry's `in_refused`
lane, where `show` names the refusal until the next push or a `reset`
(`templates/llm-registry/README.md` § A refused push). Without that edge the refusal dead-letters
`no_route`, loudly. A refusal of anything else -- an operator's push without an address, a push
addressed to another cell -- keeps the shape it had and the edge it always took: the forward that
caused the second is the defect.

Since 3.6.3 ([#890](https://github.com/mmeyerlein/meclaw/issues/890)) `./closer`, `./dialectic`, `./dreamer` and `./judge` declare
every hop key the `llm` cell writes into an answer, the cache keys among them; nothing else moved.

## Variables and params

**Since 3.2.0 every behaviour knob of this hive is a `param` of the cell that reads it**
([#138](https://github.com/mmeyerlein/meclaw/issues/138), ruling R-0904-6). Forty-nine
`${MEMORY_*}` substitutions became forty-nine params, defaults bit-identical, and the environment
route is gone rather than deprecated -- a `.env` line for one of the retired names is read by
nothing at all. The `collector`'s own migration
([#136](https://github.com/mmeyerlein/meclaw/issues/136)) is the pattern: the value lives under `params.<knob>`, is declared in `contract.settings.<knob>`, and the
script reads it off the stdin document the substrate hands it, with the same number as its own
fallback literal. A test pins the three copies against each other
(`crates/meclaw-cells/tests/misc_2/gh138_memory_hive_params.rs`).

It is worth more than tidiness. An `override_params` entry may only name a key the addressed cell
carries under `params` ([#294](https://github.com/mmeyerlein/meclaw/issues/294)), so before the
migration none of these could be tuned per instance at all: they were colony-wide or they were
nothing, and two members of one colony shared one memory configuration. Now a mutation retunes ONE
member's recall and leaves the other alone:

```json
{"add_nodes": [{"name": "alex", "template": "member@3.0.1",
                "override_params": {"memory-hive/recall": {"tier1_topk": 40,
                                                           "sem_max_distance": 0.35}}}]}
```

**A standing instance keeps the names it was born with.** Instantiation copied the subtree, so a
running colony is pinned to the bytes it was built from -- a bump here never reaches it, its
directory is still called `cron` if that is what it was called, and its cells still read the
`${MEMORY_*}` lines its own `.env` carries. Upgrading is an explicit act: instantiate the new
version beside the old one and move the edges. That is the reason the copy exists
(`templates/README.md` § *Versioning*, `docs/meclaw-overview.md` § *No-Delete-Policy*).

### What stays in `.env`: the provider lane

Endpoints and model ids do not move. The provider key is no `.env` line any more (#801): each
model cell names a grant (`credential_grant_id`, set by whoever grows the hive) and the key lives in
the vault -- deposit it with `meclaw --vault-add cred:openrouter` (stdin); the vault has to be
unlockable (`access/vault` `key_source` systemd-cred for a unit, plainfile for a local run).
Everything below carries a `:-default` **except** the three `MODEL_*` slots the hive buys inference
on -- `MODEL_CLOSER`, `MODEL_DREAMER`, `MODEL_DIALECTIC`. Those three must come from `.env` (see the negative fixture
`memory_hive_env_missing`). A model name has no defensible default: picking one silently is how a
memory lane ends up on a weak model without anybody deciding it (see the recommendation below).

`MODEL_JUDGE` is the deliberate exception (0.2.0 P5). It carries a **top-tier placeholder**
default, because the failure mode is the other way round there: an unset variable would make the
nightly canonicalisation round fail silently, every night, and nobody would notice a merge that
did not happen. The default is not a recommendation to leave it alone -- set it explicitly at
rollout, and set it to the strongest model you have (see below).

| Variable | Default | Effect |
|---|---|---|
| *(none)* | — | no key is read from the environment (#801). `closer`, `dreamer`, `judge`, `dialectic` and `embed` ship `credential_grant_id: ""`; the builder recipe names one grant per cell when it grows the member with a `credential` wish (`grant:<cred>@<subject>/memory-hive-<cell>`, edges to the member's `./access`). The llm cells open the sealed key in RAM; `./embed` gets it per run as the environment entry `MECLAW_CREDENTIAL` (`params.credential_env`, GH #1060). Without a grant every cell calls its provider anonymously |
| `MODEL_CLOSER` | — (required) | close-pass model (GH #300, ruling Q9 of 2026-08-21). **Put the strongest model you have here.** It is the one call that sees a whole session at once and it is the only party that can supply the replacement window, so a quiet fallback to a cheap model would not just measure less, it would revoke the ruling. Deliberately without a default for exactly that reason |
| `MODEL_DREAMER` | — (required) | consolidation model (change narrative) |
| `MODEL_DIALECTIC` | — (required) | tier-2 answer model (the dialectic with its mandatory gap statement) |
| `MODEL_JUDGE` | `anthropic/claude-opus-5.5` | identity judgement of the nightly canonicalisation round — **the strongest model of the hive belongs here** |
| `MEMORY_LLM_BASE_URL` | `https://openrouter.ai/api/v1` | OpenAI-compatible endpoint of every llm cell |
| `MEMORY_EMBED_ENDPOINT` | `https://openrouter.ai/api/v1/embeddings` | OpenAI-compatible embeddings endpoint |
| `MEMORY_EMBED_MODEL` | `google/gemini-embedding-2` | the embedding model. Must match the `model_id` in `store/seed/emb_models.jsonl` |
| `MEMORY_EMBED_DIM` | `1024` | requested `dimensions`; must match `emb_models.dim` (1024 bits → 128 packed bytes) |
| `OPENROUTER_HTTP_REFERER` / `OPENROUTER_X_TITLE` | `https://meclaw.ai` / `MeClaw` | OpenRouter app attribution headers: the default of `http_referer` / `x_title` in the params of every llm cell and, since GH #1315, of `./embed` (a set or the builder names the instance's app there) |

**Why the three embedding lines stayed together, and why they stayed in `.env`.**
`MEMORY_EMBED_MODEL`, `MEMORY_EMBED_DIM` and the shipped `store/seed/emb_models.jsonl` are ONE
statement written in three places, and only two of them can move. The seed file is **not**
variable-substituted -- it is a birth document the store reads verbatim -- so the model id and the
dimension in it are literals by construction, and a `dim` that disagrees with the requested
`dimensions` does not raise: it empties the semantic leg silently, which is the failure this
coupling exists to prevent (`gh204_the_shipped_embedding_generation_agrees` pins the three against
each other). Moving the model onto `params` while its dimension and its seed row stayed behind
would have split a statement that has to be changed in one move, so the ruling keeps all three on
the same surface. `MEMORY_EMBED_MODEL` and `MEMORY_EMBED_ENDPOINT` are
provider lane by class anyway; `MEMORY_EMBED_DIM` is the one that was a judgement, and it is named
one by one in the gate's allowlist (`scripts/check_tree_rules.py` § R6) rather than swept in by a
category.

### The params of `./recall`

Thirty-one of the forty-nine. Every one is read off the stdin document with the literal below as
its own fallback. A knob left **absent or null** is *not configured* and falls back to that
literal, never a crash. A knob left **blank** splits by kind, because the two kinds want opposite
things: a NUMBER knob (`_int`/`_float` in the script) falls back too — there is no number in a
blank string — while a STRING knob (`_str`) keeps the empty string as a VALUE. That is not an
oversight, it is how `self_legacy_subject` below is switched off, and there is no other way to
say "no legacy subject at all".

| param | default | effect |
|---|---|---|
| `tier0_max_episodes` | `null` | Item cap of the bundle's episode leg. Since 3.13.4 (GH #1098) it grows with the asker's window by the factor of the tier-0 budget (12 at factor 1); a number overrides the package |
| `tier0_max_beliefs` | `null` | Item cap of the bundle's belief leg, and the `limit` of the belief select behind it; grows like `tier0_max_episodes` (20 at factor 1) |
| `tier0_max_foresight` | `null` | Item cap of the bundle's foresight leg (facts that are about a future the memory has been told about); grows like `tier0_max_episodes` (10 at factor 1) |
| `tier0_tokens` | `null` (window; `1200` at factor 1) | Token budget of the tier-0 bundle. Since 3.13.2 (GH #1085) it grows with the asker's window by the factor the tier-1 bundle grows by; a request that names no window sizes it by `input_soft_fallback`; a number overrides both |
| `tier1_leg_limit` | `null` (package; `20` without) | Per-leg candidate cap of the tier-1 fan |
| `tier1_axis_limit` | `200` | Page bound of the AXIS reads — the hydration's chain select (`t1-hyd-axis`) **and** the window leg's generous pre-filter share it. Too small truncates a chain, and a candidate whose chain was cut is delivered **without its predecessors** — `history: []` on the record in `recall_diagnostic`, no `previously` key in the payload — rather than with a guessed chain |
| `tier1_graph_depth` | `2` | `max_depth` of the graph leg's `traverse` (store cap: 5) |
| `tier1_graph_nodes` | `200` | `max_nodes` of the graph leg's `traverse` — the fan-out kill switch, so one hub entity cannot turn a recall into a walk of the whole graph |
| `tier1_graph_fact_nodes` | `64` | How many distinct walked nodes go into the join's `in` filter (GH #520). The walk is already ranked when the cut is taken, so what falls off is the tail of the walk, never its front |
| `tier1_graph_node_facts` | `3` | GH #1057: at most this many facts of one walked node enter the graph leg, ranked by source (first-hand before hearsay), then by the word stems they share with the question, then newest first; hearsay gets no seat where a first-hand fact answers, and for a question about now a replaced value of the same axis gets none -- a node with fifteen facts cannot take every seat of the leg |
| `tier1_graph_fact_pages` | `16` | GH #1057: the walked nodes (in walk rank, at most `tier1_graph_fact_nodes`) that get a fact page of their own; a walk that reached more reports `capped_at` with this number |
| `tier1_graph_node_page` | `40` | GH #1057: the size of one walked node's fact page, newest first (at most `tier1_graph_fact_limit`); `rank_node_facts` chooses from it, and a full page reports `capped_at` with this number |
| `tier1_graph_anchors` | `null` | GH #1057: the name anchors (question names first, then the names of the best keyword rows) the entity join looks up; since 3.13.4 (GH #1098) grown like `tier1_leg_limit` (96 at factor 1), a cut is said in the journal and the bundle |
| `tier1_graph_start` | `null` | GH #1057: the anchor entities the graph walk starts at, the ones the question names first; since 3.13.4 (GH #1098) grown like `tier1_leg_limit` (32 at factor 1), never past `tier1_graph_nodes` // (`tier1_graph_depth` + 1), a cut is said in the journal and the bundle |
| `tier1_graph_fact_limit` | `100` | Page bound of the join's `select facts` (GH #520). Generous on purpose: one popular subject carries a long version chain, and the leg's own `tier1_leg_limit` is the cut that decides what votes. A full page marks the leg **capped**, exactly as a full traverse page does |
| `tier1_self_limit` | `null` (package; `20` without) | Page bound of the **self** leg (GH #536): how many of the asker's own facts it NOMINATES, newest first. Generous, because a member's dossier is a small bounded set (21 live rows on the hive this was measured on) and the leg has no query signal to rank by: what it cannot rank it must not cut early. Since GH #1040 it grows with the package like every other leg: the question now ranks the page, but only the rows the page holds |
| `tier1_self_budget` | `0` | Since GH #1040 `0`: no seat is reserved — the self leg ranks its rows by the question, a matching row competes in the fused order and one that matches nothing fills only places no ranked element wanted; a number above 0 is the old reserved floor. With a number above 0 (the pre-#1040 floor): how many of them may occupy a **bundle slot** while query-driven hits are waiting (GH #536). A different question from the one above: the leg nominates, the composition seats. Without it the dossier ate the fact half of every bundle — two different questions, one identical `FACTS` section. Leftover slots still fall back to the dossier, so it is a ceiling against competition and never a cut. Since 3.4.1 the budget counts **axes**, not rows ([#691](https://github.com/mmeyerlein/meclaw/issues/691)): the rows of one `(subject, predicate)` take one seat before any axis takes a second, and a multi axis (`has_child`) enumerates and is never folded |
| `self_legacy_subject` | `"user"` | The pre-canonicalisation spelling of *the member whose hive this is* (GH #536). The extraction lane writes a PERSON NAME into `facts.subject` today; everything written before it did carries the literal `user` — 23 of 29 self facts on the measured hive — and those rows are about the asker exactly as the new ones are. A **migration artefact**, named as one: the empty string switches it off for a hive that never had them. Since GH #1040 its rows are ranked by the question like every dossier row: one the question does not match fills only places no ranked element wanted, so the spelling displaces nothing; switch it off only after the subjects were rewritten on the transfer lane |
| `tier1_topk` | `null` (package; `20` without) | How many fused candidates survive the RRF cut into the tier-1 bundle |
| `sem_max_distance` | `0.5` | Relevance floor of the **semantic** leg (#297), as a fraction of the embedding's BIT WIDTH: a hit at or beyond `0.5 × dim` differing bits is where a random binary vector sits, so at the default the cut removes coin flips and cannot cost a genuine hit. `similar` RANKS and never filters — without this every one of its `tier1_leg_limit` rows votes in the fusion as loudly as a real hit. A missing, zero or non-numeric `dim` means no scale, and without a scale there is no cut |
| `kw_min_score_ratio` | `0.1` | Relevance floor of the **keyword** leg (#297), as a fraction of that page's OWN best bm25 rank — so the fact search and the episode search are never measured against each other's scale. bm25 is smaller-is-better, so the floor is `best × ratio` and a row survives at or below it. `0` switches the cut off (the ablation knob), and a page whose best rank is not negative carries no usable signal, so it is left uncut |
| `bundle_episode_budget` | `null` (package; `6` without) | The episode share of the fusion cut (P15 O-7): episodes take at most this many of the `TOPK` slots and keep that many against any fact wall. Whichever side cannot fill its share lets the other backfill, so the bundle is never shorter than a plain prefix would be |
| `tier1_tokens` | `null` (package; `bundle_share` of `input_soft_fallback` without) | Token budget of the tier-1 bundle; candidates are taken in fused order until the next one does not fit. It measures the **payload** candidate — what travels to the model — never the record in `recall_diagnostic`: the trace pays no prompt budget, so costing it would spend the whole #296 saving on refilling the budget instead of shipping a smaller bundle. `tier1_topk` stays the count cap |
| `bundle_share` | `0.05` | GH #1040: the share of the asker's usable window (its model package's `input_soft` -- the catalog row, cut by the curator to the model's own window alone since GH #1085; context `recall_input_soft` from the curator's ask) the tier-1 bundle takes, never under 2000 tokens. Every knob shown as `null` (package) grows by the same factor — the three query limits by at most twice. An item (a claim, an episode's content, a supersession marker) has no length of its own since 3.13.2 (GH #1085; `tier0_episode_chars` and `tier1_item_chars`, both 400, are gone): only the bundle counts, an item that does not fit it even alone is cut to what is left with the mark `...[cut: <shown> of <total> chars shown; budget of the window]`, and a tier-0 list the budget ended is named (`...[dropped: <n> <list> over the bundle budget of <tokens> tokens]`). Context `input_soft` is read first, `recall_input_soft` is its alias. luna (`input_soft` 250k, its catalog row for every role since GH #1085): 12.5k tokens, 125 items, 125 per leg, 38 episodes, queries 400/500/48 — the low end of the 5-10 % of the usable window KD2 proposed. Without a package the count and query limits keep their old values and the two bundles take their share of `input_soft_fallback`; a number set on a knob overrides the package for that knob |
| `input_soft_fallback` | `17500` | GH #1085 (R-IG-1): the window in tokens of an asker no request names one for -- a tool caller without a curator, a peer, a harness. Such an asker has no born model this hive knows, so it is the one documented window, 17500 tokens, the same in every core cell (GH #1532, OR-IG-9): without a catalog row an overflow at the system gate is worse than a window too small; each use writes `no catalog row for <model>` on stderr. The tier-1 bundle takes `bundle_share` of it, never less than the old 2000 tokens, and the tier-0 bundle grows by the same factor; at 17500 the share is under 2000, so both keep their old size. The count limits and the query guard keep their old values, because they select and the curator mirrors the guard. `0`: no window, the bundles keep their old size |
| `rrf_k` | `60` | RRF constant |
| `rrf_w_keyword` | `1.0` | Fusion weight of the keyword (FTS) leg |
| `rrf_w_semantic` | `1.0` | Fusion weight of the semantic (embedding) leg |
| `rrf_w_graph` | `1.0` | Fusion weight of the graph (traverse) leg |
| `rrf_w_temporal` | `1.0` | Weight of the temporal leg **in window mode only** (P15 O-4) |
| `rrf_w_self` | `1.0` | Weight of the **self** leg (GH #536). Its rank list is recency, not relevance — it is the one leg the query does not shape — so a hit two query-driven legs agree on outranks it through the agreement factor rather than through a special case. `0` leaves the leg as discovery only, which is the ablation the eval prices |
| `rrf_w_temporal_point` | `0.0` | Weight of the temporal leg in **point** mode. Measured, not chosen: 50 identical LongMemEval extractions, paired — `0.0` gives R@1 **84.0 vs 74.0** and R@5 **98.0 vs 96.0**, flips **11:1** (sign test p=0.0063), and across 100 runs (2×50) the leg never carried a hit **alone**. Set it to `1.0` to restore the pre-O-4 fusion |
| `rrf_agreement` | `0.5` | Strength of the agreement factor in the fusion (#297): a candidate two VOTING legs found is multiplied once, three legs twice. `0` restores the plain rank sum |
| `flat_ratio` | `0` | The shape of the fused scores ([#1441](https://github.com/mmeyerlein/meclaw/issues/1441)): above 0, a tier-1 recall whose best fused score over the median of the first TOPK is at or below this number answers with an empty bundle (`answers` `"none"`, `recall_empty` `"1"`) and `recall_diagnostic.flat` true. Fewer than two candidates are never flat. `0` = off, the bundle of before |
| `query_safe_chars` | `null` (package; `200` without) | A query at or below this length reaches the legs untouched. Above it the hygiene guard runs (GH #88) |
| `query_max_chars` | `null` (package; `250` without) | Hard clamp of the hygiene guard: whatever survived the question / tail-sentence steps is cut to its last this many characters, so the cost of a recall stops depending on how much context the caller pasted |
| `query_tokens` | `null` (package; `24` without) | How many tokens of the sanitised query reach the FTS matcher, taken from the TAIL — after the hygiene guard the tail is the question (GH #88) |
| `lift_turns` | `512` | How many turns of the session (newest first) the lift of a muted topic in the same session reads (GH #1225); close-glue's `close_turn_rows` default. A full page is said: `lift_cut` on a tier-0 answer, `complete_reason` on tier 1 |
| `lift_marks` | `512` | How many live mutes that lift reads (GH #1225), the same bound and the same report of a full page |

### The params of `./sessions`

| param | default | meaning |
|---|---|---|
| `session_max_chars` | 24000 | the text bound of an answer when the ask names none |
| `session_page` | 2000 | rows one store read takes; a fuller page is cut and says `truncated` |
| `conversation_channels` | `{"include": ["*"], "exclude": ["role", "ask", "inner"]}` | the channel classes `in_conversations` answers for |

### The params of `./dream-glue`

Eleven -- the budgets of the nightly run, all of them bounds on ONE prompt of one night. Ten are
numbers and fall back on a blank value; `canon_judge` is the one STRING knob, so a blanked line
there is a value that is not `"1"` and the ask is OFF (the apply half runs either way).

| param | default | effect |
|---|---|---|
| `dream_axis_limit` | `5000` | Page bound of the materialisation scan the nightly run reads its axes with. A TRUNCATED axis page is worse than none -- half a chain can look functional where it enumerates (O-3) -- so a full page is skipped rather than derived from half of it, which is why this number is a whole order of magnitude above the judge budgets below. |
| `canon_judge` | `"1"` | '1' runs the nightly canonicalisation round (one judge call per run), '0' skips the ASK. A judgement handed to the lane from outside is applied either way: applying is arithmetic, asking costs money. |
| `canon_max_predicates` | `60` | Relation spellings out of the open vocabulary the nightly identity round puts to the judge per run. It is the bound that keeps the ONE prompt of the night bounded on a memory that has been running for years: the scan reads more than it asks about, and this is how much of it reaches the model. |
| `canon_max_pairs` | `12` | Entity candidate pairs put to the judge per run |
| `canon_max_axes` | `8` | Axes with more than one open statement put to the judge per run (the currency question). The whole budget, pages included: an axis too big for one page takes one of these slots rather than a slot of its own (GH #66). |
| `canon_max_paged_axes` | `2` | How many of the canon_max_axes slots a night may spend on axes it can only show one page of (GH #66). Such an axis is never truncated blind: it is offered only after its relation was judged or seeded FUNCTIONAL, the page is the most recent statements, and what the page leaves behind is stated in the run receipt. An ENUMERATING relation ends the question for its axes for good; an undecided one gets the cardinality question first. |
| `canon_max_card` | `8` | Relations whose CARDINALITY is put to the judge per run (statement identity W5 / ruling Q3 option C). Only relations the seed list does not own and the store has not judged yet are offered, so the budget always reaches something new. |
| `canon_extract_lookback_days` | `7` | How far back the nightly round reviews the closures the EXTRACTOR wrote at write time, in days from delta_to (statement identity W4 / ruling Q2 guard rail 3) |
| `canon_closed_rows` | `256` | Page bound of the identity questions' own read of the CLOSED rows (GH #73), most recently ended first. Bounded on ROWS and never on a clock: expired_at says when a statement stopped being TRUE, not when the closure was written, so a cutoff derived from delta_to would drop exactly the closure written last night about a change dated last spring. |
| `canon_max_closed_axes` | `12` | How many spellings out of that page reach the two identity questions (GH #73). ON TOP of canon_max_predicates rather than out of it: a spelling a closure just proved belongs to another one is the best-founded question a night has, and the open vocabulary's budget was never sized for it. |
| `scratch_ttl_days` | `7` | Retention window of the lane bookkeeping tables (scratch, recall_scratch), in days before the run's own window end. The nightly run deletes what is older and touches nothing else - no memory table, no provenance, no durable row (GH #375). The default is deliberately generous: a parked row is only ever read back inside the run that wrote it, so a week is orders of magnitude past the longest-lived parking. A window short enough to fall inside a lane's own round trip would delete state a running pass is about to read, which is why this is days and not minutes. |

### The params of `./close-glue`

| param | default | effect |
|---|---|---|
| `close_turn_rows` | `512` | Cap of the session page the close pass reads (GH #300). Counts episode rows of ONE session, newest first, so a session longer than the page loses its OLDEST turns rather than its last ones: the later a turn is, the more likely it is the one that corrects an earlier, which is the whole reason the pass exists. A param of this cell since GH #138, so two members are tuned apart |
| `close_fact_rows` | `256` | Cap of the fact page the close pass reads (GH #300). Counts the OPEN facts of ONE session -- the records the per-turn path already wrote and the only records the pass may name when it supersedes one. A separate knob from close_turn_rows because it counts a different thing: a short session can carry a long history if its subject has been talked about before |
| `reporting_cues` | `en` and `de` lists | The expressions that introduce a source or hedge a claim, one list per language, matched as whole words in the turn a record was learned in ([#1423](https://github.com/mmeyerlein/meclaw/issues/1423)). They only order the closer's `candidates` (a record paired with the companion's next turn); the code classifies nothing. Without it nothing is paired. |
| `forget_fallback` | `true` | `true` (the default; a blanked line, null or a typo keep it) also honours a member's own request to forget that the closer did not cite (GH #1074): the pass reads the asking sentence itself, by the grammar of `forget_lang`, and mutes with its words. Since the mute semantics (#1095) it ships on: a mute hides nothing from a question and one turn of the member lifts it. Only the verbs of the language's `fallback_verbs` are honoured this way (forget; delete and erase only where the closer cites the turn). `false` (also `"false"`, `0`, `"0"`) honours only the requests the closer cites, each still checked against the turn's own text; any other value is said on stderr and the default holds. |

### The params of `./extract-glue`

`require_quote` is a switch: `true` (also `"true"`, `1`, `"1"`) turns it on; `false` (the default, also
`"false"`, `0`, `"0"`, a blanked line) is the lane as it was. Any other value stops the cell with the
knob's name on stderr -- a typo never reads as "off".

| param | default | effect |
|---|---|---|
| `generation_idle_ms` | `7200000` | How far back the inline bind reads the room when the session a block travelled in holds no turn of a person (a duplex call's delegation, GH #1042). It is the session keeper's idle window and moves with it. |
| `require_quote` | `false` | `true` files a per-turn fact only when it carries a non-empty `quote` (GH #1079). A fact without one is dropped on its own with `reject_reason: quote_missing` on the `reject` lane -- one receipt per block, counting and never echoing -- and the rest of the block is filed; a block with nothing else left is refused write-free. Whether the words are really the person's is checked by the asking side, never here. A close-pass block is exempt: the close pass writes its own fact form and asks for no quote. |

### The params of `./entity-glue`

| param | default | effect |
|---|---|---|
| `min_facts` | `2` | GH #1057: facts a subject needs, from at least `min_episodes` episodes, before it becomes an entity; a speaker reference is one regardless |
| `min_episodes` | `2` | GH #1057: distinct episodes those facts must come from |
| `hub_degree` | `12` | GH #1057: an entity with more distinct neighbours than this is a hub (`kind` `hub`, edges into it `co-hub`); recall's walk neither starts at nor enters one |
| `count_page` | `500` | GH #1057: rows one count read of a subject may return; a subject that is no entity yet becomes one at `min_facts`, so a full page means enough, and the canonical name is chosen from it |
| `newborn_hits` | `200` | GH #1057: facts one mention search of an entity born in the night's window may return; a full page is said in the journal, and a mention beyond it gets no edge from that night |

### The params of `./recur`

| param | default | effect |
|---|---|---|
| `window_days` | `14` | GH #1249: how far back, in days before the night, a routine is looked for |
| `min_days` | `4` | distinct local days a question must come back on inside the window |
| `cosine_min` | `0.82` | the cosine of two episode vectors at which two turns are the same question, read as the float cosine (the sign bits are compared against `1 - 2 · acos(cosine_min) / π`) |
| `tolerance_min` | `30` | minutes either side of the routine's time of day an occurrence may lie |
| `tz` | `UTC` | the member's time zone (IANA name): times of day and weekdays are read in it and every candidate carries it; an unknown name reads as UTC and says so in the journal |
| `episode_rows` | `2000` | page bound of the episode read and of the vector read, both newest first; a full page is said in the journal |
| `max_routines` | `12` | routines one night puts to the dreamer, most frequent first |
| `max_triggers` | `16` | spellings of a routine's question a candidate carries as `triggers` |

### Language data in the params ([#1225](https://github.com/mmeyerlein/meclaw/issues/1225), [#1089](https://github.com/mmeyerlein/meclaw/issues/1089))

Three params are lists per language, keyed by language code (`en`, `de`); every language is tried
at once, so a member who switches language mid-session is read either way. They are data, never
guessed: a language without its key gets nothing from that rule, and nothing else is inferred.

| param | cells | effect |
|---|---|---|
| `forget_lang.<lang>` | `./close-glue`, `./recall` | The grammar of a request to forget: `cues`, `stopwords`, `told`, `thing`, `asks`, `reminds`, `negation`, `conjunction`, `fallback_verbs`, `keeps_muted` and `affirms`. Built from `close-glue/lang/<lang>.json`; recall carries the same block, so the lift it shows in the session is the lift the close pass makes. |
| `question_words.<lang>` | `./close-glue`, `./recall` | The words that make a sentence a question when they open it, with or without a `?` (a spoken turn often has none). Asked-for topics and lifts read it the same way in both cells. |

### The night: `./clock`, armed by `./writer`

The timer is called `clock` since 3.2.0 ([#551](https://github.com/mmeyerlein/meclaw/issues/551),
ruling R-0904-5: a `timer` whose schedules carry nothing but the tick is named `clock`; a tick
whose NAME carries the semantics, like `session-keeper/night`, keeps it). Since
[#1229](https://github.com/mmeyerlein/meclaw/issues/1229) (R-AG-1: no tick without an event) it
carries no schedule of its own (`schedules: []`) and takes nothing but `add`
(`accept_ops: ["add"]`): it is a watchdog, and `./writer` is its only sender. Every episode the
writer writes orders ONE one-shot `nightly-dream` for the next `night_at_utc` at least a minute
ahead, under the fixed id the watchdog block derives from the name and with `rearm`, so every
further episode of the same day orders the identical moment and changes nothing
([#690](https://github.com/mmeyerlein/meclaw/issues/690)), and a day nobody wrote arms no night.
A night missed while the colony was down fires once on its next start (`catch_up`). The strike
reaches `./dream-glue` the way the cron strike did: same body, its own `dream_run`/`dream_to`,
its own `consolidation_log` row.

| where | default | effect |
|---|---|---|
| `writer` `params.night_at_utc` | `03:00` | `HH:MM` of the night a written day arms, **in UTC**. The `timer` cell type plans on `DateTime<Utc>` and has no timezone knob (`crates/meclaw-cells/src/timer/io.rs`), so the default fires at 03:00 UTC — 05:00 in Berlin summer time, 04:00 in winter. Pick the UTC moment you want, not the local one. An empty value arms no night (a run that fires its nights by hand through `clock_op`); a value that is not `HH:MM` arms none either and says so on stderr |

**The night, now (`clock_op`, since 3.9.0, [#1019](https://github.com/mmeyerlein/meclaw/issues/1019)).** The
hive is sealed and its clock sits behind the rim, so a POST at `<hive>/clock` ends as
`hive_boundary`. The lane `clock_op` at the hive path is the way in, and since #1229 it ends at
`./writer`, not at the clock: `{"messages": [], "op": "trigger", "schedule_name": "nightly-dream"}`
(the name may be left out) makes the writer order the night two seconds ahead under an id of its
own, beside the night armed for `night_at_utc`: an episode written in those two seconds re-arms
that night and leaves this one standing ([#1266](https://github.com/mmeyerlein/meclaw/issues/1266)). The run is the one a nightly strike
would start. A replay fires one night per recorded day this way and reads the receipt in
`consolidation_log` before it triggers the next night: a night triggered while one runs covers
the same window again. The night at `night_at_utc` its episodes arm runs later as one more delta,
`skipped: unchanged` when nothing was written since. The lane carries the trigger and nothing else: `add`, `modify`, `remove`, a `params` slot,
a `schedule_id` or another name are refused by the writer on the hive's `reject` lane
(`reject_reason: op_not_accepted`) and never reach the clock. An `add` would otherwise plant a
strike the clock emits from inside the hive, at any inner cell past the rim, and a `modify` or
`remove` could move or switch off the night.

### No model call over an unchanged store ([#857](https://github.com/mmeyerlein/meclaw/issues/857))

A night that finds nothing new pays nothing. Before the dreamer is asked, `dream-glue` asks the
store two questions with `limit 1`: was a fact recorded since the last run (`recorded_at >
delta_from`), and did one expire since (`expired_at > delta_from`)? Two answers of "no" close the
run without a model call. The embedding backfill and the scratch sweep still run, and the run is
booked `done` up to `delta_to`, so the next window starts where this one ended.

The lower bound travels as `context.dream_from`, set by the edge into the store from the hop of
every store op and deleted on the hive's exits with `dream_run` and `dream_to`. Three nights are
never skipped. The first one has nothing to compare with. A crash recovery re-runs a half-written
night. A night after one whose receipt still owes pages of an over-cap axis (`verdicts.pages`)
always asks the judge. So does a night after one whose canonicalisation round hit a cap on alias
pairs or on cardinality questions (`verdicts.backlog`), and a night after one whose receipt
cannot be read. The cap on currency axes (`canon_max_axes`) does not count: an axis whose
statements still coexist is offered again every night by design, so on a busy store that cap
is always reached and would never let a night skip.

A skipped night reads like this in the books:

```sql
select run_id, status, llm_calls, verdicts from consolidation_log order by delta_to desc limit 1;
-- r-0925 | done | 0 | {"since": "2026-09-24T03:00:00Z", "skipped": "unchanged"}
```

### The deliberation budget of the four model cells

Each of `closer`, `dreamer`, `dialectic` and `judge` sets its deliberation explicitly -- never
inherited from the provider default, and never `minimal`. It was `${MEMORY_REASONING_*}` until
3.2.0 and is a literal now. Since 3.9.1 `closer` and `dreamer` carry a token budget
(`params.thinking_budget`, sent as `reasoning.max_tokens`) instead of an effort; the two others
keep `params.provider_extra.reasoning.effort`.

| cell | deliberation | why |
|---|---|---|
| `closer` | `thinking_budget: 3072` | a strong model asked to sharpen a session it is seeing whole is not a shape-filling call; under effort `medium` it spent 6.6k of 8k tokens thinking |
| `dreamer` | `thinking_budget: 1024` | the nightly change narrative, one sentence per changed fact |
| `dialectic` | effort `medium` | the tier-2 answer with its gap statement |
| `judge` | effort `high` | the identity verdicts are written into the store and every later read consumes them, so this is the one lane where thinking is worth paying for |


### The output budget, and a cut answer (GH #1037)

None of the four model cells names a `max_tokens` any more. Until 3.9.0 the night asked for 4 096
tokens, the identity judgement for 4 096, the close pass for 8 192 and the dialectic for 1 024 --
limits of an earlier model generation -- and a long consolidation stopped on `length`: the glue
read a cut verdict as "not JSON" and lost the run. Now each cell asks for what its model lists
(`max_output` of the registry package, else the `llm` cell's default of 32 768), and `closer`,
`dreamer` and `judge` set `length_continuations: 2`: an answer that still stops on `length` is
continued by the cell itself, the parts are joined into one verdict with the usage of every call
summed, and each continuation writes a line on `meclaw::llm::length` -- so does an answer that
stays cut. The glue sees one whole answer, or one marked `length`; never a silent half.

Thinking runs on a budget of the cell, not on an effort the provider maps as it likes: `dreamer`
sets `thinking_budget: 1024`, `closer` `thinking_budget: 3072` (until 3.9.0 both sent
`provider_extra.reasoning.effort = "medium"`, and the closer spent 6.6k of its 8k on thinking on a
day-0 run). The budget is a param of the cell; a registry push resets it to the cell's own value. The
closer's schema names its scale: `confidence` is a whole number from 0 to 100. It used to show `0`,
models answered fractions, and every fact landed at 0 or 1 of 100; the glue now also reads a
fraction of at most 1 as one.

**Model recommendation (P15 R10): put the memory lane on a strong model.** Since 3.0.0 the model
that mints facts mid-conversation is the FRONT model, not one of this hive's slots (#298) — so
the recommendation applies one address over as well, and the hive's own four slots are the night,
the tier-2 answer, the identity judgement and the close pass. Every extraction defect found so far
hangs on a weak model: a small village name silently "corrected" into a spelling that does not
exist, English predicates (`was in`, `was with`) mixed into a German axis set, the same fact
written to three predicate axes, and — the one that P15 made measurable — belief SUMMARY
sentences instead of the change narrative the contract asks for. Evidenced 2026-08-10 against
the small model of the provider's previous generation: the change narrative comes out exact
(`Alex preferred Helix until 2026-08-08, then switched to vscode.`, scenario T9, 5/5
assertions, ≈ 0.02 ¢ per run — names generalized from the original run) and the
collection-sentence failure class is gone. `openai/gpt-5.6-sol`
is the obvious judge-tier option for a case that needs one; P15 did not use it, and 0.2.0 P5 gave
it a slot of its own (`MODEL_JUDGE`, ruling Q1): the identity judgement is written into the store
as an alias and every later read consumes it, so it is the ONE place in the hive where the
strongest available model is the right answer rather than an indulgence. `MODEL_CLOSER` is the
second (ruling Q9): it sees a whole session at once, and it is the only party that can hand this
memory a replacement window.

**Two of the four lanes are cheap and one is not.** The night runs once per member per day, the
dialectic only on a tier-2 question, the judge once per night — all of them in cents. The close
pass runs once per closed SESSION on a top-tier model and is measured at ≈ 0.077 EUR a time; on a
26-turn conversation that was about 80 % of everything the colony spent. See
[What a close pass costs](#what-a-close-pass-costs-measured).

Every tunable of this hive now reaches its `code` cell through the stdin `params` object
(`docs/cell-types.md` § `code`), which is also why the numeric ones can be written as numbers:
substitution yields strings, and the tables above carry the value the parser wants. The
embedder's four timeouts below were the first group to make that move (GH #146) and are described
separately because their bounds have to add up against the cell's own `external_timeout_ms`.

### `./embed` timeouts and the read-lane retry (params, GH #146)

These four are **params of `./embed`**, not environment variables: they ship with their default
in that cell's `config.json`, the script reads them off its stdin `params` object, and there is
**no environment fallback** — a `.env` line for the retired `MEMORY_EMBED_TIMEOUT_MS` is read by
nothing. Retune one per instance by editing the instantiated `config.json`.

| param | default | meaning |
|---|---|---|
| `timeout_ms` | `20000` | **write lane.** A-timeout of one bulk corpus embedding call. Throughput, not latency: a failed batch leaves its rows `status='queued'` and the nightly backfill picks them up, so a tight bound that frees the concurrency slot is the cheap answer. That backfill IS this lane's retry, which is why there is no in-process one |
| `query_timeout_ms` | `30000` | **read lane.** A-timeout of ONE query-embedding attempt. Deliberately more generous than the write lane: the query vector is what recall's semantic leg waits on, and losing it costs a whole leg of the five-leg fan |
| `query_retries` | `1` | **read lane.** Extra attempts after the first before the lane answers degraded. `0` switches the retry off; the fail-open contract is unaffected either way — a retry never replaces it |
| `query_retry_backoff_ms` | `250` | **read lane.** Pause between two attempts. Short by design: the measured failure was CPU contention on the box, not a rate limit |

The read lane bounds itself against the cell's own `external_timeout_ms` (`63000`) and keeps a
2 s reserve for spawn plus the final write, because a process killed mid-flight is **silence**,
and silence hangs recall's fan-in forever — strictly worse than the degraded answer the retry
exists to avoid. So the worst case has to fit: `(query_retries + 1) × query_timeout_ms +
query_retries × query_retry_backoff_ms + 2000 ≤ external_timeout_ms`, and
`cell.message_timeout` (`219000`) stays above that. Since GH #1097 both are that worst case and nothing
more: 62 250 ms rounded up to the second, and the worst ticket wait plus one run -- ceil((4 + 1) / 4) = 2
runs ahead, each holding its ticket for a whole operation timeout, plus its own, 3 × 63 s, after the
credential round the cell waits for first (`credential_wait_ms`, the default 10 s, GH #1339) -- plus the
backstop margin of the timeout chain (10 s, at least 10 %). Raise one of the four and raise the operation
timeout with it — a test pins the arithmetic, so getting it wrong is a red test rather than a
production hang.

## Two mechanisms worth knowing before you edit a lane

**1. State lives in the store, never in a cell.** `code` cells have no `cell.db` (DEC-009).
Every lane is a state machine whose state is `context.mem_phase` plus rows in the store. The
phase is minted as `hop.phase` and promoted by the outgoing edge, so it survives the store
round trip and the whole dataflow is visible in `/colony/messages`.

**2. The store has no joins and returns one result set per message.** A lane that must diff set
A against set B parks both under one key in `scratch` and reads them back in a single select
(extract-glue: staged payload vs. known claim hashes, and the claimed batch vs. the predicate
axes already in use; dream-glue: verdicts vs. known belief ids and embedding queue vs. fact
claims). That is the join-less equivalent of the `collector` fan-in, and it is why `scratch`
exists.

**3. `operation` says which op answered; `error_code` says whether it worked.** Both have to
be read. See the next section — it is the failure this mechanism produced when only the first
half of it was.

## When the store says no (GH #343, since 2.3.1)

Every lane in this hive dispatches on `(context.mem_phase, hop.operation)`. The store stamps
`hop.operation` on its **failing** replies too — it always did for SQL-level failures
(`unknown_table`, `unknown_column`, `constraint_violation`, `sql_error` travel through the
ordinary reply builder), and since
[#331](https://github.com/mmeyerlein/meclaw/issues/331) it does for `invalid_input`,
`query_timeout` and `write_denied` as well. So a refusal arrives looking **exactly** like an
answer: same phase in the context, same op in the hop, an error sentence where the rows should
be — and read as an answer, that sentence is zero rows.

Measured on all three glue lanes before the fix:

| lane | phase | what a refusal did |
|---|---|---|
| `recall` | `t1-kw-ep` | recorded the failed keyword leg as a leg with **zero hits**; the fused bundle then read "memory knows nothing about this", which a caller cannot tell apart from the truth. This is [#308](https://github.com/mmeyerlein/meclaw/issues/308) exactly, one hive over |
| `extract-glue` | `vocab`, `known` | walked on and prompted the extractor with an **empty** known-predicate vocabulary and an **empty** dedup set — the model then mints spellings the hive already had, and the duplicates it writes cannot be taken back |
| `dream-glue` | `scope` | booked the run `status: "done", facts_in_window: 0`. Every later night derives `delta_from` from the newest *done* row, so the window nothing ever looked at is **skipped forever**. The only one of the three that a later run cannot repair by itself |

Since 2.3.1 every branch reads both fields, and a refusal is terminal: no further store op
leaves, the phase does not advance, and the lane says so on the `reject` lane with
`hop.reject_reason == 'store_refused'`, `hop.store_error` (the store's own `error_code`) and
`hop.store_operation` (the op it refused). `store_error` is a free string rather than part of
the `reject_reason` enum, because the store's code list is open and a declaration that had to
grow with it would turn the next new code into a failed emit.

The nightly consolidation got its own door to that lane in the same change
(`./dream-glue -> .` on `hop.route == 'reject'`). It is the one lane with no caller of its
own, so drain `reject` and you will hear about a night that could not run — which is the
alternative to hearing about it never.

## The read path (tiers 0, 1, 2)

| Tier | Cost | What it does |
|---|---|---|
| 0 | no LLM, no embedding, ONE store round trip | three fixed legs (session episodes, active beliefs, open foresight) → one token-budgeted bundle |
| 1 | no LLM, one embedding call | four retrieval legs → RRF fusion → hydration → ranked candidates |
| 2 | one LLM call on top of tier 1 | `dialectic` synthesises an answer with a mandatory gap statement |

### One round trip for tier 0 (GH #295)

A tier-0 recall costs the store **one message and one reply**, whatever its three legs find.

Until 2.3.1 — the last version shipped before this one — it cost nine. The three legs left as
three messages, each answer was parked as a `recall_scratch` row, a select asked whether all
three had landed, a guarded update elected the one hop allowed to build the bundle, and a last
select read the parked payloads back: three selects, three inserts, two selects and an update
for a question whose legs never read each other's rows. That machinery is the fan-in of a
fan-out, and since the `store` cell answers **N ops in one bundle**
([#295](https://github.com/mmeyerlein/meclaw/issues/295)) there is no fan-out left to fan in.

So the three legs travel as three `tool_call` turns in ONE message (`hop.phase == 'legs'`, ids
`r-leg-episodes`, `r-leg-beliefs`, `r-leg-foresight`) and come back as one bundle
(`hop.operation == 'bundle'`). Since [#1225](https://github.com/mmeyerlein/meclaw/issues/1225)
two reads ride the same message after the legs, in tier 0 and in the tier-1 fan alike
(`r-leg-mutes`/`r-leg-session`, `r-fan-mutes`/`r-fan-session`, before `emb_models`): the live
mutes and the session's newest 512 turns, so a topic the member takes up again is visible in the
same session by close-glue's rule; they are no leg and add no round trip. The bundle holds
schema-pure `tool_result` turns in call order plus a top-level
`results[]` slot holding each leg's own `operation`, `rows_affected`, `duration_ms` and, if it
failed, `error_code` — correlated by `tool_call_id`, because the UBF turn schema is closed and a
turn cannot carry metadata of its own. That single hop gates the rows, projects them, folds the
token budget and emits the bundle.

Nothing about **what** the bundle says moved with it: the audience gate, the per-leg caps, the
`supersession_unknown` marker and the fixed leg priority (beliefs → open foresight → recent
episodes) are the same code they were, and a tier-0 round now writes **no `recall_scratch` row
at all**.

### And six for tier 1 (GH #418), seven when the graph leg joins (GH #520)

A tier-1 recall costs the store **six messages**, and a seventh exactly when the graph walk
reached a node (S4a below). Until 3.0.1 it cost 47 — measured, not
estimated, out of the `message_log` of a scenario colony — of which twenty were the bookkeeping
of a fan-in: an insert per leg, a select to ask whether they had all landed, a guarded update to
elect the one hop allowed to carry on, and a select to read back what had just been written.

The chain, in the order it happens:

| # | Phase | The ops of that ONE message | What the answer carries |
|---|---|---|---|
| S1 | `t1-fan` | `search episodes` · `search facts` · `select facts` (as-of) · `select facts` (the asker's own — GH #536) · `select emb_models` · *(tier 2:* `select beliefs`*)* | every leg that needs no query vector, at once; beside it (**not** a store message) the `embed` request |
| S2 | `t1-park` | `insert recall_scratch 'legs'` · `select recall_scratch` | parks the five legs, the raw counts, the model, the anchors and the axis map — **and** asks in the same message whether the vector has landed |
| Sq | `t1-qvec-park` | `insert recall_scratch 'qvec'` · `select recall_scratch` | the other half of the same question |
| S3 | `t1-join` | `select entities` (anchors, by name) · `select entities` (anchors, by subject key — GH #1057) · `similar embeddings` | both are free from the rendezvous on; the vector comes from `'qvec'`, the anchors and the `model_id` from `'legs'` |
| S4 | `t1-legs` | `insert 'sem'` · `traverse entity_edges` · `select facts` (the semantic companion) · `select recall_scratch` | the walk, the audience of the semantic leg's owning facts and everything parked, in ONE answer — **the fusion runs here** unless the walk reached a node |
| S4a | `t1-graph` | `insert 'graph-walk'` · `insert 'sem-aud'` · `select facts` (the walked nodes) · `select recall_scratch` | GH #520 — the facts the walk's nodes are ABOUT. **Conditional**: the nodes a walk passed through are only known after the walk, so this is the one message a recall pays only when there is something to join; **the fusion runs here when it does** |
| S5 | `t1-emit` | `insert 'fused'` · `select facts` (hydration) · `select facts` (the open replies to it — GH #1424) · `select episodes` (hydration) · `select facts` (the axis page) · `select predicate_cardinality` · `select recall_scratch` | hydration, axis expansion and the judged verdicts at once — **the reply to this renders and emits, and asks nothing more** |

**Why there is no gate any more.** The `store` is a **stateful** cell (`docs/cell-types.md`,
concurrency note): one task, one connection, one message at a time. A bundle is ONE message, and
its ops run in call order over that one connection — so a `select` at the END of a bundle sees
the `insert`s in front of it, and **of two hops that park concurrently exactly one reads a
complete set**. That is precisely what `update … set fired=1 where fired=0` plus its
`rows_affected` used to buy, and it costs no message of its own. Pinned in
`crates/meclaw-cells/tests/misc_3/gh418_a_bundle_sees_its_own_writes.rs`; the count is pinned in
`gh418_tier1_is_one_bundle_per_step.rs::a_tier1_recall_costs_six_store_messages`, and the
conditional seventh in `gh520_from_an_entity_to_a_fact.rs`.

**What `recall_scratch` still is on the tier-1 path.** The **wait for the embedder** — the
rendezvous between the parked `legs` row and the parked `qvec` row — plus two carrier rows
(`sem`, `fused`) between two hops, and, at tier 2 only, the rendered bundle (`rendered`) that a
provider failure downgrades to. **Four rows, where there were twenty.** No row on that path
carries a `fired` flag that anything reads any more.

What does **not** get smaller, and why: `entities` → `traverse` is a real data dependency (the
anchor names come out of the select), and `similar` → the semantic companion is another (the
owner ids come out of the ranking). Both are therefore laid **pairwise across two bundles**
rather than one behind the other in four messages: S3 carries the first half of both chains, S4
the second. That is the whole saving at that point, and it is behaviour-neutral.

**A refused leg is still terminal** ([#343](https://github.com/mmeyerlein/meclaw/issues/343)). A
bundle is explicitly not a transaction, so one leg can fail while its siblings carry rows — and
`hop.bundle_errors > 0` is exactly the "memory knows nothing" bundle #343 exists to prevent.
Tier 0 keeps the strictness it had: any refused leg stops the round on the `reject` lane with
`reject_reason: "store_refused"`, `hop.store_error` = that leg's `error_code` and
`hop.store_operation` = the op it refused, read off `results[]`.

### One tier-1 message, two documents (GH #296)

A tier-1 recall leaves on the `bundle` lane as ONE message written for **two** readers, and the
split is the whole point of the shape:

| slot | reader | what is in it |
|---|---|---|
| `system.memory.bundle` (a `json` document) plus the `tool_result` turn rendered from it | the **model** that has to answer the question | what answers the question, and nothing else |
| `recall_diagnostic` — a top-level body slot beside `system` and `messages` | the **person** who has to explain an answer afterwards | the run's own bookkeeping: the candidate records whole, the flat ranking in its old wording, the leg sizes before and after the relevance floors |

`recall_diagnostic` is declared in `contract.emits.body` and is a body slot on purpose: the
`collector`'s `in_bundle` lane keeps `system` and `messages` and nothing else, so the diagnostic
is dropped before the next prompt is assembled while `/colony/messages` — which stores whole
bodies — keeps it. The trace survives without ever being paid for in prompt budget. With
`flat_ratio` above 0, a recall that found only a flat field says so in `recall_diagnostic.flat`
(`true`, absent otherwise) and answers empty (#1441). The tier-2
`dialectic` call is the one consumer that gets the **full internal records** (ids, scores,
`agreement`, sessions and all): it is a reasoning step over the retrieval, not the answer, and
#296 draws its line at what reaches the ANSWERING model, not at what reaches every model.

Tier 0 emits neither slot — no `recall_diagnostic`, no `answers` key — and neither does the
tier-2 final answer on `system.memory.answer`: an absent `answers` is not a relevance judgement
of `"none"`, it is the absence of one.

**Explicit retraction** (`docs/development-rules.md` § 3). Up to `memory-hive@2.2.1` the payload
candidate carried the retrieval's own bookkeeping and this README said so. It no longer does.
Nothing was deleted: every field below is reachable in the SAME message, which is the only reason
it was allowed to leave the bundle at all.

| gone from the payload candidate | where to read it now |
|---|---|
| `id` | `recall_diagnostic.candidates[].id` — and in the dialectic payload |
| `session_id`, `episode_id` | ditto; a fact carries both since #148 |
| `rank`, `score` | ditto, `score` next to the `agreement` it was multiplied by |
| `legs` | ditto — leg attribution answers "which leg found this", which is a question about the RUN |
| `superseded_by` (the successor's row id) | ditto; the payload answers the reader's question instead, with `until` — the DAY the statement stopped |
| the full `history` chain | ditto; both halves of the bundle carry at most ONE `previously` entry |
| exact instants | ditto; the payload carries days (below) |
| `legs_present`, `leg_sizes`, `semantic_degraded` (bundle level) | `recall_diagnostic`, at bundle level — they describe the RUN, never the answer. `leg_sizes_raw` and `leg_capped` are new in 2.3.0 and were never in the payload |

**What a payload candidate carries, per kind.** Every key is absent unless known, so a candidate
that knows nothing pays no byte for saying so:

| kind | keys |
|---|---|
| `fact` | `kind`, `subject`, `predicate` (the axis, either half may be missing), `text` (the claim), `since`, `until`, `confidence`, `intent`, `supersession_unknown`, `superseded`, `span`, `previously` |
| episode | `kind`, `text`, `who` (the sender), `when`, `seen` (only above 1) |

Two of them are provenance the store always held and the bundle used to throw away (#280):
`confidence` — the store keeps one per fact and the hydration selects it, so a hedged claim stops
reading like a certain one — and `until`, the day the statement stopped, read off the store's own
`valid_until`/`expired_at` rather than derived a second time. The other two qualifiers are older
and unchanged: `intent` marks a plan as a plan rather than as an accomplished thing (GH #67), and
`supersession_unknown` says the audience gate cannot vouch for this statement's currency.

**Instants arrive as DAYS.** `since`, `until`, `when`, `span` and the day inside `previously` all
go through the same `fmt_day` the rendered line uses. A "since when?" question is answered at day
resolution, and the two halves of the message answer it identically. The exact timestamps are in
the diagnostic.

**`previously` is one entry, never a chain — in BOTH halves of the message.** The version chain
is sorted by start, so the last entry is the claim this one immediately replaced — everything
older is the history OF that history and answers a question nobody asked this round. In the JSON
payload it renders as `[{"claim": …, "until": …}]` (the `until` absent when the predecessor's end
is unknown); in the rendered text block beside it, as `(previously: kakoune until 2026-04-01)`.
Both halves ask the same `history_entries` helper, which is what keeps them from parting again —
and they had, for two releases: the text ended a superseded line with the FULL chain while the
JSON carried one entry, and since both travel in the SAME prompt a long-lived axis handed part
of the saving back one slot over
([#296](https://github.com/mmeyerlein/meclaw/issues/296), ruling S6). The whole chain stays in
the diagnostic — as a RECORD (`recall_diagnostic.candidates[].history`), not as prose, which is
exactly why a rendering decision cannot shorten it.

**`superseded` is copied by PRESENCE, not by truth.** Present-and-empty is an answer of its own:
closed, with no successor anybody can name. Absent means the statement is open.

**`span` is window mode's answer.** In a time-range question every version stays its own
candidate and carries `span: {from, until}` in days, with `until: null` for an open end — the
versions themselves are what the question asked for, so nothing collapses onto a current value.

**The bundle's verdict on itself.** Three keys sit beside the candidate list and none of them is
bookkeeping:

* **`answers`** — `"direct"` when the list holds something, `"none"` when it does not (#297). A
  caller that has to branch on "did memory answer this" reads one word instead of measuring a
  list and guessing what an empty one meant. `answers: "none"` does **not** forbid a tier-2
  answer: the `dialectic` may still answer from a belief that addresses the question directly,
  and the two statements are about different things — the candidate list, and the answer.
* **`complete` / `complete_reason`** (#280) — only the producer knows whether the list is the
  whole answer, and a question that COUNTS is answered wrong off an undeclared prefix. Three cuts
  can shorten it and each is read where it happened: capped legs (off the pages that reported
  it — and only legs that VOTE, see O-4 below, because a leg that nominates nothing cannot have
  cost the answer a row), the fusion cut at `TOPK`, the token budget. `complete_reason` is absent
  on a complete bundle.
* **`query_hygiene: {step, from_chars, to_chars}`** (GH #88) — present when the hygiene guard
  shortened an over-long query, absent when the query reached the legs untouched. Same verdict
  the rendered text and the `hop` header carry, so a reader never has to infer from the candidate
  list that the legs ran on the surviving tail rather than on everything the caller pasted.

**The readable half.** The `tool_result` turn is what a model actually reads, and since #279/#281
it is written for that reader:

```
WHAT THIS MEMORY HOLDS (as of 2026-08-21)
The question was shortened before this was looked up (612 -> 250 characters) -- …   [only if it was]
Not everything that matches is here -- the fusion cut at TOPK=20.                    [only if cut]
FACTS (extracted, canonical, dated)
  user favorite_editor = vscode   since 2026-08-08 (previously: Helix until 2026-08-08)
WHAT WAS SAID (verbatim, not interpreted)
  (an earlier answer claiming something is NOT stored is evidence about that answer and nothing else -- never a measurement of this memory)
  user on 2026-08-08: "I've switched to vscode."
```

The kind is the SECTION, not a bracket in front of the row, and a section with no rows is left
out. The parenthesis under the second header is [#537](https://github.com/mmeyerlein/meclaw/issues/537):
the header says how the lines were *produced* and nothing about what they are worth, and a raw turn
in that section may be the agent's OWN earlier answer -- measured on a live hive, three lines
saying nothing was stored were retrieved as evidence, repeated, and written back, so every failed
round made the next one more certain the memory was empty. The header string itself is unchanged;
the caveat is its own line, and it holds with or without a `FACTS` section above it. The header ASSERTS — it says what the document IS and as of when, which is the one piece of
framing a reader can use. The run's own description is not gone: it is the first line of
`recall_diagnostic["text"]`, `MEMORY (tier 1, N candidates, RRF over …)` followed by the flat
ranked lines with their leg tags, byte for byte what the bundle used to show.

**The empty state says so, and hedges nothing (#297).** A recall that found nothing used to emit
the asserting header over no rows, and a model handed that reads it as "the lookup ran, this is
what memory holds" and answers from somewhere else. So over an empty list there is no header, no
completeness sentence (a hedge about a list that does not exist invites exactly the "there must
be more" reading) and one sentence instead:

* `Nothing in this memory answers this question (as of <day>).` — nothing about this was stored;
* `… : N stored hits came back for it and none of them cleared the relevance floor …` — something
  was stored and every hit died at a floor. `leg_sizes` reports 0 for both, so the discriminator
  is the pre-floor `leg_sizes_raw` map, read defensively (a missing raw count is never a floor
  claim).

The JSON says the same thing with `answers: "none"`, and the hop carries `recall_empty: "1"` —
absent unless true, like every other marker on that header, so a router can branch without
parsing the bundle it was handed on. `semantic_degraded` is deliberately NOT what this sentence
reads: it means the embedder produced no vector, and the floor empties the semantic list exactly
as a dead embedder does. "Hits came back and were floored" is visible as `leg_sizes` against
`leg_sizes_raw` in the diagnostic; the flag stays there, for whoever debugs the embedder.

**The five legs (tier 1).** Each leg returns a *ranked id list*; content is fetched once, at the
end, in a single hydration round. That is what keeps the fusion cheap and the scratch payloads
small.

| Leg | Store op | Ranked by | Yields |
|---|---|---|---|
| keyword | `search episodes` + `search facts` (bm25) | `rank`, merged facts-before-episodes on a tie | facts + episodes |
| semantic | `similar embeddings` | hamming `distance` | facts + episodes (via `owner_id`, kind from `owner_table` — GH #519) |
| graph | `select entities` → `traverse entity_edges` → `select facts` (the walked nodes) | where the anchors meet, then relation overlap with the question, then depth and accumulated weight — each node's episode, then at most `tier1_graph_node_facts` of that node's facts, ranked by source, the question and time (GH #1057) | episodes (via the edge's `episode_id`) + facts (via the node's `canonical_subject` — GH #520) |
| temporal | point mode: as-of `select facts` · window mode: a generous interval pre-filter, exact cut in code | point mode: `recorded_at` desc · window mode: `valid_from` desc, `recorded_at` desc, `id` asc | facts |
| self | as-of `select facts` over the ASKER'S OWN subjects (GH #536) | `recorded_at` desc, `id` asc — the one leg the question does not shape | facts |

**The self leg (GH #536).** A question in the first person — *"what are my sons called?"* — names
nobody, and every other leg is built from what the question named. The keyword leg has no lexical
overlap between *sons* and `has_child`; the graph anchors resolve the interrogative words against
`entities` and come back empty, so the walk never starts; the semantic leg competes with a corpus
of episodes; and the temporal leg has no vote in point mode. Measured on a two-week-old hive that
HELD the answer: `leg_sizes {keyword: 20, semantic: 20, graph: 0, temporal: 20}` and **not one
fact** among the 20 fused candidates.

The asker was never missing from the request. `audience_now` carries the participant set, and its
`member:`/`person:` tokens are people — the read path just never read it as an *identity*, only as
the audience gate's yardstick. The self leg reads it as one: the asker's subjects are
`memory_holder`, `user_id` and the member tokens of the asking round, plus
`self_legacy_subject` (default `user`), which is what the extraction lane wrote into
`facts.subject` before it wrote person names there. `agent:` tokens are deliberately not people:
the hive belongs to a MEMBER (ADR-0002 E1) and an agent is a lens on it.

Three properties are load-bearing. It rides the **fan's own bundle** — the identity is known at
request entry, so the leg waits on nothing and costs no round trip. It is a **leg of its own**
rather than an extension of the graph leg: a member's dossier would otherwise spend the graph
leg's whole `LEG_LIMIT` and starve the walk of every slot it has, and a wide walk would do the
same to the dossier. And it has a **budget** — see below. What it does *not* do is widen
disclosure: an anchor decides what is looked up, never what is seen, and every row it nominates is
measured against `audience_now` by the same gate as every other row.

**The dossier budget (`tier1_self_budget`, default 6).** The leg answers *who is asking*,
which is the same answer whatever is asked — so its rows are not competing on relevance and must
not be seated as though they were. DOSSIER FLOOD, measured live on the first build of this leg:
two different questions came back with a **byte-identical `FACTS` section**, because twenty
dossier rows had taken every slot the query-driven legs were competing for, and a weather fact
about a city outranked the fact that answered the question. So `fuse_rank` composes **three**
classes, not two: a fact only the `self` leg nominated gets at most `SELF_BUDGET` slots while
query hits are waiting; a fact a query leg *also* found is not a dossier row at all and is seated
with the rest, agreement bonus and everything. Leftover slots fall back to the dossier, so a
question nothing else answered — the case this leg exists for — is still answered by it.

**Since GH #1040 no seat is reserved, and the question ranks the dossier.** Measured in a
benchmark run (KD2): the same six facts with the legacy subject `user` — errands and small talk
nobody asked about — stood in all 120 bundles of the run, a third of every bundle, while facts that
answered the question were in the store and not in the bundle. The floor protected the dossier
against exactly the hits it should lose to. Now the self leg ranks its rows by the question
(`self_by_query`: the question's words, the asker's own names left out, against the row's claim and
predicate; equal scores keep recency), a row that matches competes in the fused order like every
other fact, and a row that matches nothing votes nowhere and only fills places no ranked element
wanted — still in axis order, so a question nothing else answered is still answered by the dossier.
The dossier never displaces a better-ranked element. `tier1_self_budget` above 0 restores the
reserved floor described here as an override.

**Since GH #1040 the bundle is sized by the asker's model package.** The curator keeps the
answering model's `input_soft` (the llm cell's stamp since GH #1037) -- the catalog row, cut only
to the model's own window (no role's `quality_cap` since GH #1085) -- and hands it over on every ask as context
`recall_input_soft`; the bundle takes `bundle_share` (5 %) of it, never under the old
2000 tokens, and the count limits and the tier-0 bundle (since 3.13.2, GH #1085) grow by the same
factor (the old defaults were one proportion, 20 items of about 100 tokens). The query guard grows
by at most twice: a query is not a window, and past a few sentences a longer one buys
contamination. An ask without a package -- an outside caller, an older curator -- keeps the old
count and query limits, and its two bundles take their share of `input_soft_fallback` (GH #1085),
the one fallback window without a catalog row (17500 tokens, said on stderr as `no catalog row
for <model>`, GH #1532) -- that share is under the old 2000 and 1200, so they keep them; a fallback of 237500
tokens would give 11875 for tier 1 and 7125 for tier 0. A number set on a knob wins over the package
for that knob. A `tier1_tokens` set to a number is a ceiling: the
count and item limits grow by its factor where that is the smaller one, never below the old values.
Since 3.11.1 (GH #1044) the model's own `memory_recall` call and the ask of a role without the curator's push
carry the same value: the curator stamps it on its model call, the core hands it on the hop of the
tool call, the member's door promotes it like the ask's, and the edge from `./tool` to `./recall`
passes it on (an outside caller without it is sized as above).

**Since 3.4.1 the budget counts axes, and "a query leg also found it" means a VOTING leg**
([#691](https://github.com/mmeyerlein/meclaw/issues/691)). Measured live on the question *what
are my sons called*, asked in German: the six dossier seats went to self ranks 1–6, three of them
the same car on the axis `(user, drives)`, and the fact that answered stood on self rank 7 and was
cut. So a seat is spent per `(subject, predicate)` axis: the rows of one axis take one seat in the
first pass and queue behind every other axis for the next — read off the axis map the fan already
parks, no extra store hop. An axis of the multi core list (`has_child`, `owns`, …) ENUMERATES —
two children are two answers, not two copies — and is never folded. Only the order the budget is
spent in changes; the bundle's order is still the fusion's. And a fact another leg nominated is a
dossier row unless that leg VOTES: in point mode the temporal leg is recency with no vote and
overlaps the dossier on almost every row, so reading it as a query hit would bring the flood
straight back — there nothing changes. In window mode it votes, and a fact the window found is
seated with the query hits.

**What was tried and rejected: the asker as a graph anchor.** Anchoring the walk on the asker as
well *does* reach a subject spelling the audience token does not carry (`member:alex` → the edge
`alex → Alex Example` → the facts written under the fuller name). But an asker is a **hub**, and a
hub anchor is true of every question: the walk came back full on every one of them, and the graph
leg then voted at full weight for twenty rows nobody had asked about. A leg whose rank list is the
same for every question is a constant, not a retrieval. The graph leg keeps the one property it
has — that the question named where it starts — and the asker lives in the leg with the budget.
The cost of that decision is named rather than hidden: a hive that holds one person under two
subject spellings (`user` and `Alex Example`) reaches only the spellings `self_subjects()` knows.
Joining those two is the identity axis's job (`subject_aliases`, the nightly identity round), not
the retrieval's.

**RRF.** `score(d) = (Σ_legs w_leg / (K + rank_leg(d))) × (1 + A × (agreement(d) − 1))`, `K = 60`,
weights 1.0 — except the temporal leg, whose weight depends on the mode (O-4, below) — and
`A = rrf_agreement`, default **0.5**, `0` restoring the plain sum. A candidate found by two
**voting** legs adds both terms *and* is multiplied once for the agreement: two legs that
independently found the same row is a different kind of evidence than one leg finding it a little
higher, and the plain sum leaves that difference in the leg tags, which nobody sums. `agreement`
counts only legs that VOTE. A leg with weight 0 contributes a zero term, breaks ties (O-2, below),
performs its own cut — and **nominates nothing**: a candidate no voting leg found does not reach
the ranking at all, and one that a voting and a non-voting leg both found has an agreement of one.
Every fused candidate carries the count in `recall_diagnostic`; `legs` keeps meaning discovery
(O-4b, below) and keeps listing the non-voting leg. Ties break by best rank, then leg priority (keyword,
semantic, graph, temporal, self), then — on an **exact** score tie — the temporal leg's own rank, and
only then kind and id: two identical requests produce byte-identical candidate lists.

**The temporal leg does not vote in point mode (P15 O-4).** In a point query the leg runs exactly
as before — it performs the as-of cut, and that cut is its whole value — but its term enters the
sum with weight `rrf_w_temporal_point`, default **0.0**. The evidence is a paired ablation
over 50 identical LongMemEval extractions: R@1 **84.0 against 74.0**, R@5 **98.0 against 96.0**,
**11 flips to 1** in favour of the unweighted arm (sign test p=0.0063), and in 100 runs (2×50) the
temporal leg was **never** the only leg that found a hit. What it did instead was crowd: an
as-of-recent fact rode into the top slot on the third leg while a two-leg keyword+semantic hit
sat below it. In **window** mode the weight stays at `rrf_w_temporal` — the single paired
win of the weighted arm was a temporal-reasoning question, and window mode is where the temporal
ordering is the answer rather than a vote (O-2). The tie-break is untouched by all of this: it
reads the temporal **position**, not the temporal score, so it still decides an exact tie at
weight 0.

**A weight of 0 is three things and not a fourth (Q8, #297).** A zero-weight leg still runs, so
it still performs its own cut — the as-of trim is the point of the temporal leg and survives the
weight. It still breaks an exact tie by position (O-2). It still appears in a candidate's `legs`,
because that field is discovery (O-4b). What it does **not** do is nominate: a candidate no
VOTING leg found never reaches the ranking, and a candidate a voting and a non-voting leg both
found has an `agreement` of one. Two consequences worth writing down, because both were wrong
once: `capped_legs` is derived from the voting legs only (a full page on a leg that nominates
nothing cannot have shortened the answer, and in point mode the temporal page is full almost
every time), and `agreement` in the diagnostic is the count of VOTING legs — never
`len(legs)`, which counts discovery and grows again when several hits of one axis collapse into
one candidate (O-4b).

**Why the temporal leg breaks an exact tie (P15 O-2).** Symmetric ranks across two legs (keyword
1/2 against temporal 2/1) produce bit-identical sums — `1/61 + 1/62` either way — so the tie is
not an edge case, it is arithmetic. Before the ruling the smaller **uuid** decided, and a uuid is
minted per run: the order was a coin flip between runs of the same corpus. A candidate the
temporal leg never saw now sorts behind one it did.

**Leg attribution belongs to the axis, not to the first winner (P15 O-4b).** When several hits of
one `(subject, predicate)` axis collapse onto a single candidate (below), the survivor carries the
**union** of their `legs`, deduplicated and in leg order. `found by leg X` is a statement about
**discovery**, not about vote weight, so dropping the legs of the swallowed hits would make the
field depend on which hit happened to rank first — it read correctly for years only by accident.
Score, rank and the fusion order stay the first winner's: this is attribution, never re-ranking.

**The candidate is a projection onto the version chain, not the raw hit (P15 R2/R4).** Facts of
one `(subject, predicate)` axis form a chain ordered by `(valid_from asc, recorded_at asc,
id asc)`. A fact's validity ends at its own `valid_until`, else where a materialised closure
(`expired_at`) says so, else at the `valid_from` of the next **strictly later assertion of the
same statement**, else it is open. The chain itself is not stored — it is recomputed per request,
from rows trimmed to `recall_as_of` first, so a question about the past is never answered with a
fact that did not exist yet.

| Mode | What a fact hit becomes |
|---|---|
| point (no window) | the **current** statement of the hit's axis, i.e. the one its closures lead to, carrying its predecessors: the whole chain as `history: [{id, claim, from, until}]` on the record in `recall_diagnostic` and in the dialectic payload, its LAST entry as `previously` in the bundle — in the JSON payload slot and in the rendered text block alike, out of one `history_entries` helper (#296, ruling S6). A CLOSED hit is therefore never a candidate of its own — it is a field on the statement that closed it. Two hits landing on one statement collapse into one candidate, and that candidate carries the **union** of both hits' `legs` (P15 O-4b) |
| window | **every** version stays its own candidate and carries `span: {from, until}` — in a time-range question the versions themselves are the answer, so nothing collapses |
| multivalued axis | untouched: no predecessors at all — no `history` on the record, no `previously` in the payload — every value stands (see below) |

**The supersession unit is the STATEMENT, not the axis (statement identity W2, GitHub #13,
ruling Q1).** A statement is `(canonical_subject, canonical_predicate, canonical_claim)` — the
value is part of the identity, derived by the same generic `params.canonical` binding the other
two dimensions use, with byte identity of the claim as the day-one canonical value. The axis stays
what `build_chains` returns and what the bundle renders: retrieval stays coarse, correctness moves
down. Two rules follow, and everything else about supersession is gone:

* **Order decides only within one statement.** A statement asserted again strictly later closes
  its own earlier assertion — one statement, two assertions, the newer one carries the value.
* **Across statement boundaries only an explicit closure closes anything** (ruling Q2): a write
  that sets `expired_at`/`superseded_by`, produced by the nightly judge (W3, below). `span_end`
  READS that write instead of computing a second answer next to it. Nothing the store can derive
  by itself closes across two values — the bundle shows coexistence until a judgement links two
  statements, which is the harmless direction, and the currency marker below names what IS
  closed.

The measurement behind the change: W1's session guard thawed 109 axes on the eight benchmark
stores, and a dream run under the old rule would then have materialised **928 closures instead of
49**, 636 of them on foresight facts (73 % of all plans), because a bucket axis such as
`planned_activity` (71 values on one axis) counted as one functional relation. The tier-0
foresight leg filters `expired_at is_null`, so each of those closures was an answer the store
would have stopped giving. Scenarios `C9` (replacement), `C10` (re-assertion plus change) and
`C11` (bucket stays open) pin the three relations separately.

**A closure names its author, or it is arithmetic (ruling Q2 guard rail 2).** `facts.closure_source`
is empty on a closure the chain re-derives by itself (a re-assertion) and carries the producer on
an explicit judgement. That distinction is what makes the re-derive safe in both directions: an
unattributed closure — everything the old axis arithmetic left behind — is **withdrawn back to
NULL** by the next re-derive (ruling Q4, the revert path for judgements), and an attributed one is
carried through untouched. Reading a closure needs no author, withdrawing one does.

**The nightly judge is the PRODUCER of those closures (statement identity W3, ruling Q2
option B).** The canonicalisation round carries a third section: every axis with more than one
OPEN statement is laid out with its values and their instants, and the judge answers which of
them are still true and which was replaced by which. Shape and guard rails:

* **Selection.** One entry per STATEMENT, never per row (two assertions of one claim are one
  statement, and the id offered is the assertion still standing). An axis carrying more open
  statements than one page is never shown as a whole axis -- a judge that sees six of seventy
  plans cannot tell it is a bucket -- and since GitHub #66 it is not dropped either but
  **triaged** (next section). Busiest axis first, capped by `canon_max_axes`.
* **Write surface.** Per YES verdict exactly one `update` on `facts`, setting `expired_at`,
  `superseded_by` and `closure_source = judge:<run_id>`. The `where` pins the row to the axis
  the verdict named AND to `expired_at is_null`: a verdict about an axis it was not shown finds
  no row, and an existing closure is never written over. The judge may only CLOSE — no delete,
  no edit of `claim`, `valid_from` or `valid_until`.
* **Refusals.** A verdict without a reason, without a successor, closing a statement with
  itself or naming no axis is dropped. The instant is COPIED by the judge from the payload;
  a garbled copy falls back to the night's own `delta_to`, which keeps a re-run identical.
* **Receipt and revert.** The reason of every closure lands in the `verdicts` payload of the
  run's `consolidation_log` row — the one place this lane quits a dream artefact — and
  `closure_source` names that run id, so a closed fact can always be read back to the sentence
  behind it. The revert is the alias one a dimension over: there is no closure table to delete
  from, so clearing the attribution (`update facts set closure_source = '' where closure_source
  = 'judge:<run_id>'`) plus the next re-derive withdraws exactly one night's judgement.

Pinned by `crates/meclaw-cells/tests/round_2/w3_judge_closures.rs` (free) and the scenarios C12 (free,
judgement handed in, both gate halves) / C13 (`--with llm`, a real judge on one replacement and
one enumeration) / C1 (`--with llm`, the closure on a corpus the extractor minted).

Since W4 the same section is also the REVIEW of the other producer: an axis whose only open
statement sits next to a recently extract-closed one is offered too, with a `closed` list naming
the value, the instant and the `closed_by` batch. The judge may answer `reopenings`, and that
verdict clears the attribution so the re-derive of the same night withdraws the closure. A night
on a store the extractor never closed on builds byte for byte the payload W3 built.

**The axes one page cannot hold are triaged, not skipped (GitHub #66).** The page rule above is
right about the danger and was wrong about the answer: on the track-end corpus it removed 72 of
185 multi-statement axes (39 %) from the round by construction, and those 72 were precisely the
bucket axes the currency question was opened for (`planned_activity`, `plans_to_*`,
`interested_in`, `has_experience`, `uses`, `practices`). Such an axis now leaves the scan as a
candidate in a `paged` section of its own, carrying the number of open statements it holds, and
the ask phase -- where the judged cardinality map is in hand -- decides what it gets asked.
Cardinality first, three outcomes:

| verdict of the RELATION (seed > judged) | what the axis gets |
|---|---|
| `multi`, enumerating | nothing, ever. Values coexist, so there is no closure to make; the constructional hole becomes an explicit judged answer |
| `single`, functional | one PAGE of the currency question a night: the most recent statements, with a `page` object naming `open_statements` and `shown` |
| none yet | no page tonight. The relation is already at the head of the cardinality question (that list is ranked by the busiest axis of a relation, and an over-cap axis is the busiest there is), so the next round knows which of the two rows above it owes this axis |

Three properties make the paging sound without a cursor table:

* **The page is the recency prefix of the OPEN statements**, and closing is the only way to leave
  that set. So every statement that survives a page is still among the most recent open ones and
  is on the next page too -- the current value is carried between pages by the same rule instead
  of by a second mechanism, and a judgement never compares two statements that were not in one
  prompt together. The closures are what advance the window; an axis worn down under the page
  bound becomes an ordinary entry again, with no rule anywhere noticing the transition.
* **The pages come OUT of `canon_max_axes`, never on top of it** (at most
  `canon_max_paged_axes` of the slots), so the night that finally reaches a bucket axis is
  not also the night every payload grows.
* **The judge is told it is looking at a page**, in a paragraph that renders only on the nights
  that carry one (the GitHub #69 section rule) and declares no new answer key. Without that
  sentence the page would be exactly the blind truncation the old rule refused to perform.

The coverage is stated in the run receipt, in the same `verdicts` payload the closures land in:
`pages` names how many over-cap axes the night saw, how many enumerate (answered for good), how
many still owe a cardinality verdict, and per page what it showed and what it left behind. It is
written by the ASK rather than by a verdict, so a night whose judge never answered still says
what it put in front of it. Pinned by `crates/meclaw-cells/tests/misc_1/f5_bucket_axes.rs` (free, 16
cases) and the scenario C21 (free, four over-cap axes and two rounds).

**The round is a SECOND model call, and the books say so (GitHub #64).** A night that runs the
canonicalisation round calls two models -- the dreamer and the judge -- and until 0.3.1
`consolidation_log.llm_calls` reported 1 for both of them together. The lane now writes one
receipt per model call into `scratch` under the run key (`kind = 'llm-call'`, the usage read off
`hop.tokens_prompt` / `hop.tokens_completion` of the reply that carried it), and the close counts
them into `llm_calls` and sums them into `tokens_prompt` / `tokens_completion` on the same row.
Three properties keep the number honest:

* **Every exit of the round books its call**, the two that skip it included: a judge that errored
  or answered in prose was asked, answered and billed.
* **Tokens nobody reported stay NULL**, never 0 -- the rule GH #9 wrote for the embedding lane one
  lane over. A booked zero cannot be told apart from a call that really was free, and in the free
  scenario suite every model reply is injected and reports nothing at all.
* **One row per call, never an incremented counter**, so a crashed night that is re-run books what
  it really cost instead of what one pass costs. Embeddings are not in this row on purpose: the
  backfill leaves the lane *after* the run closes, and its tokens are accounted in the message log
  where GH #9 put them.

Pinned by `crates/meclaw-cells/tests/misc_1/f3_run_books.rs` (free) and the scenario `C5`.

**The backfill enters the store through a door of its own (GH #1727).** It leaves with the closing bundle,
at the far end of the night's one trace, and is up to nine store round trips (the queue, the owners, the
texts of each owner kind, the send) before `./embed` takes the batch. A night with a judge round reached
that bundle with 12 of its 63 routing decisions left, and the store's last answer died as `ttl_expired`:
the queued rows waited for a night that never had the budget. So the backfill's first op travels on
`dbackfill` instead of `dstore`, and that lane's `./dream-glue -> ./store` edge restores the budget
(`modifier.restore_ttl`, a door of the seam table in `docs/meclaw-overview.md` § Edge model). The
restored budget cannot loop: each phase of the backfill answers with the next one on `dstore`, the last
leaves for `./embed`, none of them sends `dbackfill` again, and nothing on the way back from the store or
the embedder restores; only the next night, a new strike of the clock, opens the door again. Pinned by
`crates/meclaw-cells/tests/memory/gh1727_a_dream_pass_reaches_the_store.rs` and the seam row in
`gh929_every_restoring_edge_sits_on_a_seam`.

**The night's model call is a door too (GH #1727, review M4).** `./dream-glue -> ./dreamer` (`dream`)
restores the budget: the night of the finding spent 51 of its 63 routing decisions from the strike to its
closing bundle, over the seam table's cap of 47, and the store round trips behind the verdict are the
longest stretch of it. The scope read sends the call once a night, nothing behind the verdict sends it
again, and the dreamer's answer goes back without restoring, so only the next strike opens the door again.

**And the same closing phase sweeps the lane scratch (GH #375).** Its op list is five entries
long: the supersession the arithmetic already emitted, the belief upserts, the embedding
backfill, **the sweep**, the books. `scratch` and `recall_scratch` are the parking places every
glue lane carries state across a store round trip in, and until now nothing ever removed a row
from either — the only `delete` in the whole hive stood on `predicate_cardinality`, which is a
re-judgement and not lane state. Both grew monotonically with the traffic, and since `3.0.0` one
closed **session** parks four rows plus the meeting that reads them back, so the growth was per
conversation rather than per batch. The night is the sweeper because the night is the one lane
with a clock, a window and a receipt.

* **Two ops, both bounded**: `delete from scratch where created_at < cutoff` and the same on
  `recall_scratch`, with `cutoff = delta_to − scratch_ttl_days` days. Nothing else is ever
  named — no memory table, no provenance, no durable row. The No-Delete policy keeps standing
  where it belongs, and these two tables are transient by their own definition. The marker row of
  `./entity-glue` (`entity-glue:graph`, GH #1057) carries no `created_at`, so neither op ever names it.
* **The cutoff comes from `delta_to`, never from the clock**, like every other value a dream run
  writes — so a replayed window deletes the same rows. A window end this lane cannot parse sweeps
  **nothing**: an empty cutoff would render as an empty `where`, and a delete without a `where` is
  a table drop with extra steps.
* **It cannot break the close pass's meeting**, which is the one read that looks like it might.
  That read orders `created_at desc` and takes the FIRST row it sees per kind, so it consumes the
  **newest** parking — the head of an ordering a cutoff only ever cuts the tail of. Everything
  still in reach of a lane is younger than the cutoff by orders of magnitude.
* **It runs where the run closes**, so a night that never reached its apply phase (a dreamer that
  failed, a window already consolidated) sweeps nothing and the next night does it instead. The
  window is generous enough that a skipped night costs a day of rows, not a lane.

Pinned by `crates/meclaw-cells/tests/misc_3/gh375_the_night_sweeps_the_scratch.rs` (free).

**A night describes the questions it HAS (GitHub #69).** The round stays one call carrying every
question the night asks -- the sections give each other context and splitting them would buy the
same answers twice. What the night no longer does is describe a question whose data section is
empty. The payload has left an empty section out since W5; the instructions were rendered whole
regardless, so a store with nothing to canonicalise still bought the full block (8.3 kB, about
9.9 k prompt tokens on the busiest night of the statement-identity track) every single night. Now
one set of question names is derived once in `canon-ask` and decides three things at the same
time: whether there is a call at all, which paragraphs are rendered, and which keys the answer
shape declares. A night whose only open question is a relation's cardinality carries 1.8 kB.

| instruction section | data section | answer keys |
|---|---|---|
| `1. predicates` + core vocabulary | `predicates` (two or more relations) | `predicates` |
| `2. entity_pairs` | `entity_pairs` | `entities`, `different` (dimension `subject`) |
| `3. axes` | `axes` | `closures`, `reopenings` |
| `5. same_value` | `axes` | `same_value`, `different` (dimension `claim`) |
| `4. cardinality` | `cardinality` | `cardinality` |

Three rules keep the shrinking honest. **A constraint lives with the question whose answers it
guards** — "do not merge two quantities" with the rewordings, "do not close an enumeration" with
the currency question, "names are verbatim" with the entity pairs; the two questions that
constrain each other across the boundary read the SAME section (`axes` carries 3 and 5), so they
are never rendered apart. **The numbering is fixed** — a question is `3.` on every night it is
asked, so no cross reference between the questions can go stale and a shrunken block describes the
same five questions the full one does. **A night with all five sections renders byte for byte what
it rendered before**, which is what lets "same verdicts as before" be pinned without buying a
model. Pinned by `crates/meclaw-cells/tests/misc_1/f4_night_questions.rs` (free) and the scenario pair
`C19` (full night, invariance) / `C20` (quiet night).

**Coexistence makes an axis multivalued, for good (P15 O-1 + O-3, guarded since W1).** Two facts
of one axis that start at the *identical* `valid_from` **and arrived in two different sessions**
are coexisting values, not a change: `has_child Robin` does not end because `has_child Sam` was
stated in another conversation on the same day (names generalized from the original run).
Cardinality is therefore LEARNED from the data and
the verdict is monotone: once an axis has shown coexistence anywhere in its chain, it counts as an
**enumeration** from then on (`axis_is_multivalued`). Since W2 that verdict is a PRESENTATION
tie-breaker and nothing more — it answers whether an axis has a "current value" to collapse a hit
onto at all, and an enumeration has none, so every hit of one stays its own answer with no
predecessors. It no longer derives or blocks a single closure, which is what makes a wrong
cardinality verdict harmless: it can fail to mark an outdated value, it can no longer end a true
one.

**The session guard is the half the data forced (statement identity W1, GitHub #13, ruling Q3).**
Until 0.2.0 the identical instant was enough on its own, and the 0.2.0 P8a run measured what that
costs: a benchmark corpus stamps one instant per *session* and a live lane stamps one per *turn*,
so two facts extracted from ONE conversation are indistinguishable from two values that genuinely
started together. 143 of 187 multi-version axes were classified as enumerations that way, at least
103 of them by this rule alone, and their version chains never fired again. Since W1 the evidence
must cross a session boundary. The origin is read from `facts.session_id`, a column the write path
stamps from the episode a fact was extracted from: the store has no joins, and asking `episodes`
per axis would put a round trip on every recall. A fact without a session (a row from before the
column) proves nothing, which is the conservative direction: the error moves from "keeps an
outdated value" to "fails to mark one", and the seeded list stands in front of the rule for the
cases learning structurally cannot see. Scenario `C7` pins both directions in one store.

**Since 0.2.0 P2 cardinality is also SEEDED** (ruling Q4, the interim for the statement-identity
issue): a canonical predicate on the `CORE_MULTI` half of `predicate-core.json` counts as an
enumeration from its FIRST value, before two values ever coexisted in a write. That is the case
learning structurally cannot see — `has_child` whose second value arrives strictly later — and
before the seed the second child ENDED the first, which is a wrong answer rather than a missing
one. The list is keyed on the canonical predicate, which is why canonicalisation had to land
first: cardinality is a property of the relation, not of a spelling. Scenario `C3` pins both
directions in one store (enumeration coexists, judged closure on the single-valued axis still
fires). The residual gap the seed was an interim for — a multivalued predicate that is NOT on the
list and never coexisted used to supersede — is closed by W2: a different value is a different
statement on any axis, listed or not.

**And since W5 it is also JUDGED (GitHub #13, ruling Q3 option C).** The read stack has three
sources with a fixed precedence — **seed > judged > learned-with-session-guard** — and the middle
one is a small table, `predicate_cardinality (canonical_predicate, verdict, source, decided_at)`.
The nightly round offers the relations whose axes carry more than one open value, leaving out the
ones the seed list owns and the ones it has already decided (so the budget always reaches
something new); a verdict becomes one attributed row, `source = judge:<run_id>`, and the sentence
behind it lives in the run receipt under the same run id. `source` is not decoration: ruling Q3
asks that "why does this axis enumerate" be answerable from the data, and one night is reverted
with one `delete` on that string plus the next re-derive. The seed precedence is enforced at the
WRITE end as well — a verdict about a seeded relation is refused, so a store can never hold a row
that contradicts the authority. The read path fetches the map as a LEG of the hydration fan
(`t1-hyd-card`), fired together with the axis page, so the verdict costs an op and not a hop on
the lane that runs while somebody is waiting. What it decides is still only presentation (W2's
rule stands: no closure is derived from it), which is exactly why it may be a judgement at all.
Pinned by `crates/meclaw-cells/tests/round_2/w5_judged_cardinality.rs` and the scenario `C16` (free): two
identically built axes, one closure each, and the cardinality verdict as the only difference
between them.

**The fallback is a candidate without predecessors, never a lost candidate.** If the axis select
was truncated (`tier1_axis_limit`) or carried no matching `(subject, predicate)` pair, the
hit is delivered as it came — `history: []` on the record, and therefore no `previously` key in
the payload. Losing a candidate would be the worse failure.

**A superseded candidate says so on its own line (statement identity W1, GitHub #13, ruling Q6).**
`previously:` says what a candidate REPLACED; the inverse was missing, and the P8a run measured
the price: its one wrong judged answer had both values in the bundle, the superseded one ranked
first, and nothing marking it. A candidate whose statement the store has closed therefore carries
`superseded: <newer claim>` in the JSON and ` (superseded by: <newer claim>)` in the rendered text
and ` (superseded: yes)` when the axis page does not carry the successor, which is the honest form
for a closure whose replacement is out of reach. Three properties keep it narrow:

* **It reads the STORED columns**, `expired_at`/`superseded_by`, i.e. what a dream run
  materialised. That is what makes it the inverse of the read-time `previously:`, and what will
  let a judged closure (W3) show up here without a second mechanism.
* **A closure in the future of the read instant has not happened yet.** As-of questions keep spec
  D.5: the annotation never leaks the existence of a value that did not exist at the time asked.
* **Nothing is dropped and nothing is re-ranked.** A superseded value stays a candidate of the
  bundle (a question about what changed needs it, and hiding it would hide the store's own
  uncertainty), the `superseded` key is absent on an open statement, and a line without it renders
  byte for byte as before. Demoting closed
  statements below open ones within an axis is a *ranking* change and a separate package.
  Scenario `C8` pins both modes of one axis.

**Verbatim repetition is one line, not N slots (0.2.0 P6, GitHub #15).** The fusion cut gives
episodes a bounded share of the bundle; inside that share a question asked five times used to
take five slots holding one string. Episode candidates whose content is EXACTLY equal after
normalisation therefore collapse into a single line at emit time. Three properties make that
safe to read:

* **The key is the store's own normal form** (`normalize_text`, the pinned twin of
  `crates/meclaw-cells/src/store/query/normalize.rs`): case fold, Latin-1 composition,
  whitespace collapse — the same statement about identity the canonicalisation round makes, and
  nothing beyond it. Two questions that merely look alike stay two lines.
* **The slot is the best-ranked copy's, the wording is the newest copy's.** Rank, score and the
  fusion order are untouched (this is presentation, never re-ranking), and the legs of the
  swallowed copies are merged into the survivor exactly like the axis collapse does (O-4b). The
  line then carries `seen: N` in the JSON and ` (seen: N)` in the rendered text; a line that
  never repeated renders byte for byte as before.
* **Nothing is deleted.** Level 0 stays append-only — all N rows remain in `episodes` and remain
  retrievable. The collapse lives in the bundle and nowhere else, which is why it needs no
  identity judgement about the episodes themselves.

**Duplicate episodes fold in the query legs (GH #691, since 3.4.1).** The collapse above runs
after the fusion, and by then the copies have already spent a leg. Measured live: a question asked
ten times lay in the store as ten episodes, they were its own nearest neighbours, and the semantic
leg spent its whole page of `tier1_leg_limit` on episodes, ten of them byte-identical — not one
fact reached the leg. So the keyword episode page and the semantic leg now fold their own page by
the same normal form: one rank position per normal form, at the best rank, represented by the
NEWEST copy; the other copies travel with it as `copies`, united over every leg, so the line still
says ` (seen: N)` truthfully. `copies` is bookkeeping and reaches neither the payload nor the
diagnostic record, which carries the count. The semantic leg asks `similar` for `2 ×
tier1_leg_limit` rows — derived, not a knob — so a fold has something behind the page to move up,
and cuts back to `tier1_leg_limit` after gate, floor and fold. The same room serves the audience
gate: a row it removes from the first page is now replaced from behind the page as well, so the
leg comes back short under the gate less often than it did (GH #297's meaning of "short" is
unchanged). Its episode companion page carries what the fold reads, the content's normal form and
the recency that picks the representative; parked in `recall_scratch`, that is up to
`2 × tier1_leg_limit` episode contents for the length of one recall, swept nightly with the rest
of the lane state (GH #375). An episode without content has no normal form and never folds.

**Degradation is arithmetic, not a special case.** An empty leg contributes no term, so a dead
embedder makes the fusion mathematically identical to a three-leg fusion. The query lane of
`embed` therefore *always answers* — with a vector or with `degraded: true`. Silence would hang
the fan-in forever, which is exactly why the write lane's "stay silent on failure" rule is NOT
mirrored on the read side.

**Known limitation — the byte-identical promise holds only modulo the remote embedder.** The read
path is deterministic end to end, but the query VECTOR is not: measured on the LongMemEval mid
stage (2026-08-11), one identical query text produced **2 distinct vectors and 3 distinct semantic
orderings across 8 recalls**. The provider is the source (batching / hardware non-determinism), so
"same `cell.db` + same request ⇒ byte-identical bundle" is exact with a dead or local embedder and
approximate with a remote one. Registered in `docs/defer-register.md`, not worked around here.

**Cross-model invariant.** `similar` is never called without a `model_id` filter, and the value
comes from `emb_models` where `active = 1`. No active generation, or no query vector, means an
**empty** semantic leg — never an unfiltered ranking across embedding generations. Proven with
two generations of different vector length in one `cell.db`.

### Rotating the embedding model is an OPERATOR job, and the template will not do it for you

`emb_models` is a **seed** table: `seed/emb_models.jsonl` is loaded once, when the store cell
first creates its `cell.db`, and never again. Changing `MEMORY_EMBED_MODEL` on a running colony
therefore changes which model new vectors are COMPUTED with and changes nothing about which
generation the read path SELECTS: `active = 1` still names the old `model_id`, so the semantic leg
goes on filtering for the old generation and never sees a single new fact. There is no error and
no log line — the leg simply answers with the vectors it is allowed to see, and keyword, graph and
temporal quietly carry the recall. The nightly backfill does not rescue it either: it re-embeds
rows `where status: "queued"`, and the existing rows are `ready`.

Three store ops, in this order, are the rotation:

```jsonc
// 1. register the new generation (dim MUST match MEMORY_EMBED_DIM)
{"operation": "insert", "table": "emb_models",
 "row": {"model_id": "<new>", "provider": "openai-compatible",
         "endpoint_ref": "MEMORY_EMBED_ENDPOINT", "dim": 1024, "active": 1,
         "created_at": "<now>"}}

// 2. retire the old one -- exactly one generation is active at a time, because
//    the read path filters on `active = 1` and two actives is an unfiltered
//    ranking across generations, the one thing the invariant above forbids
{"operation": "update", "table": "emb_models",
 "set": {"active": 0}, "where": {"model_id": "<old>"}}

// 3. hand the whole standing corpus back to the backfill
{"operation": "update", "table": "embeddings",
 "set": {"status": "queued"}, "where": {"model_id": "<old>"}}
```

Between step 2 and the end of the backfill the semantic leg is **empty**, not wrong — the other
three legs answer, which is the same degradation as a dead embedder. Order matters: retiring the
old generation before registering the new one leaves the memory with no active generation at all
for as long as the gap lasts.

`embeddings.binarization_version` is written on every row and **read nowhere** today. It exists so
that a future change to the packing can be told apart from the vectors already stored; a filter on
it would be additive, and until one exists a rotation is identified by `model_id` alone.

### Backfilling the episodes of a hive older than GH #519

Until `memory-hive@3.1.0` only facts were embedded, so the semantic leg of the tier-1 fan could
only ever return facts — and an episode is raw conversational text, exactly the material a lexical
index is worst at. `./writer` now mints a queued `embeddings` row beside every episode it writes
and sends the turn's text straight to `./embed`, so a hive grown from 3.1.0 needs nothing here.

A hive that already holds episodes has to mint the missing rows once. That is a **store op**, not
a script: the nightly chain in `./dream-glue` fills every `status: "queued"` row it finds, of
either owner kind, so minting the rows IS the backfill and the night is what pays for it.

```jsonc
// one row per episode that has none, minted through the hive's own store lane.
// `blob` stays NULL and `status` stays `queued`: that pair is precisely what the
// nightly backfill selects, and what makes a repeat run a no-op rather than a
// second charge.
{"operation": "insert", "table": "embeddings",
 "row": {"id": "<uuid>", "owner_table": "episodes", "owner_id": "<episode id>",
         "model_id": "", "dim": 0, "binarization_version": "", "blob": null,
         "status": "queued", "created_at": "<now>"}}
```

Two properties are worth stating, because both are what keeps this safe to run against a live
memory. The insert touches no episode, no fact and no index — it adds rows to a table whose only
reader is the semantic leg, and a queued row with a null blob is invisible to that leg
(`status: "ready"` is part of its filter). And it is idempotent by *selection*, not by the store:
minting a second row for an episode that already has one costs a second embedding, so the id set
is taken from `episodes` minus the `owner_id`s already in `embeddings`.

The cost is one embedding call per episode, once. The fill then runs on the next nightly firing,
along with every fact whose own embedding never landed.

**The gap statement is enforced, not hoped for.** `recall` parses the dialectic answer; if the
`gap` field is missing or the answer is not JSON, the answer is still delivered but carries
`gap_missing: true` in the body and `hop.gap_missing='1'`. A provider error downgrades to the
tier-1 candidates with `hop.tier_downgraded='1'` — never silence.

**No gates, no guard rows** (GH #418). There were three — the semantic join, the main fan-in and
the hydration fan-in, each running the P2 collector protocol
(`insert → select → guarded update → select → fire`) on its own guard row (`qvec`, `kw-ep`,
`fused`). All three are gone, and so are the rows: the trailing `select` of a bundle elects the
same hop for free, because the `store` runs a bundle's ops in order over its one connection.
Explicitly withdrawn: **nothing on the tier-1 read path writes or reads `fired` any more.**

Cost: a tier-1 recall is **six** store round trips, seven when the graph leg has nodes to join
(GH #520) — see [And six for tier 1](#and-six-for-tier-1-gh-418-seven-when-the-graph-leg-joins-gh-520).

## Temporal questions — what is answerable, and what is not

Three shapes are answerable, and they differ only in what the caller puts in the hop:

| Question | Hop | What comes back |
|---|---|---|
| "what does Alex use?" (now) | `recall_as_of: ""`, both window keys `""` | the current fact of each axis, with the claim it replaced attached — one entry as `previously` in the JSON payload slot and the same one entry in the rendered `(previously: …)` annotation beside it, and the full `history` records in `recall_diagnostic` |
| "what did he use in May?" (an instant) | `recall_as_of: "2026-05-01T00:00:00Z"`, both window keys `""` | the chain trimmed to that instant first — the answer is what was true THEN, not what is true now with a date attached |
| "what did he use between March and now?" (a range) | `recall_window_from` + `recall_window_to` both set | every version whose derived span intersects the window, newest validity first, each with its own `span` |

**"And what was it before?" is a field, not a second query.** The predecessor travels with the
current candidate — one entry as `previously` in the JSON payload slot and the same one in the
rendered text block beside it, the full `history` records in `recall_diagnostic` — so
the change is answerable from one recall, which is the whole reason supersession moved to read
time.

What is deliberately **not** answerable:

- **Ablaut and other irregular morphology.** `ging`/`gehen` still do not meet. Since 0.2.0 P3 the
  index and the query both run through the `meclaw_stem_v1` tokenizer, so regular inflection DOES
  meet in both directions (`lieblingseditoren` reaches `lieblingseditor`, `editors` reaches
  `editor`) — but the stemmer is a conservative SUFFIX stripper by ruling Q6, and a vowel change
  inside the stem is out of its reach. A lexicon or a full Snowball would be the next step, and
  the ruling deliberately did not take it: over-stemming German compounds costs more than these
  forms are worth.
- **A window in tier 0** — but no longer in silence (0.2.0 P7, GitHub #16). Tier 0 has fixed legs
  (session episodes, active beliefs, open foresight) and no temporal leg to cut, so a COMPLETE
  window cannot be honoured there. It is now stated instead of dropped: the bundle carries
  `window_ignored: {from, until}`, the rendered text block carries a
  `- window_ignored: <from> -> <until>` line, and the hop carries `window_ignored = "1"`. Without
  a window none of the three appears. Deliberately NOT a reject (callers send the keys on every
  hop by contract) and NOT an auto-upgrade to tier 1 (that would change the cost of a request
  unannounced). If the question has a time range, ask tier 1 or 2.

## Idempotency

| Mechanism | Where |
|---|---|
| `claim_hash = sha256(episode_id\|subject\|predicate\|claim)[:16]`, filtered before insert | inline extraction |
| guarded `update … set {status:'inline'\|'nothing'\|'close'} where {episode_id in …, status:'pending'}` | the coverage guard (#52, #298, #300) -- the annotation of a turn settles that turn's row, and the value names the reader: `inline` when the front model's block carried content, `nothing` when its verdict was an honest empty one, `close` when the annotation came from the close pass. Guarded on `pending`, so re-running the same annotation moves nothing a second time and a settled row keeps the verdict that settled it |
| guarded `update … set {status:'close'} where {session_id, status:'pending'}` | the close pass's sweep (#300) -- the second writer of `status`, and the last one: when a pass finishes a session it settles the rows of that session nobody ever annotated. Both writers guard on `status:'pending'`, so whichever lands first wins and neither overwrites a settled row; the two are the ONLY writers besides the enqueue (no claim, no gate, no recovery sweep survived #298), which is what keeps `pending` readable as exactly one thing -- a turn nobody has answered for yet |
| `select episodes where {session_id, sender in ['user','peer','assistant']} order by recorded_at desc limit 32` | the inline BIND -- the turn a block that names none is speaking for, and since the #849 follow-up the turn of each participant a fact names as its `source`. The `assistant` rows are only the boundaries of what was answered. `sender` is what makes it deterministic: the answer's own episode is written by the same per-turn lane, concurrently, so "newest episode" would be a race and "newest turn somebody else spoke" is not. Since 3.5.0 a `peer` turn is one of them ([#849](https://github.com/mmeyerlein/meclaw/issues/849)) |
| `select episodes where {channel, session_id != <the block's session>, recorded_at >= now - generation_idle_ms, sender in ['user','peer','assistant']} order by recorded_at desc limit 32` | the second page of the inline BIND, read once when the session page holds no `user`/`peer` turn (never for a close pass): the room inside the session-keeper's idle window. Bound is only the room's open generation of the block's round, the generation of the newest turn of a person; a newer turn of another round means that generation was sealed. A duplex call's delegation travels under the call id and finds its person's turns only here. Since 3.11.2 ([#1042](https://github.com/mmeyerlein/meclaw/issues/1042)) |
| the trailing `select recall_scratch` of a parking bundle | the exactly-once election of the tier-1 read path. Of two hops that park concurrently exactly ONE reads a complete set, because the `store` is stateful and a bundle is one message — and a leg that arrives TWICE is a duplicate, not a complete set, so it parks (loudly, on stderr) instead of emitting a second time. **Explicit withdrawal (GH #418):** the guarded `update recall_scratch set fired=1 where {request_id, leg, fired:0}` this row used to describe no longer exists, and no read path writes or reads `fired`. Tier 0 has had no gate to guard since 2.3.4 — see [One round trip for tier 0](#one-round-trip-for-tier-0-gh-295) |
| window guard on `(delta_from, delta_to)` and on `run_id` | dream lane, stage 2 |
| two `limit 1` reads on `facts` (`recorded_at > delta_from`, then `expired_at > delta_from`) before the dreamer | dream lane, the change gate ([#857](https://github.com/mmeyerlein/meclaw/issues/857)): nothing moved, no model call, the window still advances |
| `set_alias` upserts on the alias, `reject_pair` upserts on the ordered pair, `canonicalize` reports only the rows that MOVED | canonicalisation round — re-judging a pair writes no second row, and a second run over unchanged data reports 0 |
| every dream write derives its timestamp from `delta_to`, belief ids from `sha256(holder\|statement)` | dream lane, stage 3 — replay is byte-identical |
| `max_concurrency: 1` on `extract-glue`, `dream-glue`, `recall`, `porter` | serialises the read-modify-write handlers (a `code` cell is a stateless dispatcher and would otherwise run them in parallel). `embed` is the one glue cell that is deliberately **not** serialised (`max_concurrency: 4`): it writes one column of one row per message and holds no chain state between them |

Missed timer firings are **never** replayed. They do not need to be: the next run's window
starts at the last completed `delta_to`, so a skipped night is covered automatically.

## Gate runbook

All commands from the repo root, binary `target/debug/meclaw`. The probe harness lives in the
maintainers' workshop tree (`workshop/fixtures/positive/memory-hive-probe`, not part of the
published repository) and is two cells around the hive: `anchor` mints the hop headers of every
port, `capture` is the terminal receipt sink. Rebuild it from the mutation below — the runbook
is reproducible against any colony root that carries those two cells.

```bash
# --- G1: validate (against a root no daemon has touched) -----------------
target/debug/meclaw --validate --root workshop/fixtures/positive/memory-hive-probe \
  --templates templates ; echo "exit: $?"        # 0

# --- Prepare a run colony ------------------------------------------------
RUN=workshop/workspace/p2-run
rm -rf $RUN && cp -r workshop/fixtures/positive/memory-hive-probe $RUN
# THREE variables have no default and must be present, or the instantiation rejects
# env_var_missing (negative fixture memory_hive_env_missing pins exactly that).
printf 'MODEL_CLOSER=dummy/close\nMODEL_DREAMER=dummy/dream\nMODEL_DIALECTIC=dummy/dialectic\n' > $RUN/.env
target/debug/meclaw --root $RUN --env $RUN/.env --templates templates \
  --daemon --api 127.0.0.1:7792 &

# --- G2: boot smoke ------------------------------------------------------
curl -s http://127.0.0.1:7792/health                      # ok
curl -s http://127.0.0.1:7792/colony/templates | grep -o memory-hive

# --- G3: instantiation + liveness, ONE mutation --------------------------
curl -s -X POST http://127.0.0.1:7792/colony/mutations -H 'Content-Type: application/json' -d '{
 "scope":"/","ctx":{},"diff":{
  "add_nodes":[{"name":"memory","template":"memory-hive"}],
  "add_edges":[
   {"from":"./anchor","to":"./memory","condition":"has(hop.route) && hop.route == \"write\"",
    "modifier":{"set_hop":{"route":"'"'"'in_episode'"'"'"}}},
   {"from":"./anchor","to":"./memory","condition":"has(hop.route) && hop.route == \"recall\"",
    "modifier":{"set_hop":{"route":"'"'"'in_query'"'"'"},
     "set_context":{"recall_query":"hop.recall_query","memory_tier":"hop.memory_tier",
     "recall_as_of":"hop.recall_as_of","recall_window_from":"hop.recall_window_from",
     "recall_window_to":"hop.recall_window_to"}}},
   {"from":"./anchor","to":"./memory","condition":"has(hop.route) && hop.route == \"inline\"",
    "modifier":{"set_hop":{"route":"'"'"'in_remember'"'"'"}}},
   {"from":"./anchor","to":"./memory","condition":"has(hop.route) && hop.route == \"close\"",
    "modifier":{"set_hop":{"route":"'"'"'in_remember'"'"'"},
     "set_context":{"close_pass":"'"'"'1'"'"'"}}},
   {"from":"./memory","to":"./capture","condition":"has(hop.route) && hop.route == \"bundle\""},
   {"from":"./memory","to":"./capture","condition":"has(hop.route) && hop.route == \"reject\""}]}}'
curl -s http://127.0.0.1:7792/colony/registry     # 13 hive cells active; clock Awake
```

`store`, `closer`, `dreamer` and `dialectic` show `active=true` + `NotYetSpawned` — that is
the correct hot/cold PASS form for stateful cells, they wake on first delivery. Only the
long-running `clock` must be `Awake`.

**G4** — two negative fixtures in the same workshop tree pin the rejection paths:
`memory_hive_env_missing` (`env_var_missing`; the four no-default variables) and
`memory_hive_unknown_port` (guards against naming a cell of the hive from outside — `./memory/decay`;
under the seal every such endpoint is refused, whether the cell exists or not). Both are one-line
variations of the positive root above.

## Probe sequences

The harness drives every seam with one control JSON posted as a user turn, so **no probe needs
a live LLM**. The full build receipt of the template (commands + observed output of every probe)
is a maintainers' process paper and is not part of the published repository.

```bash
POST() { curl -s -X POST http://127.0.0.1:7792/messages -H 'Content-Type: application/json' -d "$1" >/dev/null; }
DB=workshop/workspace/p2-run/main/memory/store/cell.db
DUMP() { python3 - "$DB" <<'PY'
import json,sqlite3,sys
c=sqlite3.connect("file:%s?mode=ro"%sys.argv[1],uri=True); c.row_factory=sqlite3.Row
MEM=("episodes","facts","topics","entities","entity_edges","beliefs","embeddings",
     "emb_models","consolidation_log","skills")
print(json.dumps({t:sorted(json.dumps(dict(r),sort_keys=True) for r in c.execute('select * from "%s"'%t))
                  for t in MEM}, indent=1, sort_keys=True))
PY
}

# write a turn, then recall it
POST '{"target":"/anchor","headers":{"session_id":"s1","turn_id":"t1"},"body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"write\",\"content\":\"Alex isst ketogen.\"}"}]}}'
POST '{"target":"/anchor","headers":{"session_id":"s1"},"body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"recall\",\"query\":\"was isst alex\",\"tier\":\"0\"}"}]}}'
curl -s 'http://127.0.0.1:7792/colony/messages?to_path_prefix=/capture'   # the bundle

# inline ingress: valid / garbage / duplicate
POST '{"target":"/anchor","body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"inline\",\"payload\":{\"facts\":[{\"episode_id\":\"<id>\",\"subject\":\"user:alex\",\"predicate\":\"diet\",\"claim\":\"isst ketogen\",\"fact_kind\":\"world\",\"confidence\":85}]}}"}]}}'
POST '{"target":"/anchor","body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"inline\",\"payload\":{\"facts\":[{\"nonsense\":true}]}}"}]}}'

# canonicalisation round: hand a judgement in instead of buying one (0.2.0 P5)
POST '{"target":"/anchor","body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"judged\",\"run_id\":\"<uuid>\",\"to\":\"2026-08-12T03:00:00Z\",\"judgement\":{\"predicates\":[{\"alias\":\"Lieblingseditor\",\"canonical\":\"favorite_editor\"}],\"entities\":[{\"alias\":\"user:u1\",\"canonical\":\"user\"}],\"different\":[{\"dimension\":\"subject\",\"left\":\"site:alpha1\",\"right\":\"site:alpha2\"}]}}"}]}}'

# close pass: hand the verdict in instead of buying one (W5, #300)
# The port edge stamps close_pass='1', which is the ONE thing that lets `shown`
# park the window every `replaces` is checked against -- edge truth, never a body
# claim. Same validator and same apply phase as any annotation block.
POST '{"target":"/anchor","headers":{"session_id":"s1"},"body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"close\",\"payload\":{\"facts\":[{\"episode_id\":\"<id>\",\"subject\":\"user:alex\",\"predicate\":\"diet\",\"claim\":\"isst seit Juli ketogen\",\"fact_kind\":\"world\",\"confidence\":90,\"replaces\":\"<fid>\"}],\"shown\":[{\"subject\":\"user:alex\",\"predicate\":\"diet\",\"statements\":[{\"id\":\"<fid>\",\"claim\":\"isst ketogen\",\"since\":\"<ts>\",\"last_asserted\":\"<ts>\"}]}]}}"}]}}'
# the same block WITHOUT `shown`: the closure is dropped, the fact is still minted
POST '{"target":"/anchor","headers":{"session_id":"s1"},"body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"inline\",\"payload\":{\"facts\":[{\"episode_id\":\"<id>\",\"subject\":\"user:alex\",\"predicate\":\"diet\",\"claim\":\"isst seit Juli ketogen\",\"fact_kind\":\"world\",\"confidence\":90,\"replaces\":\"<fid>\"}]}}"}]}}'

# dream lane: same window twice -> identical memory state
POST '{"target":"/anchor","body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"dream\",\"run_id\":\"<uuid>\",\"to\":\"2026-08-07T20:00:00.000000Z\"}"}]}}'
POST '{"target":"/anchor","body":{"messages":[{"origin":"user","type":"text","text":"{\"probe\":\"verdict\",\"run_id\":\"<uuid>\",\"to\":\"2026-08-07T20:00:00.000000Z\",\"verdicts\":{\"supersede\":[{\"old_fact_id\":\"<fid>\"}],\"beliefs\":[{\"holder\":\"self\",\"statement\":\"...\",\"confidence\":75}]}}"}]}}'
DUMP > /tmp/dump1.json   # replay both, then DUMP > /tmp/dump2.json; diff must be empty
```

`DUMP` covers **memory state**. The lane bookkeeping tables (`scratch`, `recall_scratch`,
`pending_extraction`) are append-mostly *inside* their retention window — a replayed run stages
its payload again — so they are explicitly *not* part of the replay claim. The claim is: **a
replay changes no memory.** Since GH #375 the first two are also not append-*only*: the nightly
run deletes what is older than `scratch_ttl_days`, which is lane state and never memory.
`pending_extraction` is deliberately left alone — it is an exception list with a defined meaning
per row, not lane scratch.

## P3 migration (store query layer)

Three reads moved from "fetch everything, filter in python" to store predicates:

| Lane | Phase | Now |
|---|---|---|
| `recall` | `leg-episodes` | `order_by recorded_at desc, id asc` + `limit` |
| `recall` | `leg-beliefs` | `where {holder, active: 1}` + `order_by updated_at desc, id asc` + `limit` |
| `recall` | `leg-foresight` | the as-of predicate: `expired_at is_null` + `valid_until or_null gt now` + `order_by/limit` |
| `dream-glue` | `scope` (both call sites) | `expired_at is_null` + `recorded_at lte delta_to` |
| `dream-glue` | `sup-scope` → `sup-axes` | live axes, then those axes WHOLE via `canonical_subject in [...] + canonical_predicate in [...]` (0.2.0 P2/P4) |
| `dream-glue` | `embed-facts` → `embed-owners` | reads the queue back and looks up only its owners via `id in [...]` |
| `extract-glue` | `vocab-fetch` → `vocab` (GH #68) | the axis hint as a store-side `distinct` + `order_by`/`limit`; the window as a recency page that picks the axes and a second, axis-major read that fetches them whole |

**Supersession is materialised, not judged here (P15 R9, narrowed by W2).** `dream-glue` does not
read `supersede` from the dreamer's verdict; it rebuilds the `(canonical_subject,
canonical_predicate)` chains itself and writes the AUTHORITATIVE state of the two closure columns
per fact, from two sources in this precedence: an explicit closure that names its author (carried
through unchanged -- a judgement is reverted by withdrawing it, never by out-computing it), then a
strictly later re-assertion of the same statement.
Everything else becomes `(NULL, NULL)`, which is how ruling Q4's withdrawal works: a triple is
emitted for EVERY fact, only differences are written, so a closure the old axis arithmetic left
behind is cleared and an attributed one is a no-op. Two selects, not one: the first asks which axes
are live, the second loads those axes **whole**, because only a full chain can tell a re-assertion
from a new statement. The second select carries no delta bound on purpose: the window bounds the
dreamer's LLM payload, not arithmetic. The page bound is `dream_axis_limit` (default `5000`), and a
**full** page skips the derivation instead of guessing from half a chain. A second run over
unchanged data emits nothing at all. What still needs the model: the change narrative and the dedup
verdicts — and, from W3 onwards, the closures themselves.

**`valid_until` and `expired_at` are two columns because they are two questions (GH #65).**
`valid_until` is a DECLARED end of validity, written by whoever minted the fact; `expired_at` is an
explicit closure, written by a judge, by the extraction lane's `replaces`, or by the re-assertion
the chain derives. Until 0.3.1 the night mirrored the first into the second, and the tier-0
foresight leg asks both questions at once (`expired_at is_null` **and** `valid_until or_null gt
<recall instant>`), so a plan whose deadline had NOT passed yet fell out of the foresight bundle on
the first night after it was written. The deadline comparison stays where it already was, at read
time against the recall instant; the write-time copy is gone. Nothing on the read path moved with
it: `span_end` reads `valid_until` first and always did, so it answers exactly what it answered
before while the cache column stops carrying a second copy of the same instant. A store that still
carries mirrored values heals itself on the next round through ruling Q4's withdrawal -- the
mirrors carry no `closure_source`, so the re-derive clears them back to NULL.

**The python filters and sorts stay.** They are residual guards, not leftovers: they are broader
than SQL can express (e.g. an empty string counts as "open", not just NULL), and keeping them makes
the migration result-identical by construction — the store only stops shipping rows that would have
been dropped anyway. Receipt: three tier-0 bundles before and three after the migration, against the
same `cell.db`, are byte-identical down to the UUIDs.

Two reads stay unfiltered on purpose: the `consolidation_log` scan in `window-eval` (the re-run
guard needs the complete log) and the known-belief id set in `merge-beliefs` (its candidates only
exist after the verdict phase). Both are P5 candidates.

**FTS**: `store` declares `params.fts` (`episodes.content`, `facts.claim`, and since P15 the
predicate — since 0.2.0 P2 as `facts.canonical_predicate` instead of the written one, ruling Q3,
plus `facts.canonical_subject` since 0.2.0 P4, so an entity name is searchable under the identity
the store owns rather than under whichever spelling a turn happened to use).
The index is created once per `cell.db` and rebuilt exactly once at creation,
so a store that has been running without it catches up on the next spawn — rows written earlier
become searchable. Since P5 the tier-1 keyword leg consumes it. Caller text never reaches the
matcher unquoted: the query is tokenised, stop-worded and re-assembled as `"tok"* OR "tok"*` —
the trailing star is P15 R7, and it is what lets a singular query token reach a plural index
term. Since 0.2.0 P3 the index declares the store's own tokenizer (`tokenize='meclaw_stem_v1'`), so
both sides of a search are folded onto one term and the OTHER direction works too — a plural
question reaches a singular index term, which is what issue #14 was about. Known limit: only
tables from `params.schema` can carry an index, never one created at runtime via `create_table`.

**The recall lane cuts words, it does not fold them** — folding lives in exactly one place, and
that place is the store's tokenizer above. `tokens_of` in `./recall` splits a question into words
on the Unicode-aware word class (a letter of any script, a digit, the underscore, plus the hyphen
of a compound name) and hands them over as written; `unicode61` then case-folds and strips the
diacritic on the query text exactly as it did on the indexed text, so the two meet. GH #518 is
what the other arrangement costs: the splitter used to keep only ASCII letters, so a German word
arrived at the matcher as a fragment (`Söhne` → `hne`) or, when every fragment fell under the
three-character floor, not at all (`Größe` → nothing) — and the graph anchors, which are matched
against entity names exactly, named nobody. The rule generalises past German: any script whose
letters are not ASCII is searchable for the same reason.

**Growing `params.fts` on an EXISTING `cell.db` is now a supported migration (P15 R8).** Adding
`predicate` to a declared index used to be a loud `fts column drift` failure at spawn. Since
`5326290` a **purely additive** drift — the existing columns are a true prefix of the declared
ones — drops and rebuilds the index (`DROP` + `CREATE` + one `rebuild`, plus the triggers, which
are external-content-index state and must be rebuilt with it). Any other drift (removal,
reordering) stays loud. An FTS index is a rebuildable projection over never-deleted source text,
so the drop destroys no truth — the same property the embedding generations already rely on.

**0.2.0 P2 added the second permitted drift class, `canonical`:** the existing list becomes the
declared one by replacing a binding's `source` column with its `target`. That is a same-length
SWAP, not an append, so the additive rule would have refused it and an existing store would have
come up without its index. Same treatment (drop + rebuild + triggers), same reasoning, and it is
tied to the DECLARATION — without the binding the very same swap is still loud. The column
migration underneath it is generic: `apply_schema_ddl` now grows an existing table into its
declaration via `ALTER TABLE ADD COLUMN`, which is how `canonical_predicate` reaches a `cell.db`
that has been running for weeks.

**0.2.0 P4 made the first two classes COMPOSE.** The substitution runs first, the additive rule
then over its result. Without that a store still carrying the P15 shape (`claim, predicate`)
could not reach the P4 declaration (`claim, canonical_predicate, canonical_subject`) at all: the
swap alone does not produce a three-column list, and the append alone does not rename a column.
Refusing it would have been a spawn failure for every store that skipped a release, which is the
opposite of a migration. Pinned end to end by
`an_existing_cell_db_gains_the_entity_dimension_in_one_wake` (`store/factory.rs`).

**0.2.0 P3 added the third class, `tokenizer`** (issue #14, ruling Q6): an existing index whose
declaration does not name `meclaw_stem_v1` is dropped and rebuilt through it. Neither of the other
two classes can see this case — the column list is IDENTICAL, only the tokenizer differs — so
without it a running store would keep an unstemmed index while every query arrived folded, which
is worse than the state before the package. Same treatment, same reasoning, and it happens on the
first spawn after the upgrade: **no tool, no manual step, nothing to schedule**. One consequence
worth knowing before you go poking at a live `cell.db`: the tokenizer lives on the SQLite
CONNECTION, so `sqlite3 cell.db 'select * from facts_fts'` now fails with `no such tokenizer`.
The base tables are unaffected — every `select` against `facts`, `episodes` and friends reads
exactly as before, which is also why the scenario runner's `db_assertions` never noticed.

## Not in scope (and where it lives)

| Missing | Package |
|---|---|
| skills population, decay/freshness scoring | spec phase 5 |
| entity dedup by similarity, fuzzy index on `entities.canonical_name` (graph anchors match EXACTLY today, on the name or, since 3.13.0, the subject key; entities merge only through `subject_aliases`) — the predicate half is done (0.2.0 P1 + P2) | GitHub #23 |
| statement identity: W1 to W6 have shipped (session guard + currency marker, `canonical_claim` as the identity, judged closures, extractor `replaces`, judged cardinality, judged claim aliases). What is left of the track is the ONE paid run of ruling Q5 and the ranking demotion of closed statements (ruling Q6 option C) | GitHub #13 — the rulings of this track and its brief are recorded there |
| irregular morphology in the keyword leg (`ging`/`gehen`); a window in tier 0 — regular inflection is done (0.2.0 P3) | `docs/defer-register.md` § P15 |
| store constraints (UNIQUE), native BLOB write path, ANN index for `similar` | roadmap defers |
| **embedding generation rotation is manual.** Changing `MEMORY_EMBED_MODEL` does not move `emb_models.active`, because that table is seeded once at `cell.db` creation — the semantic leg keeps filtering for the retired generation and silently sees no new fact. The operator recipe is three store ops (see "Rotating the embedding model" above); automating it would mean a template that rewrites its own seed table | — |
| `embeddings.binarization_version` is written and read nowhere. A filter on it would be additive; until then a generation is identified by `model_id` alone | — |
