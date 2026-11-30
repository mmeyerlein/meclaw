//! Phase-8 LlmCell params (T5: full struct + serde-Deserialize + parse-validate).

use serde::{Deserialize, Serialize};
use serde_json::Value;

fn default_temperature() -> f64 {
    0.7
}

/// GH #1037: the completion budget of a cell that names no cap of its own and
/// holds no `max_output` from a model package. 32 768 because every chat row
/// of the shipped catalogue lists at least 65 536 completion tokens (OpenRouter
/// `top_provider.max_completion_tokens`, 2026-10-06: 65 536 to 131 072), and
/// the old 4 096 was the limit of a 2023 model generation: a long consolidation
/// hit it and the night kept the cut half (the dream step's 4 096, the issue's
/// own measurement). Half the smallest listed figure leaves room for a model
/// that is not in the catalogue, and a budget is not a cost -- a model that is
/// done stops; only one that would have gone on is cut.
pub const DEFAULT_MAX_TOKENS: u32 = 32_768;

/// GH #1037: the most continuation calls one turn may make after a `length`
/// finish. A bound, so a model that never stops cannot loop a cell forever.
pub const LENGTH_CONTINUATIONS_MAX: u32 = 8;

/// GH #1478 (D58 frame): the rest marker of `system_order`. The entry stands
/// for every family of the system part the list does not name, in
/// alphabetical order; the families named after it are laid after that rest,
/// in their listed order. Without it the unnamed families come last, as
/// before. At most one per list (`LlmParams::parse` refuses a second).
pub const SYSTEM_ORDER_REST: &str = "*";

/// GH #1099: the default operation timeout (A) of one provider call, in ms.
///
/// The phase-8 figure (`cell-types.md`, llm A-default), kept and now named:
/// a non-streaming completion of a large window with reasoning on runs tens
/// of seconds, and the measured cogny turns that need more declare it
/// (`templates/cogny/brain` 300 000). It is the longest A a cell makes without
/// declaring one, so it is what the colony-wide default backstop is derived
/// from: `meclaw_colony::DEFAULT_MESSAGE_TIMEOUT_MS` = this +
/// [`backstop_margin_ms`] (pinned by a test, so neither moves alone).
pub const DEFAULT_EXTERNAL_TIMEOUT_MS: u64 = 110_000;

fn default_external_timeout_ms() -> u64 {
    DEFAULT_EXTERNAL_TIMEOUT_MS
}

/// GH #118: default cap on the number of distinct slots in the persistent
/// `system` tree. Shared with the gate so the doc-comment lives in one place.
fn default_system_max_slots() -> usize {
    crate::llm::system_gate::DEFAULT_SYSTEM_MAX_SLOTS
}

/// GH #87: A-timeout for one `attachments[]` blob read. A local filesystem read
/// of a file the substrate itself committed — orders of magnitude faster than a
/// provider round trip, so it gets a much tighter default than
/// `external_timeout_ms` and its own knob.
fn default_attachment_timeout_ms() -> u64 {
    5_000
}

/// GH #457: default bound on the turns parked while the sealed credential is in
/// flight. Sixteen is a conversation's worth of backlog, not a queue: the round
/// it covers is one in-colony hop pair, so anything beyond this is a vault that
/// is not answering, and that is what the receipt is for.
fn default_credential_wait_max() -> usize {
    // GH #1058: one default for every cell type that spends a grant.
    crate::credential::default_credential_wait_max()
}

/// GH #457: default A-timeout for the sealed-credential round, in ms. An
/// in-colony round trip, so it sits with `attachment_timeout_ms`'s order rather
/// than with the provider budget — generous enough for a loaded host, far below
/// anything a chat user would call "silence".
fn default_credential_wait_ms() -> u64 {
    // GH #1058: one default for every cell type that spends a grant.
    crate::credential::default_credential_wait_ms()
}

/// How the cell authenticates against the provider (P10).
///
/// Vendor-neutral by design: `OauthSubscription` describes "a rotating OAuth
/// token from a token store", not an OpenAI specialty. OpenAI-via-Codex is
/// instance one, not the shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// Static `api_key` param, sent as `Authorization: Bearer` (the pre-P10
    /// behaviour and the default).
    #[default]
    ApiKey,
    /// Rotating OAuth access token read from the store at `auth_ref`.
    /// Refreshed lazily on 401 by the shared token broker.
    OauthSubscription,
}

/// Where the chat-completions request carries `reasoning_effort` and
/// `thinking_budget` (GH #854).
///
/// `Nested` is the pre-#854 shape byte for byte (`"reasoning": {"effort": …}`)
/// and what the shipped templates keep, because the hosted provider they
/// target reads it. `TopLevel` exists because an OpenAI-compatible local server
/// (vLLM) drops the nested block and reads `reasoning_effort` /
/// `thinking_token_budget` at the root instead — measured: the high default
/// ran into `length` with empty content in 2 of 8 calls, medium answered 38 of
/// 38 (GH #854).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningWire {
    /// `"reasoning": {"effort": …, "max_tokens": …}` — the default.
    #[default]
    Nested,
    /// `"reasoning_effort": …` and `"thinking_token_budget": …` at the root.
    TopLevel,
}

/// How the cell marks the provider's prompt cache (GH #890).
///
/// The cell that calls the provider is the one that knows what it sent, so it
/// is the one that steers the cache and stamps when it goes cold (H-27-1); the
/// curator sets its alarm on that stamp (OR-KX-G2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheMode {
    /// No marking: the request is byte-identical to one from before the param
    /// existed, and no expiry is stamped.
    #[default]
    Off,
    /// The provider caches on its own; the cell sends one stable
    /// `prompt_cache_key` per cell (derived from its path) on both wires.
    /// The Messages wire (`provider: "anthropic"`) takes the top-level
    /// `cache_control` mark instead (GH #1241).
    Implicit,
    /// Chat-completions and the Messages wire (GH #1241): `cache_control`
    /// marks at the end of the system part, at the end of the stable history
    /// and, when the request ends on a tool result, at the end of that round
    /// (OR-58-63; on the Messages wire not when the round's thinking is sent
    /// back). The Responses wire has no block marks and falls back to
    /// `implicit` (OR-KX-C1).
    Breakpoints,
}

/// GH #1410: whether the cell hands its answer out sentence by sentence on
/// the `partial` lane while the provider still streams it.
///
/// `off` (the default) = no partial, and every request is the request of
/// before, byte for byte. `sentence` streams the call (chat completions,
/// Responses, the Messages wire) and emits one `route: "partial"` message at
/// each sentence boundary of the visible text -- cumulative, a prefix of the
/// answer, never cut inside tool-call arguments or thinking. The answer itself
/// is unchanged. The `decisions` wire takes no partials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartialUnit {
    /// No partial output; the wire of before.
    #[default]
    Off,
    /// One partial per sentence boundary (`.`, `!`, `?` or `…`, then
    /// whitespace) of the visible text.
    Sentence,
}

impl PartialUnit {
    /// Whether this is the default (`off`) -- kept out of the serialized
    /// params so a cell without the knob serializes as before.
    pub fn is_off(&self) -> bool {
        *self == PartialUnit::Off
    }
}

/// GH #1410: the default of `partial_min_chars` -- a sentence of fewer
/// characters joins the next one (a bare "Yes." is no reaction worth a
/// message of its own).
pub const DEFAULT_PARTIAL_MIN_CHARS: u32 = 12;

fn default_partial_min_chars() -> u32 {
    DEFAULT_PARTIAL_MIN_CHARS
}

fn is_default_partial_min_chars(n: &u32) -> bool {
    *n == DEFAULT_PARTIAL_MIN_CHARS
}

/// Which provider wire format the cell speaks (P10).
///
/// Deliberately orthogonal to `provider`: the Responses API is the SAME vendor
/// with a different wire shape, not a different provider. Keeping this a
/// separate axis leaves the provider list untouched
/// (plan D1) and makes `auth × wire_dialect` the vendor-neutral matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireDialect {
    /// `POST /chat/completions` — the pre-P10 dialect.
    ChatCompletions,
    /// `POST /responses` — typed `input[]` items, SSE transport.
    Responses,
}

/// GH #1318: one price step of a model above its base step: the prompt size,
/// in tokens, the step starts ABOVE, and its prices in cents per million
/// tokens. `cost_cached_in` is optional -- a step whose list names no cached
/// price is stamped with its input price as the cached one (no discount
/// assumed), never with a number of the cell's own.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PriceTier {
    /// The step applies to a prompt of more than this many tokens.
    pub above_input: u64,
    /// The input price of the step.
    pub cost_in: f64,
    /// The output price of the step.
    pub cost_out: f64,
    /// The cached-input price of the step, when the list names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_cached_in: Option<f64>,
    /// GH #1431: the cache-write price of the step, when the list names one
    /// -- the curator counts a rebuild whose aim falls in the step at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_cache_write: Option<f64>,
}

/// Phase-8 LlmCell parameters (cell-types.md `llm`-params block), extended by
/// the P10 auth dimension.
///
/// Required: `provider`, `model`, plus exactly one credential — `api_key`
/// (for `auth: "api_key"`) or `auth_ref` (for `auth: "oauth_subscription"`).
/// All other fields have defaults. `provider` names the WIRE PROTOCOL, one of
/// the closed list [`PROVIDERS`] (see the field doc).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LlmParams {
    /// The wire protocol this cell speaks — NOT the vendor (maintainer ruling on
    /// GH #387). `"openai"` is the OpenAI-compatible HTTP API, `"decisions"`
    /// (GH #957) the typed question/answer wire; the vendor is chosen through
    /// `base_url` (OpenAI itself, OpenRouter, vLLM, …). The list is closed
    /// ([`PROVIDERS`]): a protocol is added when a real consumer needs one.
    /// GH #1273: a package key -- a registry push moves the cell between
    /// `openai` and `anthropic` (never into or out of `decisions`).
    pub provider: String,
    /// Model id (e.g. `"gpt-4o"`).
    pub model: String,
    /// API key for the provider. Required for `auth: "api_key"`, and MUST be
    /// absent for `auth: "oauth_subscription"` (no double credential).
    #[serde(default)]
    pub api_key: Option<String>,
    /// R3 / GH #421: the grant this cell spends to be handed its bearer
    /// credential, sealed, by the access hive. `None` (the default) is the
    /// pre-Lane-3 behaviour byte for byte: the cell uses `api_key` and emits
    /// nothing. The grant is the CHANNEL to the vault (GH #1273): which
    /// credential arrives is the grant's `cred_ref`, unless the model package
    /// names another in [`Self::credential_ref`] -- and then the access hive
    /// decides whether the grant may spend it.
    #[serde(default)]
    pub credential_grant_id: Option<String>,
    /// GH #1273: the vault name of the credential the model package needs
    /// (e.g. `cred:anthropic`), a package key. `None` = the grant's own
    /// `cred_ref`. Asked for through `credential_grant_id`; a cell without a
    /// grant takes it and ignores it.
    #[serde(default)]
    pub credential_ref: Option<String>,
    /// GH #457: how many turns this cell parks while its sealed credential is
    /// in flight, before the next one is refused with `credential_pending`.
    ///
    /// The buffer exists so the turn that TRIGGERS the vault round is answered
    /// rather than dropped; the bound exists so a vault that never answers
    /// cannot grow the buffer without limit. Overflow is not silence: the turn
    /// that does not fit gets its receipt immediately.
    ///
    /// Only meaningful together with `credential_grant_id` — a cell that holds
    /// its own key never parks anything.
    #[serde(default = "default_credential_wait_max")]
    pub credential_wait_max: usize,
    /// GH #457: how long this cell waits for the sealed box before it gives up
    /// and hands every parked turn its `credential_pending` receipt, in
    /// milliseconds; default 10_000.
    ///
    /// This is an A-timeout on an IN-COLONY round trip (cell → broker → vault →
    /// cell), not on a provider call, so it is derived from
    /// `attachment_timeout_ms`'s order of magnitude rather than from
    /// `external_timeout_ms`. It is also the only way a cell learns that the
    /// round failed: a broker refusal is routed to the topology's error lane,
    /// never back to the asking cell, so silence is the only signal there is.
    #[serde(default = "default_credential_wait_ms")]
    pub credential_wait_ms: u64,
    /// GH #1225: whether a sealed box that opens after a turn was already
    /// answered with `credential_pending` since the last box -- the deadline
    /// ran out (also when a later turn asked again), a turn past
    /// `credential_wait_max` was answered at once, an unusable delivery ended
    /// the round, or the broker denied it -- is reported to the asker: one
    /// message, `meta.credential.outcome == "arrived_late"`; default false =
    /// silence, as before. A box before which no turn was answered reports
    /// nothing.
    ///
    /// Measured on a production colony under load: the access chain answered
    /// after the 10 s round, the parked turn already had its
    /// `credential_pending`, the box opened -- and nobody learned that the key
    /// was in RAM, so the registry's question waited for the next boot. Off by
    /// default because a cell whose edges have no reader for the notice (talky
    /// and every other chat cell) must not get an empty turn on them; the
    /// registry's translator turns it on. Only meaningful together with
    /// `credential_grant_id`.
    #[serde(default)]
    pub credential_late_notice: bool,
    /// GH #1449: whether the cell tells its package on the `package` lane --
    /// one message after every params-only update that touches a package key
    /// (and as the answer to an empty `params` slot, the question). Before,
    /// the curator learned the package only from the header of an answer and
    /// ran its first call on fallback params. Off by default: a cell whose
    /// edges have no reader for the line must not dead-letter it (the reason
    /// a push was answered with silence, OR-SN.L2.1). Not a package key --
    /// whether anyone listens is the topology's choice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub package_line: bool,
    /// D58 target (GH #1483): what the composite uses this cell's model for,
    /// as the curator cuts its windows by it -- an uninterpreted JSON value,
    /// like `reasoning` or `provider_extra`: the cell never reads it, it only
    /// reports it in the body slot `window_profile` of its package line, and
    /// a params-only update that sets or resets it announces the line again
    /// ([`PACKAGE_LINE_TRIGGER_KEYS`]). Default `{}` (no profile). Not a
    /// package key: the registry knows what a model can do, the composite
    /// what a cell does with it.
    #[serde(
        default = "default_window_profile",
        skip_serializing_if = "is_empty_window_profile"
    )]
    pub window_profile: Value,
    /// T6-06 (GH #1232): how long a twin waits for its original's handover
    /// before it runs its parked turns without the inheritance, in
    /// milliseconds; default 0 = the cell expects no handover and parks
    /// nothing.
    ///
    /// An A-timeout on an in-colony round like `credential_wait_ms`: the
    /// handover is one message from the original, and silence is the only
    /// signal that it is not coming. Immutable to a message (an armed wait
    /// takes an import, which writes `system`); the cell itself writes `0`
    /// into its overlay when the wait ends either way, so a woken cell never
    /// waits again.
    #[serde(default)]
    pub handover_wait_ms: u64,
    /// P10: how this cell authenticates. Default `api_key` — every pre-P10
    /// config keeps its exact behaviour.
    #[serde(default)]
    pub auth: AuthMode,
    /// P10: filesystem path to the OAuth token store (Codex `auth.json`
    /// format). Required for `auth: "oauth_subscription"`, forbidden otherwise.
    ///
    /// Deliberately has NO default: an implicit `~/.codex/auth.json` would let
    /// a cell silently rotate the refresh token of a live interactive Codex
    /// session. Pointing at a store is a config decision (plan D7).
    #[serde(default)]
    pub auth_ref: Option<String>,
    /// P10: explicit wire dialect. `None` derives it from `auth`
    /// (`api_key` → chat-completions, `oauth_subscription` → responses).
    /// Read it through `effective_wire_dialect()`, never directly.
    #[serde(default)]
    pub wire_dialect: Option<WireDialect>,
    /// P10: OAuth token endpoint override. `None` → the provider default
    /// (`auth::DEFAULT_OAUTH_TOKEN_ENDPOINT`). Tests point this at a fake.
    #[serde(default)]
    pub oauth_token_endpoint: Option<String>,
    /// P10: OAuth client id override. `None` → the provider default.
    #[serde(default)]
    pub oauth_client_id: Option<String>,
    /// P10: value of the `originator` request header. `None` → the provider
    /// default (`codex_cli_rs`), which is what the pinned reference client
    /// sends.
    #[serde(default)]
    pub oauth_originator: Option<String>,
    /// P14: value of the `version` request header on the subscription lane.
    /// `None` → the provider default (`DEFAULT_OAUTH_CLIENT_VERSION`). The
    /// backend gates model availability on this value, so it is configuration,
    /// not decoration — see the constant's doc comment.
    #[serde(default)]
    pub oauth_client_version: Option<String>,
    /// Optional override of the provider's base URL.
    #[serde(default)]
    pub base_url: Option<String>,
    /// Sampling temperature; default 0.7.
    #[serde(default = "default_temperature")]
    pub temperature: f64,
    /// The cell's OWN cap on generated tokens per response. 0 (the default)
    /// = the cell names none: the request then carries the model package's
    /// `max_output`, else [`DEFAULT_MAX_TOKENS`] (GH #1037, see
    /// [`LlmParams::effective_max_tokens`]). Before GH #1037 the default was
    /// 4 096 and every cell that named nothing was cut there.
    #[serde(default)]
    pub max_tokens: u32,
    /// Ordered list of UBF `system`-subtree paths to concatenate into the
    /// system prompt; default `[]`. At most one entry may be
    /// [`SYSTEM_ORDER_REST`] (`"*"`): it stands for every family not named,
    /// alphabetically, and the families after it come after that rest
    /// (GH #1478).
    #[serde(default)]
    pub system_order: Vec<String>,
    /// GH #118: cap on the number of distinct slots the persistent `system`
    /// tree may hold; default 256. A message write that would push the tree
    /// past it is a loud reject, never a truncation.
    #[serde(default = "default_system_max_slots")]
    pub system_max_slots: usize,
    /// GH #118: cap on the serialized size of ONE system leaf, in bytes. Same
    /// loud-reject rule. Unset (the default since GH #1085, R-IG-1): no fixed
    /// number -- a leaf is refused only when it alone is larger than the
    /// model's window can take (`system_gate::SystemGate::from_params`).
    #[serde(default)]
    pub system_max_leaf_bytes: Option<usize>,
    /// GH #118: the subtrees a MESSAGE may write in the persistent `system`
    /// tree, as dotted slot-path prefixes (`"handover"`, `"tools"`, …).
    ///
    /// Empty (the default) = no allowlist configured, every slot path stays
    /// writable — pre-#118 behaviour, so the operator's direct `@external`
    /// system update and every in-topology writer keep working untouched. A
    /// non-empty list pins the message-writable surface; the `seed/system.jsonl`
    /// loader is NOT gated by it (configuration tier, see `system_gate`).
    ///
    /// Prefixes are relative to the `system` subtree — `"identity"`, never
    /// `"system.identity"`.
    #[serde(default)]
    pub system_writable: Vec<String>,
    /// Pass-through map of provider-specific extras; default `{}`.
    #[serde(default)]
    pub provider_extra: serde_json::Map<String, serde_json::Value>,
    /// Operation-timeout (A) for the HTTP call to the provider, in
    /// milliseconds; default [`DEFAULT_EXTERNAL_TIMEOUT_MS`] (110 s).
    #[serde(default = "default_external_timeout_ms")]
    pub external_timeout_ms: u64,
    /// GH #87: operation-timeout (A) for reading ONE `attachments[]` blob from
    /// the store, in milliseconds; default 5_000. Only meaningful for a cell
    /// that declares `consumes.body.attachments` — a cell without that
    /// declaration never holds a reader and never reads a blob.
    #[serde(default = "default_attachment_timeout_ms")]
    pub attachment_timeout_ms: u64,
    /// App-attribution: OpenRouter `HTTP-Referer` request header (app page /
    /// model rankings). A regular param (A4 params-uniform ruling): set in
    /// `config.json`, `${VAR}`-substituted from `.env` like any other param.
    /// `None` = no header emitted. The Translate boundary maps this param to a
    /// wire HTTP header (not the request body); see
    /// `translate::build_attribution_headers`.
    #[serde(default)]
    pub http_referer: Option<String>,
    /// App-attribution: OpenRouter `X-Title` request header (app display name
    /// in rankings). Same params-uniform handling as `http_referer`; `None` =
    /// no header emitted.
    #[serde(default)]
    pub x_title: Option<String>,
    /// GH #124: deliberation budget for a thinking-class model on the
    /// chat-completions lane, in the provider's shorthand form (`"low"` /
    /// `"medium"` / `"high"` and whatever else the provider accepts — the
    /// value is passed through, not validated against a list this crate would
    /// have to chase).
    ///
    /// The Translate boundary turns it into the request body's
    /// `"reasoning": {"effort": …}`. `None` = the field is NOT sent and the
    /// request is byte-identical to one from before this param existed — the
    /// same unset-means-absent rule as `http_referer`/`x_title` (A4).
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    /// GH #124: the full reasoning block, passed to the request body verbatim
    /// (e.g. `{"effort": "low", "exclude": true}` or a `max_tokens` budget).
    ///
    /// Exists next to `reasoning_effort` because the providers' reasoning
    /// objects keep growing and a shorthand cannot express all of them; this
    /// param is the escape hatch that does not need a code change per knob.
    /// When BOTH are set this one wins (it is the strictly more expressive
    /// form). `None` = the field is not sent.
    #[serde(default)]
    pub reasoning: Option<Value>,
    /// GH #854: where `reasoning_effort` and `thinking_budget` go on the
    /// chat-completions wire. Default `nested` = the request of before.
    #[serde(default)]
    pub reasoning_wire: ReasoningWire,
    /// GH #854: a thinking budget in tokens. `nested` sends it as
    /// `reasoning.max_tokens`, `top_level` as `thinking_token_budget` at the
    /// root; a key of the same name in `provider_extra` wins (it is overlaid
    /// last). `None` = not sent.
    #[serde(default)]
    pub thinking_budget: Option<u32>,
    /// GH #853: the prompt block of one model — its peculiarities, apart from
    /// the model-neutral persona. The cell puts it FIRST in the system part
    /// (`translate::compose_system_prompt`). A param, not a system slot: it
    /// travels with the overlay and returns with `$reset`, and the collector
    /// stays the one writer on `system`. Empty = no block. No fixed size
    /// (GH #1085, R-IG-1): refused only when it alone is larger than the
    /// model's window can take ([`LlmParams::window_bound_bytes`]).
    #[serde(default)]
    pub model_prompt: Option<String>,
    /// GH #853: the origins a RUN-TIME `base_url` may point at. Immutable —
    /// the list is only worth something out of the message path's reach.
    /// Empty (the default) = `base_url` is fixed at run time. The start value
    /// needs no entry.
    #[serde(default)]
    pub base_url_allow: Vec<String>,
    /// GH #858: what this cell needs from a model, in prose — its role, the
    /// latency it can afford, how much context it reads, how deep it thinks,
    /// what it may cost; never a model name. In meclaw-os the `llm-registry`
    /// translates it against its catalogue once per change. The cell itself
    /// never reads it on a call: it only shows in the params line. Immutable
    /// (a statement of the template, not a knob). No fixed size (GH #1085):
    /// this cell never sends it to its model, so no window of its own bounds
    /// it -- only the carrier ceiling (`content_budget::CARRIER_MAX_BYTES`)
    /// does; its reader (the registry's translator) budgets it.
    #[serde(default)]
    pub requirement: Option<String>,
    /// GH #890: how the cell marks the provider's prompt cache. Default `off`
    /// = the request of before, byte for byte, and no expiry stamp. A package
    /// key: the registry pushes it with the model it belongs to.
    #[serde(default)]
    pub cache_mode: CacheMode,
    /// GH #890: how long the provider keeps a written prefix warm, in seconds.
    /// With `cache_mode` not `off` and a value above 0, every answer carries
    /// `hop.cache_expires_at` = the end of the provider call + this. 0 (the
    /// default) = the expiry is unknown and nothing is stamped -- a local
    /// engine's prefix cache has no deadline. `≥ 3600` asks for the one-hour
    /// mark under `breakpoints`. A package key.
    #[serde(default)]
    pub cache_ttl_s: u64,
    /// GH #890: the model's context window in tokens. The cell does nothing
    /// with it but stamp it (`hop.context_window`, only above 0); the curator
    /// computes its compression point from it. A package key.
    #[serde(default)]
    pub context_window: u64,
    /// GH #993: the sampling params the model takes, by their request-body
    /// name (`temperature`, `top_p`, `reasoning`, `reasoning_effort`,
    /// `thinking_token_budget`). `None` (the default) = the request of before:
    /// the cell sends every sampling field it has a value for. A list = the
    /// cell sends a sampling field only when the list names it, and every one
    /// it leaves out is named in `hop.dropped` of the answer -- a model that
    /// refuses an unknown field (measured: one refused `temperature`) is then
    /// called without it instead of failing. A key in `provider_extra` is
    /// never dropped: the pass-through stays the operator's last word. A
    /// package key: the registry pushes it with the model it belongs to.
    #[serde(default)]
    pub supported_params: Option<Vec<String>>,
    /// GH #1037: the most tokens the model can generate in one answer, as its
    /// catalogue row lists it. 0 (the default) = not stated. A package key:
    /// the registry pushes it with the model it belongs to, so a cell that
    /// names no cap of its own asks for what the model can give, and a cell
    /// that names one never asks for more than that.
    #[serde(default)]
    pub max_output: u64,
    /// GH #1350 (I1): the measured slow floor of the model's output rate,
    /// tokens per second, as the registry pushes it from the catalogue row
    /// (`output_tps`; a row without a measurement brings the slowest measured
    /// row's rate, at most 42 tokens a second (`UNMEASURED_OUTPUT_TPS` of the
    /// registry's hand, GH #1525)). 0 (the default) = not stated. A package
    /// key. In a cell
    /// that opts in ([`Self::external_timeout_from_chain`]), a params update
    /// that carries it and names no `external_timeout_ms` of its own sets the
    /// operation timeout by the timeout chain over the MERGED params
    /// ([`LlmParams::chain_external_timeout_ms`]), so after a model change the
    /// cell waits as long as the model it now runs needs -- before, the push
    /// reset the timeout to the value derived from the row the cell was born
    /// on (1 241 s for a fast model born on a slow row).
    #[serde(default)]
    pub output_tps: u64,
    /// GH #1350 (review I1): the cell's operation timeout is an OUTPUT time
    /// of the timeout chain, so a registry push with the served row's
    /// `output_tps` derives it anew. Off (the default), a push leaves the
    /// timeout as it was: a cell whose timeout is a deadline (a verdict later
    /// than it is worth nothing) or names a value of its own keeps it. Not a
    /// package key -- the cell's own declaration.
    #[serde(default)]
    pub external_timeout_from_chain: bool,
    /// GH #1037: how many continuation calls the cell makes when an answer
    /// stops on `length` without a tool call -- the cut text goes back as the
    /// assistant's turn with a request to go on, and the parts are joined
    /// into one answer. Every continuation writes a log line, and an answer
    /// still cut after the last one says so; nothing is cut in silence. 0
    /// (the default) = the answer of before, with that line. At most
    /// [`LENGTH_CONTINUATIONS_MAX`]. Chat-completions wire only (OR-HK.KF1.2).
    #[serde(default)]
    pub length_continuations: u32,
    /// GH #1350: the most tool calls one answer may carry, the budget of the
    /// dispatcher that runs them; 0 (the default) = no limit and the request
    /// of before, byte for byte. Set, the chat-completions wire streams the
    /// answer and stops reading at the first call over the limit, so a
    /// runaway round ends there instead of after its whole answer (measured:
    /// 686 calls and 32768 output tokens over 129 s, while the dispatcher's
    /// budget of 16 applied only once all of it had arrived). An answer read
    /// as one JSON body (a server that ignores `stream`) is counted after it
    /// arrived. Either way the turn is answered with `provider_error`,
    /// `meta.error.kind` `tool_call_limit`. No effect on the Responses and
    /// the Messages wire, where the dispatcher's budget stays the bound.
    #[serde(default)]
    pub tool_call_limit: u32,
    /// GH #1410: `off` (the default) or `sentence` -- see [`PartialUnit`].
    /// Not a package key: which cell speaks to a person is the topology's
    /// choice, not the model's.
    #[serde(default, skip_serializing_if = "PartialUnit::is_off")]
    pub partial_unit: PartialUnit,
    /// GH #1410: the fewest characters a partial adds to the one before it;
    /// a shorter sentence waits for the next boundary. Default
    /// [`DEFAULT_PARTIAL_MIN_CHARS`]; only read with `partial_unit` on.
    #[serde(
        default = "default_partial_min_chars",
        skip_serializing_if = "is_default_partial_min_chars"
    )]
    pub partial_min_chars: u32,
    /// R-HK-15/16: the prompt size, in tokens, from which a rebuild of the
    /// window pays for this model -- the curator's soft bound. The cell does
    /// nothing with it but stamp it (`hop.input_soft`, only above 0). 0 (the
    /// default) = not stated. A package key.
    #[serde(default)]
    pub input_soft: u64,
    /// R-HK-15/16: the largest prompt, in tokens, the cell sends this model.
    /// Above it the call is refused before any provider is asked
    /// (`invalid_input`, `meta.error.kind` `input_over_hard`) with a line on
    /// `meclaw::llm::window`; stamped as `hop.input_hard`. 0 (the default) =
    /// no bound. A package key.
    #[serde(default)]
    pub input_hard: u64,
    /// R-HK-16: the list price of one million prompt tokens, in cents. Only
    /// stamped (`hop.cost_in`, above 0): the curator weighs a cached window
    /// against a rebuild with it. A package key.
    #[serde(default)]
    pub cost_in: f64,
    /// R-HK-16: the price of one million prompt tokens read from the
    /// provider's cache, in cents. Only stamped (`hop.cost_cached_in`, above
    /// 0). A package key.
    #[serde(default)]
    pub cost_cached_in: f64,
    /// GH #1431: the price of writing one million prompt tokens into the
    /// provider's cache, in cents (the 5-minute lifetime as listed). Only
    /// stamped (`hop.cost_cache_write`, above 0): with a price ladder the
    /// curator counts a rebuild at the write price of its aim's step. A
    /// package key.
    #[serde(default)]
    pub cost_cache_write: f64,
    /// GH #1318: the model's price steps above its base step, by prompt
    /// length -- a provider that prices a prompt over 100k tokens dearer
    /// lists that step here, `cost_in` / `cost_cached_in` stay the base step.
    /// Ordered by `above_input`, rising. The cell stamps the step its reported
    /// prompt falls in (`hop.cost_in`, `hop.cost_cached_in`), so the curator
    /// weighs a long window at the price it is billed at. Empty (the
    /// default) = one price for every length. A package key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub price_tiers: Vec<PriceTier>,
    /// GH #1085 (audit of `llm::window`): the prompt bytes the window
    /// estimate counts as one token of this model, as its catalogue row
    /// states it -- English is about four, JSON, German and code fewer. 0
    /// (the default) = not stated: the cell counts
    /// [`crate::content_budget::CHARS_PER_TOKEN`]. A package key.
    #[serde(default)]
    pub chars_per_token: f64,
    /// GH #1085: the tokens the window estimate counts for one inline image
    /// of this model, as its catalogue row states it. 0 (the default) = not
    /// stated: `llm::window::IMAGE_TOKENS` (1024). A package key.
    #[serde(default)]
    pub tokens_per_image: u64,
    /// GH #1260 (OR-WG-9): whether the model's host takes a forced tool call
    /// (`tool_choice: "required"`). `true` (the default) = it does. `false` =
    /// a `tool_scope` with `require` goes out without `tool_choice` -- the
    /// provider's `auto` -- and the cell says so once per package
    /// (`require_degraded`). Measured: gpt-oss-120b pinned to one host
    /// answered `required` with HTTP 404 (the router's tool compatibility
    /// filter dropped the only endpoint) and called the right tool 20 of 20
    /// times on `auto`. A package key.
    #[serde(default = "tool_choice_required_default")]
    pub tool_choice_required: bool,
    /// GH #1558: the decider's calibration -- per kind of question the curves
    /// that map this model's raw probabilities onto the one scale every
    /// application reads (see [`crate::llm::calibration`]). Read only by the
    /// `decisions` lane, which answers `decision_uncalibrated` without it; a
    /// chat cell carries it unread. `None` (the default) = no calibration. A
    /// package key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_calibration: Option<crate::llm::calibration::DecisionCalibration>,
    /// GH #1665 (R-78-4, R-W3-3): the form the model writes its tool calls
    /// in, as its catalogue row states it. `None` (the default) = the classic
    /// form, one call object per tool; `code` = the model writes the calls as
    /// code. The cell never sends it to a provider: it travels in the package
    /// line to the curator, which builds the window by it. A package key.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "tool_form_named"
    )]
    pub tool_form: Option<ToolForm>,
}

/// GH #1665: the forms a model writes its tool calls in beside the classic
/// one (which is the absent key, never a value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolForm {
    /// The model writes its tool calls as code.
    Code,
}

/// GH #1665: a `tool_form` other than `"code"` is refused by the param's
/// name (serde's own message names only the variant); `null` is absent.
fn tool_form_named<'de, D>(de: D) -> Result<Option<ToolForm>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match Option::<Value>::deserialize(de)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s == "code" => Ok(Some(ToolForm::Code)),
        Some(_) => Err(serde::de::Error::custom(
            "tool_form must be \"code\" (absent = the classic form)",
        )),
    }
}

/// GH #1260: a host takes a forced tool call unless its package says not.
fn tool_choice_required_default() -> bool {
    true
}

/// GH #890: the values `cache_mode` takes, as the refusal names them.
const CACHE_MODES: &[&str] = &["off", "implicit", "breakpoints"];

/// GH #890: a whole-number param as the cell takes it -- a JSON integer ≥ 0,
/// or a string of 1 to 20 ASCII digits. The string form exists because
/// `${VAR}` substitution only ever yields a string, and a TTL is a knob an
/// instance may well set from its environment (review focus (2) of the plan;
/// OR-KX.C.1). Anything else is refused by the param's name and never echoed.
fn whole_number(key: &str, value: &Value) -> Result<u64, String> {
    let parsed = match value {
        Value::Number(n) => n.as_u64(),
        Value::String(s)
            if (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) =>
        {
            s.parse::<u64>().ok()
        }
        _ => None,
    };
    parsed.ok_or_else(|| {
        format!("{key} must be a whole number of at least 0 (a JSON integer or a string of digits)")
    })
}

/// R-HK-16: a price as the cell takes it -- a finite JSON number ≥ 0 (cents
/// per million tokens carry fractions: a cached token of a cheap model costs
/// 0.6), or a string of digits with at most one point (`${VAR}` yields a
/// string). Anything else is refused by the param's name.
fn price(key: &str, value: &Value) -> Result<f64, String> {
    let parsed = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s)
            if (1..=24).contains(&s.len())
                && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                && s.bytes().filter(|b| *b == b'.').count() <= 1 =>
        {
            s.parse::<f64>().ok()
        }
        _ => None,
    };
    parsed
        .filter(|p| p.is_finite() && *p >= 0.0)
        .ok_or_else(|| {
            format!("{key} must be a price of at least 0 (a JSON number or a string of digits)")
        })
}

/// GH #1318: the price steps as the cell takes them -- a list of objects,
/// each with a whole `above_input` above 0 and above the step before it, and
/// a `cost_in` and `cost_out` in the form of a price; `cost_cached_in` and
/// (GH #1431) `cost_cache_write` are optional, any other key is refused.
/// Ordered and complete, or refused by the param's name: a step out of order would bill a prompt at the wrong
/// price, a step without a price would bill it at none.
fn price_tiers_checked(value: &Value) -> Result<Value, String> {
    const KEYS: &[&str] = &[
        "above_input",
        "cost_in",
        "cost_out",
        "cost_cached_in",
        "cost_cache_write",
    ];
    const OPTIONAL: &[&str] = &["cost_cached_in", "cost_cache_write"];
    let refuse = |why: &str| format!("price_tiers {why}");
    let steps = value
        .as_array()
        .ok_or_else(|| refuse("must be a list of price steps"))?;
    let mut out = Vec::with_capacity(steps.len());
    let mut last = 0u64;
    for step in steps {
        let obj = step
            .as_object()
            .ok_or_else(|| refuse("must be a list of objects"))?;
        if let Some(k) = obj.keys().find(|k| !KEYS.contains(&k.as_str())) {
            return Err(refuse(&format!("names an unknown key '{k}'")));
        }
        let above = obj
            .get("above_input")
            .ok_or_else(|| refuse("needs above_input on every step"))
            .and_then(|v| whole_number("price_tiers above_input", v))?;
        if above <= last {
            return Err(refuse(
                "must rise: every above_input above 0 and above the one before",
            ));
        }
        last = above;
        let mut m = serde_json::Map::new();
        m.insert("above_input".into(), Value::from(above));
        for key in KEYS[1..].iter().copied() {
            match obj.get(key) {
                Some(v) => {
                    m.insert(
                        key.into(),
                        Value::from(price(&format!("price_tiers {key}"), v)?),
                    );
                }
                None if !OPTIONAL.contains(&key) => {
                    return Err(refuse(&format!("needs {key} on every step")));
                }
                None => {}
            }
        }
        out.push(Value::Object(m));
    }
    Ok(Value::Array(out))
}

/// GH #890: the raw params with the cache knobs checked BY NAME before serde
/// sees them. A serde refusal of an enum names the variant it did not know,
/// never the field, and would not take the digit strings `whole_number`
/// accepts -- so both are settled here, on a copy.
fn with_cache_knobs_checked(raw: &Value) -> Result<Value, String> {
    let mut raw = raw.clone();
    if let Some(obj) = raw.as_object_mut() {
        if let Some(mode) = obj.get("cache_mode")
            && !mode.as_str().is_some_and(|m| CACHE_MODES.contains(&m))
        {
            return Err(format!(
                "cache_mode must be one of {}",
                CACHE_MODES
                    .iter()
                    .map(|m| format!("'{m}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        for key in [
            "cache_ttl_s",
            "context_window",
            "max_output",
            "input_soft",
            "input_hard",
            "tokens_per_image",
        ] {
            if let Some(v) = obj.get_mut(key) {
                *v = Value::from(whole_number(key, v)?);
            }
        }
        for key in ["cost_in", "cost_cached_in", "cost_cache_write"] {
            if let Some(v) = obj.get_mut(key) {
                *v = Value::from(price(key, v)?);
            }
        }
        if let Some(v) = obj.get_mut("price_tiers") {
            *v = price_tiers_checked(v)?;
        }
        // GH #1558: the curves of a decider, checked by name before serde
        // sees them -- a malformed curve is a loud refusal, never a guess.
        if let Some(v) = obj.get_mut(crate::llm::calibration::PARAM) {
            *v = crate::llm::calibration::checked(v)?;
        }
        // GH #1085: a rate takes the form of a price (fractions, digit
        // strings); its refusal names what it is.
        if let Some(v) = obj.get_mut("chars_per_token") {
            *v = Value::from(price("chars_per_token", v).map_err(|_| {
                "chars_per_token must be a number of at least 0 (a JSON number or a string of digits)"
                    .to_string()
            })?);
        }
    }
    Ok(raw)
}

/// GH #853 / #854: the keys of a model package — what an operator (in
/// meclaw-os: the `llm-registry`) sets when it moves a cell to another model.
///
/// They take effect only from a params-only message (a body without a
/// `messages` slot): a conversation cannot change the model it talks to.
/// `reasoning` is in the set because it outranks `reasoning_effort`; leaving
/// it out would let a turn change the deliberation after all. This list is
/// the contract the registry pushes against — a change here is a contract
/// change. GH #890 adds the three that belong to a model as much as its name
/// does: how its provider caches, for how long, and how large its window is.
/// GH #993 adds which sampling params the model takes at all.
/// GH #1037 adds the output limit; R-HK-15/16 the input bounds and the two
/// prompt prices the curator weighs a cached window with; GH #1085 the two
/// rates the window estimate counts a prompt with; GH #1318 the price steps
/// by prompt length; GH #1431 the cache-write price; GH #1558 the decider's
/// calibration; GH #1665 the form the model writes its tool calls in.
///
/// GH #1678 (R-W3-4): the list is the `model_package_keys` of
/// `llm-registry/package-schema.json` of the colony's template tree, read once
/// at start ([`crate::llm::package_schema::install_from`]); a new key is a
/// line there, no build.
/// Its history (GH #1273 provider and credential, GH #1350 `output_tps`,
/// GH #1558 calibration, GH #1665 `tool_form`) is that file's in git.
pub static MODEL_PACKAGE_KEYS: crate::llm::package_schema::SchemaKeys =
    crate::llm::package_schema::SchemaKeys::new(|s| s.model_package_keys.as_slice());

/// GH #1097: the allowance for the first token on top of the output time in
/// the timeout chain (`docs/cell-types.md` § timeout chain): three times the
/// measured 99th percentile of a short call (3.0 s), rounded up to ten
/// seconds. `gh1097_time_ceilings_follow_one_chain` holds the templates to the
/// same constant.
pub const FIRST_TOKEN_MS: u64 = 10_000;

/// GH #1097 / GH #1350 (I1): the ONE statement of the operation-timeout link
/// of the timeout chain -- `budget` output tokens at `tps` tokens per second,
/// plus [`FIRST_TOKEN_MS`], rounded up to the second. `tps` 0 is read as 1
/// (never a division by zero; the registry sends no 0).
pub fn chain_external_timeout_ms(budget: u64, tps: u64) -> u64 {
    let ms = budget
        .saturating_mul(1000)
        .div_ceil(tps.max(1))
        .saturating_add(FIRST_TOKEN_MS);
    ms.div_ceil(1000).saturating_mul(1000)
}

/// GH #1350 (I1): the longest operation timeout, to the second, that a
/// backstop of `backstop_ms` still clears by the backstop rule with
/// `length_continuations` continuations ([`effective_backstop_ms`]). A push
/// cannot raise the backstop of a running task, and a run-time
/// `external_timeout_ms` the backstop does not clear is refused
/// (`docs/cell-types.md` § run-time guards), so a derived timeout is held
/// under this instead of losing the whole model change.
pub fn largest_cleared_external_ms(backstop_ms: u64, length_continuations: u32) -> u64 {
    let calls = 1 + u64::from(length_continuations);
    // margin = max(10 s, 10 %): solve both branches, take the one that holds.
    let floor_branch = backstop_ms.saturating_sub(BACKSTOP_MARGIN_FLOOR_MS) / calls;
    let relative_branch =
        backstop_ms.saturating_mul(BACKSTOP_MARGIN_DIVISOR) / (calls * BACKSTOP_MARGIN_DIVISOR + 1);
    let mut ms = floor_branch.min(relative_branch) / 1000 * 1000;
    while ms > 0
        && effective_backstop_ms(ms, length_continuations, Some(backstop_ms))
            .1
            .is_some()
    {
        ms -= 1000;
    }
    ms
}

/// GH #853: the absolute floor of the backstop margin, in ms.
pub const BACKSTOP_MARGIN_FLOOR_MS: u64 = 10_000;

/// GH #853: the relative floor of the backstop margin, as a divisor (10 %).
pub const BACKSTOP_MARGIN_DIVISOR: u64 = 10;

/// The ONE statement of the "B generous, A precise" rule (AGENTS.md rule 12):
/// `Some(required_ms)` iff a backstop of `backstop_ms` does not clear a call
/// of `external_ms` by at least 10 s AND 10 %. A `None` backstop is no
/// backstop, which can never cut the call short.
///
/// Called by the shipped-template gate
/// (`tests/a_shipped_llm_backstop_outlasts_its_own_call.rs`) and by the
/// run-time update path, so a run-time `external_timeout_ms` cannot recreate
/// the inversion the gate removed from the templates (a watchdog kill instead
/// of an answer, CHANGELOG § 0.27.0).
pub fn backstop_shortfall(external_ms: u64, backstop_ms: Option<u64>) -> Option<u64> {
    let backstop = backstop_ms?;
    let required = external_ms + backstop_margin_ms(external_ms);
    (backstop < required).then_some(required)
}

/// GH #1099: the margin the backstop rule reserves above a call of
/// `external_ms`: `max(10 s, 10 %)` -- the "msg = ext + margin" of the time
/// chain, stated once.
pub const fn backstop_margin_ms(external_ms: u64) -> u64 {
    let relative = external_ms / BACKSTOP_MARGIN_DIVISOR;
    if relative > BACKSTOP_MARGIN_FLOOR_MS {
        relative
    } else {
        BACKSTOP_MARGIN_FLOOR_MS
    }
}

/// GH #1099: the backstop an `llm` cell really runs under -- the resolved
/// `message_timeout`, raised to `external_ms` x (1 + `length_continuations`)
/// plus [`backstop_margin_ms`]`(external_ms)` when it does not clear that: every
/// continuation runs inside the same message as the first call
/// (`continuation_timeout`), so the backstop has to outlast all of them in
/// full -- the rule `docs/cell-types.en.md` § timeout chain states and
/// `gh1097_time_ceilings_follow_one_chain` holds the templates to. With `0`
/// continuations this is [`backstop_shortfall`]. `None` (no backstop) stays
/// `None`. The second value is `Some(declared_ms)` iff it raised.
///
/// Raised at spawn rather than refused: the inversion is mechanically
/// fixable, and the one value that satisfies the rule is known; a refusal
/// would take the cell (at boot: the colony) down over a number the operator
/// mostly never wrote -- the old 60 s colony default fell under every
/// undeclared call. The raise is a WARN with both numbers, never silent. A
/// run-time update of `external_timeout_ms` or `length_continuations` that
/// the backstop does not clear by this rule is still refused
/// (`check_run_time_update`): there a caller is waiting for the answer and
/// can act on it.
pub fn effective_backstop_ms(
    external_ms: u64,
    length_continuations: u32,
    backstop_ms: Option<u64>,
) -> (Option<u64>, Option<u64>) {
    let Some(declared) = backstop_ms else {
        return (None, None);
    };
    let calls = 1 + u64::from(length_continuations);
    let required = external_ms
        .saturating_mul(calls)
        .saturating_add(backstop_margin_ms(external_ms));
    if declared < required {
        (Some(required), Some(declared))
    } else {
        (Some(declared), None)
    }
}

/// GH #853: the origin of a URL (`scheme://host[:port]`) if it is one a list
/// may name — `http`/`https`, a host, no userinfo. `None` otherwise.
pub(crate) fn listable_origin(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.host_str()?;
    Some(url.origin().ascii_serialization())
}

/// GH #863 (OR-SN.L2.4): two base URLs name the same endpoint when scheme,
/// host and port are equal in normal form (`Url` lowercases both and drops a
/// default port, the origin [`listable_origin`] compares) and the paths differ
/// at most by a trailing `/`, with the same query and fragment. A URL with
/// userinfo, or one that is no http(s) URL, is the same only as its exact
/// self: the byte comparison this replaces stays the floor, so the start value
/// always comes back.
///
/// Before, the run-time guard compared the start value byte for byte, so a
/// package naming `…/v1` was refused by a cell born on `…/v1/` although both
/// reach one provider. Public for the shipped-template lock
/// (`gh858_every_llm_cell_states_its_need.rs`), which asks this function
/// instead of keeping a second copy of the rule.
#[doc(hidden)]
pub fn same_endpoint(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (Some(origin_a), Some(origin_b)) = (listable_origin(a), listable_origin(b)) else {
        return false;
    };
    let (Ok(url_a), Ok(url_b)) = (reqwest::Url::parse(a), reqwest::Url::parse(b)) else {
        return false;
    };
    origin_a == origin_b
        && url_a.path().trim_end_matches('/') == url_b.path().trim_end_matches('/')
        && url_a.query() == url_b.query()
        && url_a.fragment() == url_b.fragment()
}

/// The request URL: `base` without its trailing `/`, then the wire `path`
/// (which starts with one) -- never `//`. For every shipped `base_url`, none of
/// which ends on `/`, this is the bare concatenation it replaces, byte for
/// byte (OR-FX-R6); a `…/v1/` start value called `…/v1//chat/completions`
/// before (OR-SN.L2.4).
pub(crate) fn endpoint_url(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

impl LlmParams {
    /// GH #1085: the prompt bytes one token counts -- the row's
    /// `chars_per_token`, else `content_budget::CHARS_PER_TOKEN`.
    pub fn bytes_per_token(&self) -> f64 {
        if self.chars_per_token.is_finite() && self.chars_per_token > 0.0 {
            self.chars_per_token
        } else {
            crate::content_budget::CHARS_PER_TOKEN as f64
        }
    }

    /// GH #1085: the tokens one inline image counts -- the row's
    /// `tokens_per_image`, else `llm::window::IMAGE_TOKENS`.
    pub fn image_tokens(&self) -> u64 {
        if self.tokens_per_image > 0 {
            self.tokens_per_image
        } else {
            crate::llm::window::IMAGE_TOKENS
        }
    }

    /// GH #1085 (R-IG-1): the most bytes the model's window can take at all,
    /// and what that number is: the catalog row's `input_hard`, else its
    /// `context_window`, at [`Self::bytes_per_token`] (the rate `llm::window`
    /// estimates with), else -- no window stated -- the carrier ceiling. A
    /// piece of prompt material larger than this can never reach the model
    /// whole, so it is refused at the door instead of on every call.
    pub fn window_bound_bytes(&self) -> (usize, &'static str) {
        let rate = self.bytes_per_token();
        let bytes = |tokens: u64| {
            let b = (tokens as f64 * rate).floor();
            if b >= usize::MAX as f64 {
                usize::MAX
            } else {
                b as usize
            }
        };
        if self.input_hard > 0 {
            (
                bytes(self.input_hard),
                "what the model's input_hard window can take at all",
            )
        } else if self.context_window > 0 {
            (
                bytes(self.context_window),
                "what the model's context_window can take at all",
            )
        } else {
            (
                crate::content_budget::CARRIER_MAX_BYTES,
                "the carrier ceiling (no model window is stated)",
            )
        }
    }

    /// Implementation detail — production entry point is `LlmCellFactory`;
    /// direct construction is `pub` only so tests/integration tests can
    /// drive the cell without the full Colony.
    ///
    /// Validates `provider` against the closed list [`PROVIDERS`] (GH #387,
    /// GH #957) and, for `decisions`, the params that wire cannot carry. All
    /// other fields are validated structurally by serde. The returned error
    /// message never echoes the `api_key` value (Plan § 12-API_KEY).
    #[doc(hidden)]
    pub fn parse(raw: &serde_json::Value) -> Result<Self, String> {
        // GH #1678 (K ruling B): a start that found no package schema in its
        // template tree builds no llm cell -- at boot, in --validate, on a
        // growth (`llm_package_schema_missing`).
        crate::llm::package_schema::require()?;
        let raw = with_cache_knobs_checked(raw)?;
        let p: Self = serde_json::from_value(raw).map_err(|e| format!("invalid LlmParams: {e}"))?;
        // `provider` is the wire protocol, not the vendor: a closed list, one
        // translate behind each name (GH #957). A vendor swap happens through
        // `base_url`; anything outside the list is a loud spawn reject.
        if !PROVIDERS.contains(&p.provider.as_str()) {
            return Err(format!(
                "provider must be one of {}, got '{}'",
                PROVIDERS
                    .iter()
                    .map(|n| format!("'{n}'"))
                    .collect::<Vec<_>>()
                    .join(", "),
                p.provider
            ));
        }
        if p.is_decisions() {
            p.check_decisions()?;
        }
        if p.is_anthropic() {
            p.check_anthropic()?;
        }
        // GH #999 (F4): the chat wire parses ONE JSON body. A `stream: true`
        // overlay makes the provider answer in SSE and turns every call into
        // a failure, so it is refused here -- at birth and, because a
        // run-time update re-parses the merge, on mutation too.
        if p.effective_wire_dialect() == WireDialect::ChatCompletions
            && p.provider_extra.get("stream") == Some(&serde_json::Value::Bool(true))
        {
            return Err(
                "provider_extra.stream: true is refused on the chat wire -- \
                        the chat wire parses one JSON body"
                    .to_string(),
            );
        }
        // P10 auth validation — strictly ADDITIVE, after the untouched provider
        // check. Exactly one credential, and the dialect must be able to carry
        // the chosen auth. No message ever echoes a param VALUE (cell-types
        // Z.145 secret hygiene).
        match p.auth {
            AuthMode::ApiKey => {
                if p.api_key.is_none() {
                    return Err("api_key is required for auth 'api_key'".to_string());
                }
                if p.auth_ref.is_some() {
                    return Err("auth_ref is only valid for auth 'oauth_subscription'".to_string());
                }
            }
            AuthMode::OauthSubscription => {
                if p.auth_ref.is_none() {
                    return Err("auth_ref is required for auth 'oauth_subscription'".to_string());
                }
                if p.api_key.is_some() {
                    return Err("api_key must not be set for auth 'oauth_subscription'".to_string());
                }
                if p.wire_dialect == Some(WireDialect::ChatCompletions) {
                    return Err(
                        "auth 'oauth_subscription' requires wire_dialect 'responses'".to_string(),
                    );
                }
            }
        }
        // GH #118 system-gate knobs. A cap of zero would wall the cell off from
        // its own system tree; a prefix written in `system.`-space would never
        // match a slot path (they are relative to the `system` subtree) and
        // would silently pin the cell shut. Both are loud at spawn.
        if p.system_max_slots == 0 {
            return Err("system_max_slots must be at least 1".to_string());
        }
        if p.system_max_leaf_bytes == Some(0) {
            return Err("system_max_leaf_bytes must be at least 1".to_string());
        }
        if p.length_continuations > LENGTH_CONTINUATIONS_MAX {
            return Err(format!(
                "length_continuations is {}; at most {LENGTH_CONTINUATIONS_MAX} are allowed",
                p.length_continuations
            ));
        }
        // GH #853: the model block and the allow list are checked at birth, so
        // a run-time update (which re-parses the merge) is checked the same way.
        // GH #1085 (R-IG-1): no fixed sizes. The model block rides in every
        // system prompt, so it is refused only when it alone is larger than
        // the model's window can take; `requirement` never reaches this
        // cell's model and is bounded by the carrier alone.
        if let Some(mp) = &p.model_prompt {
            let (max, bound) = p.window_bound_bytes();
            if mp.len() > max {
                return Err(format!(
                    "too_long: model_prompt {} > {max} bytes ({bound})",
                    mp.len()
                ));
            }
        }
        if let Some(req) = &p.requirement
            && req.len() > crate::content_budget::CARRIER_MAX_BYTES
        {
            return Err(format!(
                "too_long: requirement {} > {} bytes (the carrier ceiling)",
                req.len(),
                crate::content_budget::CARRIER_MAX_BYTES
            ));
        }
        for entry in &p.base_url_allow {
            // Compared in normal form (review of L2, M-5): `HTTPS://X.com:443`
            // is the origin `https://x.com`; a path, a query or a fragment
            // still makes the entry no origin.
            match (listable_origin(entry), reqwest::Url::parse(entry)) {
                (Some(_), Ok(url))
                    if url.path() == "/" && url.query().is_none() && url.fragment().is_none() => {}
                _ => {
                    return Err(format!(
                        "base_url_allow entry {entry:?} must be an origin \
                         (scheme://host[:port], http or https, no userinfo, no path)"
                    ));
                }
            }
        }
        // GH #1478: one rest marker splits the order into head, rest and tail;
        // a second would leave the place of the families between them open.
        if p.system_order
            .iter()
            .filter(|k| k.as_str() == SYSTEM_ORDER_REST)
            .count()
            > 1
        {
            return Err(format!(
                "system_order names the rest marker '{SYSTEM_ORDER_REST}' more than once; \
                 at most one is allowed"
            ));
        }
        for prefix in &p.system_writable {
            if prefix.is_empty() {
                return Err(
                    "system_writable entries must be non-empty slot-path prefixes".to_string(),
                );
            }
            if prefix.starts_with("system.") || prefix == "system" {
                return Err(format!(
                    "system_writable entry '{prefix}': prefixes are relative to the system \
                     subtree — write 'identity', not 'system.identity'"
                ));
            }
            if prefix.starts_with('.') || prefix.ends_with('.') {
                return Err(format!(
                    "system_writable entry '{prefix}': must not start or end with '.'"
                ));
            }
        }
        Ok(p)
    }

    /// GH #957: whether this cell speaks the decisions protocol (typed
    /// questions in, typed answers out) rather than the chat wire.
    pub fn is_decisions(&self) -> bool {
        self.provider == PROVIDER_DECISIONS
    }

    /// GH #1239: whether this cell speaks the native Anthropic Messages wire.
    pub fn is_anthropic(&self) -> bool {
        self.provider == PROVIDER_ANTHROPIC
    }

    /// GH #1239: what an anthropic cell refuses at birth, by name
    /// (`anthropic_unsupported_param`). The Messages wire takes an api key
    /// only (`x-api-key`, no subscription login), has one shape (no
    /// `wire_dialect`), is read as one JSON body (no stream), and answers 400
    /// to a prefill -- the trailing assistant turn a length continuation
    /// sends -- so `length_continuations` stays 0.
    fn check_anthropic(&self) -> Result<(), String> {
        let mut named: Vec<&str> = Vec::new();
        if self.auth != AuthMode::ApiKey {
            named.push("auth");
        }
        if self.wire_dialect.is_some() {
            named.push("wire_dialect");
        }
        if self.provider_extra.get("stream") == Some(&serde_json::Value::Bool(true)) {
            named.push("provider_extra.stream");
        }
        if self.length_continuations != 0 {
            named.push("length_continuations");
        }
        if named.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "anthropic_unsupported_param: provider 'anthropic' does not take {}",
                named.join(", ")
            ))
        }
    }

    /// GH #957: what a decisions cell refuses at birth. The decisions wire has
    /// no tools, no structured-output switch, no stream, no dialect and no
    /// subscription login, so a param that asks for one of them would be
    /// silently ignored -- it is refused by name instead
    /// (`decisions_unsupported_param`). `model` and `base_url` may be empty
    /// here: the registry or an overlay fills them, and a call without them
    /// is refused at call time (`decisions_unconfigured`) without a request.
    fn check_decisions(&self) -> Result<(), String> {
        let mut named: Vec<String> = Vec::new();
        if self.wire_dialect.is_some() {
            named.push("wire_dialect".into());
        }
        if self.auth != AuthMode::ApiKey {
            named.push("auth".into());
        }
        if self.cache_mode != CacheMode::Off {
            named.push("cache_mode".into());
        }
        if self.reasoning_effort.is_some() {
            named.push("reasoning_effort".into());
        }
        if self.reasoning.is_some() {
            named.push("reasoning".into());
        }
        if self.thinking_budget.is_some() {
            named.push("thinking_budget".into());
        }
        if self.partial_unit != PartialUnit::Off {
            named.push("partial_unit".into());
        }
        // `tools`, `tool_choice`, `response_format` and `stream` can only
        // reach a request through the pass-through map; the decisions wire
        // takes no pass-through at all, so every key in it is named.
        named.extend(
            self.provider_extra
                .keys()
                .map(|k| format!("provider_extra.{k}")),
        );
        if named.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "decisions_unsupported_param: provider 'decisions' does not take {}",
                named.join(", ")
            ))
        }
    }

    /// GH #1037: the completion budget a request carries. The cell's own cap
    /// when it names one, never above the model's listed `max_output` (a
    /// provider refuses a budget past the model's limit); without one, the
    /// package's `max_output`; without both, [`DEFAULT_MAX_TOKENS`].
    pub fn effective_max_tokens(&self) -> u32 {
        let listed = u32::try_from(self.max_output).unwrap_or(u32::MAX);
        match (self.max_tokens, listed) {
            (0, 0) => DEFAULT_MAX_TOKENS,
            (0, listed) => listed,
            (own, 0) => own,
            (own, listed) => own.min(listed),
        }
    }

    /// GH #1350 (I1): the operation timeout the timeout chain gives these
    /// params -- the request's output budget ([`Self::effective_max_tokens`])
    /// at `output_tps`, plus the first token, to the second. `None` while no
    /// rate is stated.
    pub fn chain_external_timeout_ms(&self) -> Option<u64> {
        (self.output_tps > 0).then(|| {
            chain_external_timeout_ms(u64::from(self.effective_max_tokens()), self.output_tps)
        })
    }

    /// The wire dialect this cell actually speaks: the explicit
    /// `wire_dialect` param if set, else derived from `auth`.
    ///
    /// `parse` guarantees the derived value is consistent with `auth`, so this
    /// is total and never panics.
    pub fn effective_wire_dialect(&self) -> WireDialect {
        match self.wire_dialect {
            Some(d) => d,
            None => match self.auth {
                AuthMode::ApiKey => WireDialect::ChatCompletions,
                AuthMode::OauthSubscription => WireDialect::Responses,
            },
        }
    }

    /// Apply a runtime params-update (W4b). Pure — no IO.
    ///
    /// `update` is the top-level `params` body-slot of a params-update message
    /// (config.md § Access l.20): a partial map of param keys to new values,
    /// last-write-wins. Returns the merged `LlmParams` plus the overlay pairs to
    /// persist in `cell.db` (`state::persist_params_overlay`). The caller applies
    /// neither on `Err` — all-or-nothing, no partial apply.
    ///
    /// Reject rules (loud, no partial apply):
    /// - an `IMMUTABLE_PARAM_KEYS` key is present (`api_key`,
    ///   `credential_grant_id`, …) → `Immutable` (the credential channel;
    ///   mirrors the A4 `Authorization` secret-hygiene ruling, cell-types.md
    ///   § llm). GH #1273: `provider` and `credential_ref` are package keys --
    ///   the grant is the channel, the package says which credential, the
    ///   access hive decides,
    /// - a key outside `KNOWN_PARAM_KEYS` is present → `Unknown` (a typo'd key
    ///   would otherwise silently no-op),
    /// - the merged result fails `LlmParams::parse` (wrong value type, etc.) →
    ///   `Invalid`.
    pub fn apply_update(
        &self,
        update: &serde_json::Map<String, Value>,
    ) -> Result<(LlmParams, Vec<(String, Value)>), ParamUpdateError> {
        // β: delegate to the generic params-overlay core. The immutable/unknown/
        // invalid reject rules + the merge-then-reparse live there; the per-type
        // key-sets + parse are supplied via `impl OverlayParams for LlmParams`.
        crate::params_overlay::apply_update(self, update)
    }

    /// GH #853: the run-time guards a params update passes on top of `parse`.
    ///
    /// `self` is the CURRENT params (its `base_url_allow` is immutable, so it
    /// is also the merged one's), `merged` the params the update would give,
    /// `start_base_url` the birth value, `backstop_ms` the cell's resolved
    /// `message_timeout` (`None` = no backstop). Every detail names the key and
    /// the rule; a URL is named only by its origin, never with its path or
    /// userinfo (and not at all where no list exists), a refused timeout by its
    /// ms and the backstop it needs. No detail carries a secret.
    ///
    /// - `base_url` moves only to an origin in `base_url_allow`; without a list
    ///   it is fixed. Its own start value is always allowed back (a package
    ///   that repeats the start endpoint is no change), compared as an
    ///   endpoint ([`same_endpoint`], GH #863), and `null` is refused:
    ///   it falls back to the provider default silently and takes the bearer
    ///   with it (`cell.rs`, `wire::OPENAI_DEFAULT_BASE_URL`). Before the list
    ///   a message could send the bearer to any host while `api_key` itself
    ///   was immutable.
    /// - `external_timeout_ms` x (1 + `length_continuations`) must stay
    ///   cleared by the backstop ([`effective_backstop_ms`], the rule of the
    ///   spawn raise and the shipped-template gate).
    /// - GH #1273: the provider switch is [`check_provider_switch`], which the
    ///   update path runs beside this one (a restored overlay was checked when
    ///   it was written).
    pub(crate) fn check_run_time_update(
        &self,
        start_base_url: Option<&str>,
        update: &serde_json::Map<String, Value>,
        merged: &LlmParams,
        backstop_ms: Option<u64>,
    ) -> Result<(), String> {
        match update.get("base_url") {
            None => {}
            Some(Value::String(url)) if start_base_url.is_some_and(|s| same_endpoint(url, s)) => {}
            Some(Value::String(url)) => {
                let origin = listable_origin(url).ok_or_else(|| {
                    "params update rejected: 'base_url' must be an http(s) URL without userinfo"
                        .to_string()
                })?;
                if self.base_url_allow.is_empty() {
                    return Err("params update rejected: 'base_url' is fixed at run time — \
                                params.base_url_allow names no origin"
                        .to_string());
                }
                if !self
                    .base_url_allow
                    .iter()
                    .any(|a| listable_origin(a).as_deref() == Some(origin.as_str()))
                {
                    return Err(format!(
                        "params update rejected: the origin {origin} of 'base_url' is not in \
                         params.base_url_allow"
                    ));
                }
            }
            Some(Value::Null) => {
                return Err(
                    "params update rejected: 'base_url' cannot be null at run time — \
                            '$reset' returns it to its start value"
                        .to_string(),
                );
            }
            // Any other type has already failed `parse`.
            Some(_) => {}
        }
        // GH #1099 (delta review): the same chain as the spawn raise
        // (`effective_backstop_ms`) -- every continuation is a full call
        // inside the same message, so more continuations need as much backstop
        // as a longer call.
        if (update.contains_key("external_timeout_ms")
            || update.contains_key("length_continuations"))
            && let (Some(required), Some(_)) = effective_backstop_ms(
                merged.external_timeout_ms,
                merged.length_continuations,
                backstop_ms,
            )
        {
            return Err(format!(
                "params update rejected: 'external_timeout_ms' {} ms with \
                 'length_continuations' {} is not cleared by this cell's backstop (needs a \
                 message_timeout of at least {required} ms: the call x (1 + continuations), \
                 +10 s and +10 %)",
                merged.external_timeout_ms, merged.length_continuations
            ));
        }
        Ok(())
    }
}

/// GH #1273: the run-time guard of a provider switch, on the MERGED params
/// (every push names `provider` in a value or in `$reset`, so the update keys
/// say nothing). An unchanged provider passes. A change is `openai` ↔
/// `anthropic` only (`provider_switch_refused`; the registry never pushes a
/// decisions row onto a chat cell, this is the second wall), and it needs a
/// concrete host: the effective `base_url` comes from this update (where
/// [`LlmParams::check_run_time_update`] holds it to `base_url_allow`) or is
/// the start value under the start provider (a pure `$reset`), else
/// `provider_switch_needs_base_url` -- without it the new lane would fall
/// back to its default host (`wire.rs`) and take the credential with it.
/// Off the start provider the merge also needs a grant AND a non-empty
/// `credential_ref` (`provider_switch_needs_credential`): without them the
/// start credential (the env `api_key` or the grant's own secret) would go to
/// the other provider's host. The way back to the start provider stays free.
pub(crate) fn check_provider_switch(
    from: &str,
    merged: &LlmParams,
    start_provider: Option<&str>,
    start_base_url: Option<&str>,
    update: &serde_json::Map<String, Value>,
) -> Result<(), String> {
    if merged.provider != from {
        check_switch_target(from, merged, start_provider, start_base_url, update)?;
    }
    let off_start = start_provider.is_some_and(|s| s != merged.provider);
    let named = |v: &Option<String>| v.as_deref().is_some_and(|x| !x.is_empty());
    if off_start && !(named(&merged.credential_grant_id) && named(&merged.credential_ref)) {
        return Err(
            "params update rejected: provider_switch_needs_credential: a cell off its start \
             provider spends a grant and names its own 'credential_ref'"
                .to_string(),
        );
    }
    Ok(())
}

/// GH #1273: the transition and the host of a provider change
/// ([`check_provider_switch`]).
fn check_switch_target(
    from: &str,
    merged: &LlmParams,
    start_provider: Option<&str>,
    start_base_url: Option<&str>,
    update: &serde_json::Map<String, Value>,
) -> Result<(), String> {
    if from == PROVIDER_DECISIONS || merged.provider == PROVIDER_DECISIONS {
        return Err(format!(
            "params update rejected: provider_switch_refused: '{from}' -> '{}' -- a run-time \
             switch moves between 'openai' and 'anthropic' only",
            merged.provider
        ));
    }
    let base = merged.base_url.as_deref().filter(|u| !u.is_empty());
    let from_update = matches!(update.get("base_url"), Some(Value::String(_)));
    let birth = start_provider == Some(merged.provider.as_str())
        && base.is_some_and(|b| start_base_url.is_some_and(|s| same_endpoint(b, s)));
    if base.is_none() || !(from_update || birth) {
        return Err(
            "params update rejected: provider_switch_needs_base_url: a provider switch \
             names its own 'base_url' (in params.base_url_allow) or returns to the start \
             value by '$reset'"
                .to_string(),
        );
    }
    Ok(())
}

impl crate::params_overlay::OverlayParams for LlmParams {
    const KNOWN_KEYS: &'static [&'static str] = KNOWN_PARAM_KEYS;
    const IMMUTABLE_KEYS: &'static [&'static str] = IMMUTABLE_PARAM_KEYS;
    fn parse(raw: &Value) -> Result<Self, String> {
        LlmParams::parse(raw)
    }
}

/// D58 target (GH #1483): the default of `window_profile`, the empty object.
fn default_window_profile() -> Value {
    Value::Object(serde_json::Map::new())
}

/// D58 target (GH #1483): an unset profile is not serialized, so a params
/// dump of a cell without one stays what it was.
fn is_empty_window_profile(v: &Value) -> bool {
    v.as_object().is_some_and(serde_json::Map::is_empty)
}

/// D58 target (GH #1483): the keys outside [`MODEL_PACKAGE_KEYS`] whose set or
/// reset by a params-only update announces the package line again: what the
/// line carries beside the package (`window_profile`, `system_order`). A
/// second list, not package keys: a turn may name them as before.
pub const PACKAGE_LINE_TRIGGER_KEYS: &[&str] = &["window_profile", "system_order"];

/// Top-level param keys recognized by the `llm` cell (the `LlmParams` fields).
/// A params-update key outside this set is rejected (no silent no-op).
pub(crate) const KNOWN_PARAM_KEYS: &[&str] = &[
    "provider",
    "model",
    "api_key",
    // R3 / GH #421: the sealed credential delivery.
    "credential_grant_id",
    // GH #1273: the credential the model package names.
    "credential_ref",
    // GH #457: the parking bound + deadline of that same delivery.
    "credential_wait_max",
    "credential_wait_ms",
    // GH #1225: the notice of a box that opened after its round's deadline.
    "credential_late_notice",
    // GH #1449: the package line to the curator.
    "package_line",
    // D58 target (GH #1483): the window profile the line carries.
    "window_profile",
    // T6-06 (GH #1232): the twin's wait for its original's handover.
    "handover_wait_ms",
    "base_url",
    "temperature",
    "max_tokens",
    "system_order",
    "provider_extra",
    "external_timeout_ms",
    // GH #118 system-write gate.
    "system_max_slots",
    "system_max_leaf_bytes",
    "system_writable",
    // GH #87 attachment consumption.
    "attachment_timeout_ms",
    "http_referer",
    "x_title",
    // GH #124 reasoning passthrough (chat-completions lane).
    "reasoning_effort",
    "reasoning",
    // GH #854 reasoning wire form + budget.
    "reasoning_wire",
    "thinking_budget",
    // GH #853 model package: prompt block + run-time endpoint allow list.
    "model_prompt",
    "base_url_allow",
    // GH #858: the prose requirement the registry translates.
    "requirement",
    // GH #890: the provider cache and the window, three package keys.
    "cache_mode",
    "cache_ttl_s",
    "context_window",
    // GH #993: the sampling params the model takes, a package key.
    "supported_params",
    // GH #1037: the model's output limit (a package key) and the
    // continuation budget after a `length` finish.
    "max_output",
    "length_continuations",
    // GH #1350: the call budget the chat wire stops a streamed answer at.
    "tool_call_limit",
    // GH #1410: the sentence partials of the `partial` lane.
    "partial_unit",
    "partial_min_chars",
    "output_tps",
    // GH #1350 (review I1): the cell derives its timeout from a pushed rate.
    "external_timeout_from_chain",
    // R-HK-15/16: the input bounds and prompt prices of the model, package
    // keys (stamped; `input_hard` also refuses).
    "input_soft",
    "input_hard",
    "cost_in",
    "cost_cached_in",
    // GH #1431: the cache-write price, a package key.
    "cost_cache_write",
    // GH #1318: the price steps by prompt length, a package key.
    "price_tiers",
    // GH #1085: the rates the window estimate counts with, package keys.
    "chars_per_token",
    "tokens_per_image",
    // GH #1260: whether the host takes a forced tool call, a package key.
    "tool_choice_required",
    // GH #1558: the decider's calibration, a package key.
    "decision_calibration",
    // GH #1665: the form the model writes its tool calls in, a package key.
    "tool_form",
    // P10 auth dimension.
    "auth",
    "auth_ref",
    "wire_dialect",
    "oauth_token_endpoint",
    "oauth_client_id",
    "oauth_originator",
    // P14 auth dimension.
    "oauth_client_version",
];

/// GH #957: the provider for typed decisions (see `translate_decisions`).
pub const PROVIDER_DECISIONS: &str = "decisions";

/// GH #1239: the provider for the native Anthropic Messages wire (see
/// `translate_anthropic`).
pub const PROVIDER_ANTHROPIC: &str = "anthropic";

/// GH #957: the wire protocols a `llm` cell speaks -- a closed list. `openai`
/// is the OpenAI-compatible chat wire (both dialects), `decisions` the typed
/// question/answer wire, `anthropic` (GH #1239) the native Messages wire.
/// Anything else is a spawn reject naming this list.
pub const PROVIDERS: &[&str] = &["openai", PROVIDER_DECISIONS, PROVIDER_ANTHROPIC];

/// Param keys that may NOT be changed at runtime via a params-update message.
///
/// `api_key` (credential, secret-hygiene); GH #1273 took `provider` out --
/// the wire protocol is part of the model package now, guarded on the merge
/// ([`LlmParams::check_run_time_update`]);
/// P10 adds the credential half of the auth dimension — `auth`/`auth_ref` are
/// credential identity, and `oauth_*` decide which endpoint a credential is
/// presented to. Letting a message repoint any of them would let a params
/// update send an existing token somewhere new. `wire_dialect` left this list
/// with GH #853: a model package names its dialect, the credential stays the
/// same, and `parse` re-checks the `auth` pairing on every update.
pub(crate) const IMMUTABLE_PARAM_KEYS: &[&str] = &[
    "api_key",
    // R3 / GH #421: same class as `api_key`. GH #1273: the grant is the
    // CHANNEL to the vault -- which credential travels on it the package says
    // (`credential_ref`) and the access hive decides; repointing the channel
    // itself stays a mutation.
    "credential_grant_id",
    "auth",
    "auth_ref",
    "oauth_token_endpoint",
    "oauth_client_id",
    "oauth_originator",
    // P14: frozen with the family. It feeds the same backend gate as
    // `oauth_originator` and flows into the same `User-Agent`; a runtime
    // overlay would also outlive — and silently override — a later
    // `config.json` fix.
    "oauth_client_version",
    // GH #118: the system-write gate. A message that could raise its own
    // limits or clear its own allowlist would not be gated at all — the
    // declaration only means something if it is out of the message path's
    // reach, exactly like the credential keys above.
    "system_max_slots",
    "system_max_leaf_bytes",
    "system_writable",
    // GH #1232 (review R1): a running cell that waits takes a handover import,
    // which writes `system` past `system_writable`. A message that could arm
    // the wait would reopen that write after the next wake, so the key is out
    // of the message path's reach like the gate above; only the cell's own end
    // of wait writes it, and only to 0 (`LlmCell::finish_handover`).
    "handover_wait_ms",
    // GH #853: the run-time endpoint allow list. A message that could widen
    // it would make the guard it is about to pass meaningless.
    "base_url_allow",
    // GH #858: what the template says this cell needs. The registry reads it
    // from the template, so a run-time copy would be a second truth nobody
    // translates.
    "requirement",
];

/// GH #853: the immutable keys that are credential identity. An update naming
/// one is told that a package needing another one needs a mutation.
pub(crate) const CREDENTIAL_KEYS: &[&str] = &[
    "api_key",
    "credential_grant_id",
    "auth",
    "auth_ref",
    "oauth_token_endpoint",
    "oauth_client_id",
    "oauth_originator",
    "oauth_client_version",
];

/// β: the reject type now lives in the generic params-overlay core. Re-exported
/// here so existing `llm`-internal references (and W4b tests) are unchanged.
pub use crate::params_overlay::ParamUpdateError;

#[cfg(test)]
mod tests {
    use super::*;
    use meclaw_core::serde_json::json;

    /// GH #1350 (I1): the chain link the cell derives a pushed row's timeout
    /// with is the one the templates are born with: 128 000 tokens at
    /// 104 tok/s plus the first token is the 1 241 s of `talky/quick`.
    #[test]
    fn the_chain_link_is_the_one_the_templates_are_born_with() {
        assert_eq!(chain_external_timeout_ms(128_000, 104), 1_241_000);
        assert_eq!(chain_external_timeout_ms(1_000, 100), 20_000);
        let p = LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k",
                                         "max_output": 65_536, "max_tokens": 1_000,
                                         "output_tps": 100}))
        .unwrap();
        // The cell's own cap is the budget, never the row's larger limit.
        assert_eq!(p.chain_external_timeout_ms(), Some(20_000));
        let none = LlmParams::parse(&json!({"provider": "openai", "model": "m",
                                            "api_key": "k"}))
        .unwrap();
        assert_eq!(none.chain_external_timeout_ms(), None);
    }

    /// GH #1350 (I1): the cap under a backstop is the longest whole second
    /// the backstop rule still clears, with and without continuations.
    #[test]
    fn the_largest_cleared_timeout_is_cleared_and_one_second_more_is_not() {
        for (backstop, continuations) in [
            (1_366_000, 0),
            (60_000, 0),
            (3_364_000, 0),
            (500_000, 2),
            (15_000, 0),
        ] {
            let cap = largest_cleared_external_ms(backstop, continuations);
            assert_eq!(cap % 1000, 0);
            assert!(
                effective_backstop_ms(cap, continuations, Some(backstop))
                    .1
                    .is_none(),
                "{backstop}/{continuations}: {cap} is cleared"
            );
            assert!(
                effective_backstop_ms(cap + 1000, continuations, Some(backstop))
                    .1
                    .is_some(),
                "{backstop}/{continuations}: {cap} + 1 s is not"
            );
        }
    }

    /// GH #1318: the price steps of a model above its base step are a package
    /// key -- taken ordered and complete, refused by name otherwise.
    #[test]
    fn price_tiers_are_taken_ordered_and_complete() {
        let with = |tiers: Value| {
            LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k",
                                     "price_tiers": tiers}))
        };
        let p = with(
            json!([{"above_input": 100000, "cost_in": 50, "cost_out": 250},
                            {"above_input": "200000", "cost_in": "60.5", "cost_out": 300,
                             "cost_cached_in": 6}]),
        )
        .unwrap();
        assert_eq!(
            p.price_tiers,
            vec![
                PriceTier {
                    above_input: 100_000,
                    cost_in: 50.0,
                    cost_out: 250.0,
                    cost_cached_in: None,
                    cost_cache_write: None
                },
                PriceTier {
                    above_input: 200_000,
                    cost_in: 60.5,
                    cost_out: 300.0,
                    cost_cached_in: Some(6.0),
                    cost_cache_write: None
                },
            ]
        );
        assert!(with(json!([])).unwrap().price_tiers.is_empty());
        for bad in [
            json!({"above_input": 1, "cost_in": 1, "cost_out": 1}),
            json!([{"above_input": 2, "cost_in": 1, "cost_out": 1},
                   {"above_input": 1, "cost_in": 1, "cost_out": 1}]),
            json!([{"above_input": 1, "cost_in": 1, "cost_out": 1},
                   {"above_input": 1, "cost_in": 1, "cost_out": 1}]),
            json!([{"above_input": 0, "cost_in": 1, "cost_out": 1}]),
            json!([{"above_input": 1, "cost_in": 1}]),
            json!([{"cost_in": 1, "cost_out": 1}]),
            json!([{"above_input": 1, "cost_in": -1, "cost_out": 1}]),
            json!([{"above_input": 1, "cost_in": 1, "cost_out": 1, "x": 1}]),
        ] {
            let e = with(bad.clone()).expect_err(&bad.to_string());
            assert!(e.contains("price_tiers"), "{bad}: {e}");
        }
    }

    #[test]
    fn parse_rejects_empty_object() {
        let r = LlmParams::parse(&json!({}));
        assert!(
            r.is_err(),
            "empty params must reject (missing provider/model/api_key)"
        );
    }

    #[test]
    fn parse_minimal_valid_uses_defaults() {
        let raw = json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"});
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.provider, "openai");
        assert_eq!(p.model, "gpt-4o");
        assert_eq!(p.api_key.as_deref(), Some("x"));
        assert_eq!(p.base_url, None);
        assert_eq!(p.temperature, 0.7);
        assert_eq!(p.max_tokens, 0, "GH #1037: no own cap");
        assert_eq!(p.effective_max_tokens(), DEFAULT_MAX_TOKENS);
        assert_eq!(p.max_output, 0);
        assert_eq!(p.length_continuations, 0);
        assert!(p.system_order.is_empty());
        assert!(p.provider_extra.is_empty());
        assert_eq!(p.external_timeout_ms, 110_000);
    }

    #[test]
    fn parse_attachment_timeout_has_a_default_well_below_external_timeout() {
        // GH #87: the A-timeout for a blob read is a filesystem read, not a
        // provider round trip — its own knob, its own (much smaller) default.
        let raw = json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"});
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.attachment_timeout_ms, 5_000);
        assert!(p.attachment_timeout_ms < p.external_timeout_ms);
    }

    #[test]
    fn attachment_timeout_is_a_known_mutable_param() {
        let raw = json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"});
        let p = LlmParams::parse(&raw).unwrap();
        let update = json!({"attachment_timeout_ms": 250})
            .as_object()
            .unwrap()
            .clone();
        let (merged, overlay) = p.apply_update(&update).unwrap();
        assert_eq!(merged.attachment_timeout_ms, 250);
        assert_eq!(overlay.len(), 1);
    }

    // ───── GH #118: the system-write gate ─────

    /// The safe default is "bounded, not closed": limits are on for every cell,
    /// the allowlist is opt-in and empty — so a pre-#118 config keeps its exact
    /// behaviour (the operator's direct `@external` system update included).
    #[test]
    fn system_gate_params_default_to_bounded_but_unpinned() {
        let p = LlmParams::parse(&api_key_raw()).unwrap();
        assert_eq!(p.system_max_slots, 256);
        assert_eq!(
            p.system_max_leaf_bytes, None,
            "no fixed leaf size: the window decides (GH #1085)"
        );
        assert!(
            p.system_writable.is_empty(),
            "no allowlist unless a topology declares one"
        );
    }

    #[test]
    fn parse_reads_the_system_gate_params() {
        let mut raw = api_key_raw();
        raw["system_max_slots"] = json!(8);
        raw["system_max_leaf_bytes"] = json!(1024);
        raw["system_writable"] = json!(["handover", "tools"]);
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.system_max_slots, 8);
        assert_eq!(p.system_max_leaf_bytes, Some(1024));
        assert_eq!(p.system_writable, vec!["handover", "tools"]);
    }

    /// The whole point of the gate: a message must never be able to widen the
    /// gate it is about to pass.
    #[test]
    fn the_system_gate_params_are_immutable_at_runtime() {
        let base = LlmParams::parse(&api_key_raw()).unwrap();
        for (key, value) in [
            ("system_max_slots", json!(999_999)),
            ("system_max_leaf_bytes", json!(999_999)),
            ("system_writable", json!([])),
            ("handover_wait_ms", json!(60_000)),
        ] {
            let update = json!({key: value}).as_object().unwrap().clone();
            let err = base.apply_update(&update).unwrap_err();
            assert!(
                matches!(err, super::ParamUpdateError::Immutable(ref k) if k == key),
                "key {key} must be immutable, got {err:?}"
            );
        }
    }

    /// A prefix in `system.`-space would never match a slot path (slot paths
    /// are relative to the `system` subtree) and would pin the cell shut
    /// without a word. Loud at spawn instead.
    #[test]
    fn parse_rejects_a_system_prefixed_writable_entry() {
        let mut raw = api_key_raw();
        raw["system_writable"] = json!(["system.identity"]);
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("system.identity"), "{err}");
        assert!(err.contains("relative"), "{err}");
    }

    #[test]
    fn parse_rejects_a_zero_system_limit() {
        let mut raw = api_key_raw();
        raw["system_max_slots"] = json!(0);
        assert!(LlmParams::parse(&raw).is_err());
        let mut raw = api_key_raw();
        raw["system_max_leaf_bytes"] = json!(0);
        assert!(LlmParams::parse(&raw).is_err());
    }

    #[test]
    fn parse_rejects_a_malformed_writable_entry() {
        for bad in [json!([""]), json!([".identity"]), json!(["identity."])] {
            let mut raw = api_key_raw();
            raw["system_writable"] = bad.clone();
            assert!(
                LlmParams::parse(&raw).is_err(),
                "entry {bad} must be rejected"
            );
        }
    }

    // ───── GH #124: reasoning passthrough ─────

    #[test]
    fn parse_reasoning_fields_default_to_none() {
        let raw = json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"});
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.reasoning_effort, None);
        assert_eq!(p.reasoning, None);
    }

    #[test]
    fn parse_reads_both_reasoning_forms() {
        let raw = json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x",
            "reasoning_effort": "low",
            "reasoning": {"effort": "high", "exclude": true},
        });
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.reasoning_effort.as_deref(), Some("low"));
        assert_eq!(
            p.reasoning,
            Some(json!({"effort": "high", "exclude": true}))
        );
    }

    /// A deliberation budget is a knob, not an identity: it must be tunable at
    /// runtime like `model` or `temperature`, not frozen with the credentials.
    #[test]
    fn reasoning_fields_are_known_and_mutable_params() {
        let raw = json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"});
        let p = LlmParams::parse(&raw).unwrap();
        let update = json!({"reasoning_effort": "high", "reasoning": {"effort": "high"}})
            .as_object()
            .unwrap()
            .clone();
        let (merged, overlay) = p.apply_update(&update).unwrap();
        assert_eq!(merged.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(merged.reasoning, Some(json!({"effort": "high"})));
        assert_eq!(overlay.len(), 2);
    }

    #[test]
    fn parse_attribution_fields_default_to_none() {
        let raw = json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"});
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.http_referer, None);
        assert_eq!(p.x_title, None);
    }

    #[test]
    fn parse_reads_attribution_fields() {
        let raw = json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x",
            "http_referer": "https://example.com",
            "x_title": "Example App",
        });
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.http_referer.as_deref(), Some("https://example.com"));
        assert_eq!(p.x_title.as_deref(), Some("Example App"));
    }

    #[test]
    fn apply_update_changes_mutable_model_and_returns_overlay() {
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        let update = json!({"model": "gpt-4o-mini"}).as_object().unwrap().clone();
        let (new, overlay) = base.apply_update(&update).unwrap();
        assert_eq!(new.model, "gpt-4o-mini");
        assert_eq!(new.api_key.as_deref(), Some("x")); // unchanged
        assert_eq!(overlay, vec![("model".to_string(), json!("gpt-4o-mini"))]);
    }

    #[test]
    fn apply_update_merges_multiple_mutable_keys() {
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        let update = json!({"temperature": 0.2, "max_tokens": 256})
            .as_object()
            .unwrap()
            .clone();
        let (new, _overlay) = base.apply_update(&update).unwrap();
        assert_eq!(new.temperature, 0.2);
        assert_eq!(new.max_tokens, 256);
    }

    #[test]
    fn apply_update_rejects_immutable_api_key() {
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        let update = json!({"api_key": "leaked"}).as_object().unwrap().clone();
        let err = base.apply_update(&update).unwrap_err();
        assert!(matches!(err, super::ParamUpdateError::Immutable(ref k) if k == "api_key"));
        // detail must NOT echo the attempted value.
        assert!(
            !err.detail().contains("leaked"),
            "detail leaks value: {}",
            err.detail()
        );
    }

    #[test]
    fn apply_update_takes_provider_as_a_package_key() {
        // GH #1273: `provider` left the immutable list; the switch rule lives
        // on the run-time path (`check_run_time_update`).
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        let update = json!({"provider": "anthropic"})
            .as_object()
            .unwrap()
            .clone();
        let (merged, _) = base.apply_update(&update).unwrap();
        assert!(merged.is_anthropic());
    }

    #[test]
    fn apply_update_rejects_unknown_key() {
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        let update = json!({"temperatur": 0.2}).as_object().unwrap().clone();
        let err = base.apply_update(&update).unwrap_err();
        assert!(matches!(err, super::ParamUpdateError::Unknown(ref k) if k == "temperatur"));
    }

    #[test]
    fn apply_update_rejects_malformed_value_no_partial() {
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        // model is valid but temperature is the wrong type → whole update rejects.
        let update = json!({"model": "gpt-4o-mini", "temperature": "hot"})
            .as_object()
            .unwrap()
            .clone();
        let err = base.apply_update(&update).unwrap_err();
        assert!(matches!(err, super::ParamUpdateError::Invalid(_)));
    }

    #[test]
    fn apply_update_immutable_wins_over_otherwise_valid_keys_no_partial() {
        let base = LlmParams::parse(&json!({
            "provider": "openai", "model": "gpt-4o", "api_key": "x"
        }))
        .unwrap();
        let update = json!({"model": "gpt-4o-mini", "api_key": "leaked"})
            .as_object()
            .unwrap()
            .clone();
        let err = base.apply_update(&update).unwrap_err();
        assert!(matches!(err, super::ParamUpdateError::Immutable(ref k) if k == "api_key"));
    }

    // ───── P10: auth dimension + wire dialect ─────

    fn api_key_raw() -> serde_json::Value {
        json!({"provider": "openai", "model": "gpt-4o", "api_key": "x"})
    }

    #[test]
    fn a_credential_grant_is_optional_and_immutable() {
        let mut raw = api_key_raw();
        raw["credential_grant_id"] = json!("grant:abc");
        let p = LlmParams::parse(&raw).expect("parse");
        assert_eq!(p.credential_grant_id.as_deref(), Some("grant:abc"));
        assert!(
            LlmParams::parse(&api_key_raw())
                .unwrap()
                .credential_grant_id
                .is_none()
        );

        // A message that could repoint it could ask the vault for a different
        // credential — same class as `api_key` itself.
        let mut upd = serde_json::Map::new();
        upd.insert("credential_grant_id".into(), json!("grant:somebody-elses"));
        assert!(matches!(
            p.apply_update(&upd),
            Err(crate::params_overlay::ParamUpdateError::Immutable(_))
        ));
    }

    fn oauth_raw() -> serde_json::Value {
        json!({"provider": "openai", "model": "gpt-5", "auth": "oauth_subscription",
               "auth_ref": "/tmp/auth.json"})
    }

    #[test]
    fn parse_auth_defaults_to_api_key() {
        let p = LlmParams::parse(&api_key_raw()).unwrap();
        assert_eq!(p.auth, AuthMode::ApiKey);
        assert_eq!(p.effective_wire_dialect(), WireDialect::ChatCompletions);
    }

    #[test]
    fn parse_rejects_missing_api_key_in_api_key_mode() {
        let raw = json!({"provider": "openai", "model": "gpt-4o"});
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("api_key"), "{err}");
    }

    #[test]
    fn parse_accepts_oauth_subscription_with_auth_ref() {
        let p = LlmParams::parse(&oauth_raw()).unwrap();
        assert_eq!(p.auth, AuthMode::OauthSubscription);
        assert_eq!(p.auth_ref.as_deref(), Some("/tmp/auth.json"));
        assert_eq!(p.api_key, None);
    }

    #[test]
    fn parse_rejects_oauth_without_auth_ref() {
        let raw = json!({"provider": "openai", "model": "gpt-5",
                         "auth": "oauth_subscription"});
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("auth_ref"), "{err}");
    }

    #[test]
    fn parse_rejects_both_credentials() {
        let mut raw = oauth_raw();
        raw["api_key"] = json!("leaked-key");
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("api_key"), "{err}");
        // secret hygiene: the reject must never echo the value.
        assert!(!err.contains("leaked-key"), "error leaks value: {err}");
    }

    #[test]
    fn parse_rejects_auth_ref_in_api_key_mode() {
        let mut raw = api_key_raw();
        raw["auth_ref"] = json!("/tmp/auth.json");
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("auth_ref"), "{err}");
    }

    #[test]
    fn oauth_defaults_to_responses_dialect() {
        let p = LlmParams::parse(&oauth_raw()).unwrap();
        assert_eq!(p.effective_wire_dialect(), WireDialect::Responses);
    }

    #[test]
    fn parse_rejects_oauth_with_chat_completions_dialect() {
        let mut raw = oauth_raw();
        raw["wire_dialect"] = json!("chat_completions");
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("wire_dialect"), "{err}");
    }

    #[test]
    fn api_key_mode_may_opt_into_responses_dialect() {
        // This is the lane the paid smoke uses: api.openai.com/v1/responses.
        let mut raw = api_key_raw();
        raw["wire_dialect"] = json!("responses");
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.effective_wire_dialect(), WireDialect::Responses);
    }

    #[test]
    fn apply_update_rejects_immutable_auth_keys() {
        let base = LlmParams::parse(&api_key_raw()).unwrap();
        for key in [
            "auth",
            "auth_ref",
            "oauth_token_endpoint",
            "oauth_client_id",
            "oauth_originator",
            // P14: frozen with the family, see IMMUTABLE_PARAM_KEYS.
            "oauth_client_version",
        ] {
            let update = json!({key: "whatever"}).as_object().unwrap().clone();
            let err = base.apply_update(&update).unwrap_err();
            assert!(
                matches!(err, super::ParamUpdateError::Immutable(ref k) if k == key),
                "key {key} must be immutable, got {err:?}"
            );
        }
    }

    /// GH #853: `wire_dialect` changes at run time, and the `auth` pairing is
    /// checked again on every update — a subscription credential still never
    /// goes out on chat-completions.
    #[test]
    fn wire_dialect_is_mutable_and_the_auth_pairing_still_holds() {
        let base = LlmParams::parse(&api_key_raw()).unwrap();
        let update = json!({"wire_dialect": "responses"})
            .as_object()
            .unwrap()
            .clone();
        let (merged, _) = base.apply_update(&update).expect("mutable since GH #853");
        assert_eq!(merged.effective_wire_dialect(), WireDialect::Responses);

        let oauth = LlmParams::parse(&oauth_raw()).unwrap();
        let back = json!({"wire_dialect": "chat_completions"})
            .as_object()
            .unwrap()
            .clone();
        assert!(matches!(
            oauth.apply_update(&back),
            Err(super::ParamUpdateError::Invalid(_))
        ));
    }

    // ───── GH #853: base_url_allow, model_prompt, backstop rule ─────

    #[test]
    fn base_url_allow_is_immutable_and_its_entries_must_be_origins() {
        let base = LlmParams::parse(&api_key_raw()).unwrap();
        let upd = json!({"base_url_allow": ["http://127.0.0.1:1"]})
            .as_object()
            .unwrap()
            .clone();
        assert!(matches!(
            base.apply_update(&upd),
            Err(super::ParamUpdateError::Immutable(ref k)) if k == "base_url_allow"
        ));
        for bad in [
            "127.0.0.1:1",
            "ftp://127.0.0.1",
            "http://u:p@127.0.0.1",
            "http://127.0.0.1/v1",
        ] {
            let mut raw = api_key_raw();
            raw["base_url_allow"] = json!([bad]);
            assert!(LlmParams::parse(&raw).is_err(), "{bad} is not an origin");
        }
        let mut raw = api_key_raw();
        raw["base_url_allow"] = json!(["https://example.com", "http://127.0.0.1:8000/"]);
        assert!(LlmParams::parse(&raw).is_ok());
    }

    /// Review of L2, M-5: an entry spelled with its default port or with
    /// capitals in the host names the same origin and is taken, compared in
    /// normal form -- it no longer fails at birth with "must be an origin".
    #[test]
    fn an_allow_entry_in_another_spelling_of_the_same_origin_is_taken() {
        let mut raw = api_key_raw();
        raw["base_url"] = json!("http://127.0.0.1:1/v1");
        raw["base_url_allow"] = json!(["HTTPS://Host.Example:443", "http://h.example:80/"]);
        let p = LlmParams::parse(&raw).expect("an origin in another spelling is an origin");
        for url in ["https://host.example/v1", "http://h.example/x"] {
            let upd = json!({"base_url": url}).as_object().unwrap().clone();
            let (merged, _) = p.apply_update(&upd).map_err(|e| e.detail()).unwrap();
            assert!(
                p.check_run_time_update(Some("http://127.0.0.1:1/v1"), &upd, &merged, None)
                    .is_ok(),
                "{url} is inside the list"
            );
        }
        for bad in ["https://host.example/v1?x=1", "https://host.example#f"] {
            let mut raw = api_key_raw();
            raw["base_url_allow"] = json!([bad]);
            assert!(LlmParams::parse(&raw).is_err(), "{bad} is not an origin");
        }
    }

    #[test]
    fn the_run_time_base_url_guard() {
        let mut raw = api_key_raw();
        raw["base_url"] = json!("http://127.0.0.1:1/v1");
        raw["base_url_allow"] = json!(["http://127.0.0.1:2"]);
        let p = LlmParams::parse(&raw).unwrap();
        let check = |upd: Value| {
            let upd = upd.as_object().unwrap().clone();
            let (merged, _) = p.apply_update(&upd).map_err(|e| e.detail())?;
            p.check_run_time_update(Some("http://127.0.0.1:1/v1"), &upd, &merged, None)
        };
        assert!(check(json!({"base_url": "http://127.0.0.1:2/x"})).is_ok());
        assert!(
            check(json!({"base_url": "http://127.0.0.1:1/v1"})).is_ok(),
            "the start value is always allowed back"
        );
        let err = check(json!({"base_url": "http://127.0.0.1:3/v1"})).unwrap_err();
        assert!(
            err.contains("http://127.0.0.1:3") && err.contains("base_url_allow"),
            "{err}"
        );
        let err = check(json!({"base_url": "http://user:secret@127.0.0.1:2/v1"})).unwrap_err();
        assert!(!err.contains("secret"), "no userinfo in a detail: {err}");
        assert!(check(json!({"base_url": null})).is_err());

        let fixed = LlmParams::parse(&api_key_raw()).unwrap();
        let upd = json!({"base_url": "http://127.0.0.1:2/v1"})
            .as_object()
            .unwrap()
            .clone();
        let (merged, _) = fixed.apply_update(&upd).unwrap();
        let err = fixed
            .check_run_time_update(None, &upd, &merged, None)
            .unwrap_err();
        assert!(err.contains("fixed at run time"), "{err}");
    }

    /// GH #863 (OR-SN.L2.4): the start value comes back as an endpoint -- the
    /// case of scheme and host, a default port and a trailing `/` do not
    /// count; another path, another query and userinfo do.
    #[test]
    fn the_start_endpoint_is_compared_as_an_endpoint() {
        for (a, b) in [
            ("http://127.0.0.1:9/v1", "http://127.0.0.1:9/v1/"),
            ("http://127.0.0.1:9/v1/", "http://127.0.0.1:9/v1"),
            ("HTTPS://Host.example:443/v1", "https://host.example/v1"),
            ("http://host.example:80/v1", "http://HOST.example/v1/"),
            ("https://host.example", "https://host.example/"),
            (
                "https://host.example/v1?a=1",
                "https://host.example/v1/?a=1",
            ),
        ] {
            assert!(same_endpoint(a, b), "{a} and {b} are one endpoint");
            assert!(same_endpoint(b, a), "{b} and {a} are one endpoint");
        }
        for (a, b) in [
            ("https://host.example/v1", "https://host.example/v2"),
            ("https://host.example/v1", "https://host.example/v1?a=1"),
            ("https://host.example/v1?a=1", "https://host.example/v1?a=2"),
            ("https://host.example/v1", "http://host.example/v1"),
            ("https://host.example/v1", "https://host.example:8443/v1"),
            ("https://host.example/v1", "https://other.example/v1"),
            ("https://user:pw@host.example/v1", "https://host.example/v1"),
            ("https://host.example/v1", "https://user@host.example/v1"),
            ("not a url", "https://host.example/v1"),
        ] {
            assert!(!same_endpoint(a, b), "{a} and {b} are two endpoints");
            assert!(!same_endpoint(b, a), "{b} and {a} are two endpoints");
        }
        // The floor: a value is always its own endpoint -- the old byte
        // comparison is never stricter than the new one.
        for a in ["not a url", "https://user:pw@host.example/v1"] {
            assert!(same_endpoint(a, a), "{a}");
        }
    }

    /// GH #863 (OR-SN.L2.4): `…/v1/` + `/chat/completions` was `…/v1//chat/…`.
    /// Every shipped `base_url` ends without `/`, and for those the join is
    /// the bare concatenation it replaces, byte for byte (OR-FX-R6).
    #[test]
    fn a_request_path_is_joined_without_a_double_slash() {
        assert_eq!(
            endpoint_url("http://127.0.0.1:9/v1/", "/chat/completions"),
            "http://127.0.0.1:9/v1/chat/completions"
        );
        assert_eq!(
            endpoint_url("http://127.0.0.1:9/v1", "/chat/completions"),
            "http://127.0.0.1:9/v1/chat/completions"
        );
        assert_eq!(
            endpoint_url("https://chatgpt.com/backend-api/codex", "/responses"),
            "https://chatgpt.com/backend-api/codex/responses"
        );
        assert_eq!(
            endpoint_url("https://api.openai.com/v1//", "/responses"),
            "https://api.openai.com/v1/responses"
        );
    }

    /// The run-time guard takes the start endpoint back in any spelling of it,
    /// and still refuses another endpoint when no list exists.
    #[test]
    fn the_run_time_guard_takes_the_start_endpoint_back_in_another_spelling() {
        let mut raw = api_key_raw();
        raw["base_url"] = json!("http://127.0.0.1:1/v1/");
        let p = LlmParams::parse(&raw).unwrap();
        let check = |upd: Value| {
            let upd = upd.as_object().unwrap().clone();
            let (merged, _) = p.apply_update(&upd).map_err(|e| e.detail())?;
            p.check_run_time_update(Some("http://127.0.0.1:1/v1/"), &upd, &merged, None)
        };
        assert!(check(json!({"base_url": "http://127.0.0.1:1/v1"})).is_ok());
        assert!(check(json!({"base_url": "HTTP://127.0.0.1:1/v1/"})).is_ok());
        let err = check(json!({"base_url": "http://127.0.0.1:1/v2"})).unwrap_err();
        assert!(err.contains("fixed at run time"), "{err}");
    }

    /// GH #1099 (delta review): a run-time update is held to the same chain as
    /// the spawn raise -- `ext x (1 + length_continuations) + margin(ext)` --
    /// so neither a longer call nor more continuations can outrun the
    /// backstop the cell already runs under.
    #[test]
    fn a_run_time_update_counts_the_continuations() {
        let mut raw = api_key_raw();
        raw["external_timeout_ms"] = json!(100_000);
        let p = LlmParams::parse(&raw).unwrap();
        let check = |upd: Value, backstop: u64| {
            let upd = upd.as_object().unwrap().clone();
            let (merged, _) = p.apply_update(&upd).map_err(|e| e.detail())?;
            p.check_run_time_update(None, &upd, &merged, Some(backstop))
        };
        // 100 s x (1 + 2) + 10 s = 310 s.
        let err = check(json!({"length_continuations": 2}), 110_000).unwrap_err();
        assert!(
            err.contains("310000") && err.contains("length_continuations"),
            "{err}"
        );
        assert!(check(json!({"length_continuations": 2}), 310_000).is_ok());
        let err = check(
            json!({"external_timeout_ms": 100_000, "length_continuations": 2}),
            300_000,
        )
        .unwrap_err();
        assert!(err.contains("310000"), "{err}");
        assert!(check(json!({"external_timeout_ms": 100_000}), 110_000).is_ok());
        assert!(
            check(json!({"temperature": 0.5}), 1).is_ok(),
            "no timing key, no check"
        );
    }

    #[test]
    fn the_backstop_rule_is_ten_seconds_and_ten_percent() {
        assert_eq!(backstop_shortfall(120_000, Some(180_000)), None);
        // GH #1099: the colony-wide default backstop is derived from the
        // default call by this very rule -- exactly, so neither moves alone.
        assert_eq!(
            meclaw_colony::DEFAULT_MESSAGE_TIMEOUT_MS,
            DEFAULT_EXTERNAL_TIMEOUT_MS + backstop_margin_ms(DEFAULT_EXTERNAL_TIMEOUT_MS)
        );
        assert_eq!(
            backstop_shortfall(
                DEFAULT_EXTERNAL_TIMEOUT_MS,
                Some(meclaw_colony::DEFAULT_MESSAGE_TIMEOUT_MS)
            ),
            None
        );
        assert_eq!(backstop_shortfall(170_000, Some(180_000)), Some(187_000));
        assert_eq!(backstop_shortfall(50_000, Some(59_999)), Some(60_000));
        // GH #1099 fix1: the spawn raise counts every continuation call in
        // full -- `ext x (1 + c) + margin(ext)`, not `ext + margin`.
        assert_eq!(
            effective_backstop_ms(100_000, 2, Some(110_000)),
            (Some(310_000), Some(110_000)),
            "c = 2 and msg = ext + margin is raised"
        );
        assert_eq!(
            effective_backstop_ms(100_000, 2, Some(310_000)),
            (Some(310_000), None)
        );
        assert_eq!(
            effective_backstop_ms(100_000, 0, Some(110_000)),
            (Some(110_000), None)
        );
        assert_eq!(effective_backstop_ms(100_000, 2, None), (None, None));
        assert_eq!(
            backstop_shortfall(999_999, None),
            None,
            "no backstop, no inversion"
        );
    }

    #[test]
    fn the_package_keys_are_known_and_mutable() {
        for key in MODEL_PACKAGE_KEYS.iter() {
            assert!(KNOWN_PARAM_KEYS.contains(key), "{key} unknown");
            assert!(!IMMUTABLE_PARAM_KEYS.contains(key), "{key} immutable");
        }
    }

    /// GH #1037: the budget a request carries -- own cap, else the model's
    /// listed output, else the modern default; an own cap never exceeds what
    /// the model lists.
    #[test]
    fn gh1037_the_budget_is_own_cap_then_package_then_default() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        let budget = |extra: Value| {
            let mut raw = api_key_raw();
            for (k, v) in extra.as_object().cloned().unwrap_or_default() {
                raw[k] = v;
            }
            LlmParams::parse(&raw).unwrap().effective_max_tokens()
        };
        assert_eq!(budget(json!({})), DEFAULT_MAX_TOKENS);
        assert_eq!(budget(json!({"max_output": 65_536})), 65_536);
        assert_eq!(
            budget(json!({"max_output": "128000"})),
            128_000,
            "digit string"
        );
        assert_eq!(budget(json!({"max_tokens": 20_000})), 20_000);
        assert_eq!(
            budget(json!({"max_tokens": 200_000, "max_output": 65_536})),
            65_536,
            "never above the model's limit"
        );
        assert_eq!(
            budget(json!({"max_tokens": 20_000, "max_output": 65_536})),
            20_000
        );
        assert!(MODEL_PACKAGE_KEYS.contains(&"max_output"));
        assert!(!MODEL_PACKAGE_KEYS.contains(&"length_continuations"));
    }

    #[test]
    fn gh1037_max_output_and_continuations_are_checked_by_name() {
        let mut raw = api_key_raw();
        raw["max_output"] = json!(-1);
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("max_output"), "{err}");
        let mut raw = api_key_raw();
        raw["length_continuations"] = json!(LENGTH_CONTINUATIONS_MAX + 1);
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("length_continuations"), "{err}");
        raw["length_continuations"] = json!(LENGTH_CONTINUATIONS_MAX);
        assert!(LlmParams::parse(&raw).is_ok());
    }

    /// GH #1085 lock: the fixed 8 KiB is gone -- a model block over it is
    /// taken whole; over what the model's window can take at all it is
    /// refused with its size and the bound.
    #[test]
    fn model_prompt_is_bounded_by_the_window_not_a_fixed_size() {
        let mut raw = api_key_raw();
        raw["model_prompt"] = json!("x".repeat(20 * 1024));
        assert!(
            LlmParams::parse(&raw).is_ok(),
            "over the old 8 KiB, no window"
        );
        raw["input_hard"] = json!(100_000);
        assert!(
            LlmParams::parse(&raw).is_ok(),
            "over the old 8 KiB, in the window"
        );
        raw["input_hard"] = json!(1000);
        raw["model_prompt"] = json!("x".repeat(3000));
        assert!(LlmParams::parse(&raw).is_ok(), "exactly the window");
        raw["model_prompt"] = json!("x".repeat(3001));
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(
            err.contains("too_long: model_prompt 3001 > 3000 bytes") && err.contains("input_hard"),
            "{err}"
        );
    }

    #[test]
    fn the_window_bound_is_input_hard_then_context_window_then_the_carrier() {
        let mut raw = api_key_raw();
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(
            p.window_bound_bytes().0,
            crate::content_budget::CARRIER_MAX_BYTES
        );
        raw["context_window"] = json!(9000);
        assert_eq!(
            LlmParams::parse(&raw).unwrap().window_bound_bytes().0,
            27_000
        );
        raw["input_hard"] = json!(1000);
        assert_eq!(LlmParams::parse(&raw).unwrap().window_bound_bytes().0, 3000);
        // GH #1085: at the row's rate, not a fixed three.
        raw["chars_per_token"] = json!(3.5);
        assert_eq!(LlmParams::parse(&raw).unwrap().window_bound_bytes().0, 3500);
    }

    /// GH #1085: the two rates are package keys, parsed by name and refused
    /// by name; unstated they are the cell's defaults.
    #[test]
    fn the_rates_of_the_window_are_package_keys() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        for key in ["chars_per_token", "tokens_per_image"] {
            assert!(MODEL_PACKAGE_KEYS.contains(&key), "{key}");
        }
        let mut raw = api_key_raw();
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(
            p.bytes_per_token(),
            crate::content_budget::CHARS_PER_TOKEN as f64
        );
        assert_eq!(p.image_tokens(), crate::llm::window::IMAGE_TOKENS);
        raw["chars_per_token"] = json!("4");
        raw["tokens_per_image"] = json!("1600");
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!((p.bytes_per_token(), p.image_tokens()), (4.0, 1600));
        raw["chars_per_token"] = json!("four");
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(err.contains("chars_per_token"), "{err}");
    }

    // ───── GH #858: requirement ─────

    #[test]
    fn requirement_is_prose_with_an_upper_bound_and_no_effect_by_default() {
        let p = LlmParams::parse(&api_key_raw()).unwrap();
        assert_eq!(p.requirement, None, "no implicit requirement");
        // GH #1085 lock: over the old fixed 2 KiB it is taken whole; only
        // the carrier ceiling refuses, with the size.
        let mut raw = api_key_raw();
        raw["requirement"] = json!("r".repeat(8 * 1024));
        assert!(LlmParams::parse(&raw).is_ok());
        let over = crate::content_budget::CARRIER_MAX_BYTES + 1;
        raw["requirement"] = json!("r".repeat(over));
        let err = LlmParams::parse(&raw).unwrap_err();
        assert!(
            err.contains(&format!("too_long: requirement {over} > ")),
            "{err}"
        );
    }

    #[test]
    fn requirement_is_known_and_immutable() {
        assert!(KNOWN_PARAM_KEYS.contains(&"requirement"));
        assert!(!MODEL_PACKAGE_KEYS.contains(&"requirement"));
        let mut raw = api_key_raw();
        raw["requirement"] = json!("Answers briefly.");
        let p = LlmParams::parse(&raw).unwrap();
        let upd = json!({"requirement": "Something else."})
            .as_object()
            .unwrap()
            .clone();
        assert!(matches!(
            p.apply_update(&upd),
            Err(super::ParamUpdateError::Immutable(ref k)) if k == "requirement"
        ));
    }

    /// P14 — the param exists, is optional, and carries no implicit value.
    #[test]
    fn parse_accepts_oauth_client_version_and_defaults_to_none() {
        let raw = json!({"provider":"openai","model":"gpt-5.6-luna",
                         "auth":"oauth_subscription","auth_ref":"/tmp/a.json"});
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(
            p.oauth_client_version, None,
            "no implicit version in params"
        );

        let raw = json!({"provider":"openai","model":"gpt-5.6-luna",
                         "auth":"oauth_subscription","auth_ref":"/tmp/a.json",
                         "oauth_client_version":"0.147.0"});
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.oauth_client_version.as_deref(), Some("0.147.0"));
    }

    /// P14 / R2 — immutable like the rest of the auth family. A runtime overlay
    /// would live in `cell.db` and silently outrank a later `config.json` fix,
    /// on exactly the value one fixes when the backend moves its version floor.
    #[test]
    fn oauth_client_version_update_is_rejected() {
        let raw = json!({"provider":"openai","model":"gpt-5.6-luna",
                         "auth":"oauth_subscription","auth_ref":"/tmp/a.json"});
        let p = LlmParams::parse(&raw).unwrap();
        let update = json!({"oauth_client_version":"0.148.0"})
            .as_object()
            .unwrap()
            .clone();
        assert!(
            p.apply_update(&update).is_err(),
            "the auth dimension is frozen as a family"
        );
    }

    #[test]
    fn oauth_endpoint_overrides_are_read() {
        let mut raw = oauth_raw();
        raw["oauth_token_endpoint"] = json!("http://127.0.0.1:9/token");
        raw["oauth_client_id"] = json!("client-abc");
        raw["oauth_originator"] = json!("meclaw_test");
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(
            p.oauth_token_endpoint.as_deref(),
            Some("http://127.0.0.1:9/token")
        );
        assert_eq!(p.oauth_client_id.as_deref(), Some("client-abc"));
        assert_eq!(p.oauth_originator.as_deref(), Some("meclaw_test"));
    }

    #[test]
    fn parse_rejects_non_openai_provider() {
        let raw = json!({"provider": "cohere", "model": "command-r", "api_key": "x"}); // GH #1239: not anthropic, which is listed now
        let r = LlmParams::parse(&raw);
        assert!(r.is_err());
        let err = r.unwrap_err();
        assert!(
            err.contains("openai"),
            "error must mention provider constraint: {err}"
        );
        // GH #957: the reject names the whole closed list.
        assert!(err.contains("'decisions'"), "{err}");
    }

    // ───── GH #957: the decisions provider ─────

    fn decisions_raw() -> serde_json::Value {
        json!({"provider": "decisions", "model": "", "base_url": "", "api_key": "x"})
    }

    /// GH #1410 (review M1): `partial_unit` takes `off` and `sentence` only
    /// -- an unknown unit is a spawn reject and an invalid update -- and the
    /// decisions wire refuses it by name.
    #[test]
    fn partial_unit_takes_off_and_sentence_and_decisions_refuses_it() {
        let raw = json!({"provider": "openai", "model": "m", "api_key": "k",
                         "partial_unit": "word"});
        assert!(
            LlmParams::parse(&raw).is_err(),
            "an unknown unit is a spawn reject"
        );
        let base = LlmParams::parse(&json!({"provider": "openai", "model": "m",
                                            "api_key": "k"}))
        .unwrap();
        let update = json!({"partial_unit": "word"}).as_object().unwrap().clone();
        assert!(matches!(
            base.apply_update(&update),
            Err(super::ParamUpdateError::Invalid(_))
        ));
        let update = json!({"partial_unit": "sentence"})
            .as_object()
            .unwrap()
            .clone();
        assert!(base.apply_update(&update).is_ok());
        let mut d = decisions_raw();
        d["partial_unit"] = json!("sentence");
        let err = LlmParams::parse(&d).unwrap_err();
        assert!(err.contains("partial_unit"), "{err}");
        let mut d = decisions_raw();
        d["partial_unit"] = json!("off");
        assert!(
            LlmParams::parse(&d).is_ok(),
            "off is the default, not refused"
        );
    }

    #[test]
    fn a_decisions_cell_may_be_born_without_model_and_base_url() {
        let p = LlmParams::parse(&decisions_raw()).expect("empty model is a birth value");
        assert!(p.is_decisions());
        assert_eq!(p.model, "");
    }

    #[test]
    fn a_decisions_cell_refuses_what_its_wire_cannot_carry_by_name() {
        for (key, value) in [
            ("wire_dialect", json!("chat_completions")),
            ("cache_mode", json!("implicit")),
            ("reasoning_effort", json!("low")),
            ("thinking_budget", json!(100)),
            ("provider_extra", json!({"tools": []})),
            (
                "provider_extra",
                json!({"response_format": {"type": "json_object"}}),
            ),
            ("provider_extra", json!({"stream": true})),
            ("provider_extra", json!({"tool_choice": "auto"})),
        ] {
            let mut raw = decisions_raw();
            raw[key] = value;
            let err = LlmParams::parse(&raw).expect_err(key);
            assert!(
                err.starts_with("decisions_unsupported_param"),
                "{key}: {err}"
            );
            assert!(err.contains(key), "the reject names the param: {err}");
        }
    }

    #[test]
    fn the_provider_stays_frozen_for_a_decisions_cell() {
        // GH #1273: `provider` is a package key now; the switch out of
        // decisions is refused by the run-time guard on the merge.
        let p = LlmParams::parse(&decisions_raw()).unwrap();
        let update = json!({"provider": "openai", "model": "m"})
            .as_object()
            .unwrap()
            .clone();
        let (merged, _) = p.apply_update(&update).expect("the merge parses");
        let err =
            super::check_provider_switch(&p.provider, &merged, Some("decisions"), None, &update)
                .expect_err("decisions is no switch source");
        assert!(err.contains("provider_switch_refused"), "{err}");
        let update = json!({"model": "vendor/decider-2"})
            .as_object()
            .unwrap()
            .clone();
        let (merged, _) = p.apply_update(&update).expect("model is a run-time key");
        assert_eq!(merged.model, "vendor/decider-2");
    }

    /// GH #999 (F4): the chat wire parses ONE JSON body, so a `stream: true`
    /// in the overlay would make the provider answer in SSE and every turn a
    /// parse failure. Refused at birth and on a run-time update, by name and
    /// with the reason; `stream: false` and the Responses wire (which reads
    /// SSE) stay open.
    #[test]
    fn h5_params_refuse_a_stream_on_the_chat_wire() {
        let raw = json!({"provider": "openai", "model": "m", "api_key": "k",
                         "provider_extra": {"stream": true}});
        let err = LlmParams::parse(&raw).expect_err("a stream on the chat wire");
        assert!(err.contains("provider_extra.stream"), "{err}");
        assert!(err.contains("chat wire parses one JSON body"), "{err}");

        let mut ok = raw.clone();
        ok["provider_extra"] = json!({"stream": false});
        LlmParams::parse(&ok).expect("stream false is the chat wire's own mode");
        let mut responses = raw.clone();
        responses["wire_dialect"] = json!("responses");
        LlmParams::parse(&responses).expect("the Responses wire reads a stream");

        let p =
            LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k"})).unwrap();
        let update = json!({"provider_extra": {"stream": true}})
            .as_object()
            .unwrap()
            .clone();
        match p.apply_update(&update) {
            Err(super::ParamUpdateError::Invalid(msg)) => {
                assert!(msg.contains("chat wire parses one JSON body"), "{msg}");
            }
            other => panic!("a run-time stream is refused as invalid: {other:?}"),
        }
    }

    // ───── GH #890: the provider cache and the window ─────

    #[test]
    fn cache_params_parse_and_default_off() {
        let p = LlmParams::parse(&api_key_raw()).unwrap();
        assert_eq!(p.cache_mode, CacheMode::Off, "no cache marking by default");
        assert_eq!(p.cache_ttl_s, 0, "0 = the expiry is unknown");
        assert_eq!(p.context_window, 0, "0 = no window stated");
        for (mode, want) in [
            ("off", CacheMode::Off),
            ("implicit", CacheMode::Implicit),
            ("breakpoints", CacheMode::Breakpoints),
        ] {
            let mut raw = api_key_raw();
            raw["cache_mode"] = json!(mode);
            raw["cache_ttl_s"] = json!(300);
            raw["context_window"] = json!(128_000);
            let p = LlmParams::parse(&raw).unwrap();
            assert_eq!(p.cache_mode, want, "{mode}");
            assert_eq!(p.cache_ttl_s, 300);
            assert_eq!(p.context_window, 128_000);
        }
    }

    #[test]
    fn an_unknown_cache_mode_is_refused() {
        for bad in [json!("sometimes"), json!("OFF"), json!(1), json!(null)] {
            let mut raw = api_key_raw();
            raw["cache_mode"] = bad.clone();
            let err = LlmParams::parse(&raw).unwrap_err();
            assert!(
                err.contains("cache_mode"),
                "{bad}: the error names the param: {err}"
            );
        }
    }

    /// Review focus (2): `${VAR}` substitution only ever yields a string, so a
    /// TTL or a window from the environment arrives as `"300"`. Digits are read
    /// as the number; anything else is refused by name, never guessed.
    #[test]
    fn a_ttl_or_window_from_an_env_substitution_is_read_as_a_number() {
        let mut raw = api_key_raw();
        raw["cache_ttl_s"] = json!("3600");
        raw["context_window"] = json!("200000");
        let p = LlmParams::parse(&raw).unwrap();
        assert_eq!(p.cache_ttl_s, 3600);
        assert_eq!(p.context_window, 200_000);
        for key in ["cache_ttl_s", "context_window", "max_output"] {
            for bad in [
                json!("3OO"),
                json!(""),
                json!(" 300"),
                json!(-1),
                json!(1.5),
                json!(true),
            ] {
                let mut raw = api_key_raw();
                raw[key] = bad.clone();
                let err = LlmParams::parse(&raw).unwrap_err();
                assert!(
                    err.contains(key),
                    "{key}={bad}: the error names the param: {err}"
                );
            }
        }
    }

    #[test]
    fn the_cache_keys_are_package_keys() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        for key in ["cache_mode", "cache_ttl_s", "context_window"] {
            assert!(MODEL_PACKAGE_KEYS.contains(&key), "{key} is no package key");
            assert!(KNOWN_PARAM_KEYS.contains(&key), "{key} unknown");
            assert!(!IMMUTABLE_PARAM_KEYS.contains(&key), "{key} immutable");
        }
        let p = LlmParams::parse(&api_key_raw()).unwrap();
        let upd = json!({"cache_mode": "implicit", "cache_ttl_s": 300, "context_window": 64000})
            .as_object()
            .unwrap()
            .clone();
        let (merged, overlay) = p.apply_update(&upd).unwrap();
        assert_eq!(merged.cache_mode, CacheMode::Implicit);
        assert_eq!(merged.cache_ttl_s, 300);
        assert_eq!(merged.context_window, 64_000);
        assert_eq!(overlay.len(), 3, "{overlay:?}");
        let bad = json!({"cache_mode": "always"}).as_object().unwrap().clone();
        assert!(matches!(
            p.apply_update(&bad),
            Err(super::ParamUpdateError::Invalid(_))
        ));
    }
}
