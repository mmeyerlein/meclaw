//! GH #853: the model package on the run-time path — who may change it, and
//! how its state is made visible.
//!
//! Two small, pure pieces the cell's params step uses:
//!
//! - [`touches_package`]: does a `params` slot name (or reset) a key of
//!   [`MODEL_PACKAGE_KEYS`]? On a turn message such a slot is not applied —
//!   a conversation cannot change the model it talks to (cells know no
//!   sender, so the FORM of the message decides: params-only = operator).
//! - [`params_line`]: the one stderr line with the effective package and each
//!   key's source (`start` | `overlay`). Written on every update and every
//!   restore. Without `package_line` a params-only message answers with it
//!   instead of an emission, because an out-edge would take an emission for
//!   a model answer or dead-letter it as `no_route` (OR-SN.L2.1); with it on,
//!   [`package_line`] is the one emission (GH #1449).

use crate::llm::package_schema::SchemaKeys;
use crate::llm::params::{
    CacheMode, LlmParams, MODEL_PACKAGE_KEYS, PACKAGE_LINE_TRIGGER_KEYS, WireDialect,
};
use crate::params_overlay::RESET_KEY;
use meclaw_core::serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// The `tracing` target of the params line — one place to filter it.
pub(crate) const PARAMS_LOG_TARGET: &str = "meclaw::llm::params";

/// True iff `update` sets a package key or resets one.
pub(crate) fn touches_package(update: &Map<String, Value>) -> bool {
    touches_package_in(&MODEL_PACKAGE_KEYS, update)
}

/// GH #1678: [`touches_package`] against the package keys of a schema.
pub(crate) fn touches_package_in(keys: &[&str], update: &Map<String, Value>) -> bool {
    update.iter().any(|(key, value)| {
        if key == RESET_KEY {
            // A malformed `$reset` counts as touching: on a turn it is not
            // applied either way, and the params-only path reports the shape.
            return value.as_array().is_none_or(|names| {
                names
                    .iter()
                    .any(|n| n.as_str().is_none_or(|n| keys.contains(&n)))
            });
        }
        keys.contains(&key.as_str())
    })
}

/// GH #1449: the `route` of the package line.
pub const PACKAGE_ROUTE: &str = "package";

/// GH #1449: the hop keys the package line carries, with their JSON type.
/// Kept apart from [`crate::llm::output::HOP_KEYS`]: only a cell with
/// `package_line` on writes them, so only such a cell declares them (the
/// template sweep `gh1449_an_llm_cell_tells_the_curator_its_package`).
pub const PACKAGE_HOP_KEYS: &[(&str, &str)] = &[("route", "string"), ("package_of", "string")];

/// GH #1449: the keys of the body slot `package` -- the model id and the
/// fields the curator cuts a window by (`input_soft`, `input_hard`,
/// `max_output`, `price_tiers`, `cache_mode`, `cache_ttl_s`, `wire_dialect`,
/// `supported_params`, `chars_per_token`, and since GH #1532
/// `tokens_per_image`, the row's image cost the curator and its producers
/// weigh an inline image with, and since GH #1665 `tool_form`, whether the
/// model writes its tool calls as code, and since GH #1665 (R-34-3) `provider`,
/// the provider of the catalogue row, so a reader learns from the row and not
/// from a name which target is a decider). Each key is always present; one the package
/// does not state is `null`, so the reader falls back exactly where it did
/// before the line existed. GH #1678 (R-W3-4): the list is the
/// `package_line_keys` of `templates/llm-registry/package-schema.json`; a key
/// the code below does not know carries the param's value as the params
/// serialize it (`null` when unset).
pub static PACKAGE_LINE_KEYS: SchemaKeys = SchemaKeys::new(|s| s.package_line_keys.as_slice());

/// D58 target (GH #1483): true iff `update` sets or resets a key the line
/// carries beside the package ([`PACKAGE_LINE_TRIGGER_KEYS`]).
fn touches_line_slot(update: &Map<String, Value>) -> bool {
    update.iter().any(|(key, value)| {
        if key == RESET_KEY {
            return value.as_array().is_some_and(|names| {
                names.iter().any(|n| {
                    n.as_str()
                        .is_some_and(|n| PACKAGE_LINE_TRIGGER_KEYS.contains(&n))
                })
            });
        }
        PACKAGE_LINE_TRIGGER_KEYS.contains(&key.as_str())
    })
}

/// GH #1449: whether a params-only update gets the package line: the cell has
/// `package_line` on, and the slot touched a package key -- or is empty, the
/// question (one round trip, no polling). D58 target (GH #1483): or the slot
/// set or reset a key the line carries beside the package.
pub(crate) fn wants_package_line(params: &LlmParams, update: &Map<String, Value>) -> bool {
    params.package_line
        && (update.is_empty() || touches_package(update) || touches_line_slot(update))
}

/// GH #1449: the package line of `params`, sent by the cell at `own` (the
/// path the substrate stamps on its sink, never a value from the message).
/// The price ladder is the one the tap stamps as `hop.price_tiers`.
pub(crate) fn package_line(own: &str, params: &LlmParams) -> Value {
    package_line_in(&PACKAGE_LINE_KEYS, own, params)
}

/// GH #1678: [`package_line`] with the line keys of a schema.
pub(crate) fn package_line_in(keys: &[&str], own: &str, params: &LlmParams) -> Value {
    let full = line_values(params);
    let mut serialized: Option<Value> = None;
    let mut package = Map::new();
    for key in keys {
        let value = match full.get(*key) {
            Some(v) => v.clone(),
            None => serialized
                .get_or_insert_with(|| {
                    meclaw_core::serde_json::to_value(params).unwrap_or(Value::Null)
                })
                .get(*key)
                .cloned()
                .unwrap_or(Value::Null),
        };
        package.insert((*key).to_string(), value);
    }
    // D58 target (GH #1483, OR-d58-2.target.2): the profile and the order of
    // the system part travel in slots of their own beside `package`, whose
    // keys stay the registry's.
    meclaw_core::serde_json::json!({
        "header": {"route": PACKAGE_ROUTE, "package_of": own},
        "messages": [],
        "package": Value::Object(package),
        "window_profile": params.window_profile.clone(),
        "system_order": params.system_order.clone(),
    })
}

/// The line value of every key the line always knew, in its own form.
fn line_values(params: &LlmParams) -> Map<String, Value> {
    let stated_u = |n: u64| {
        if n > 0 { Value::from(n) } else { Value::Null }
    };
    let cache_mode = match params.cache_mode {
        CacheMode::Off => "off",
        CacheMode::Implicit => "implicit",
        CacheMode::Breakpoints => "breakpoints",
    };
    let wire = match params.effective_wire_dialect() {
        WireDialect::ChatCompletions => "chat_completions",
        WireDialect::Responses => "responses",
    };
    let mut package = Map::new();
    package.insert("model".into(), Value::from(params.model.clone()));
    package.insert("input_soft".into(), stated_u(params.input_soft));
    package.insert("input_hard".into(), stated_u(params.input_hard));
    package.insert("max_output".into(), stated_u(params.max_output));
    package.insert(
        "price_tiers".into(),
        Value::Array(crate::llm::output::price_ladder(params)),
    );
    package.insert("cache_mode".into(), Value::from(cache_mode));
    package.insert("cache_ttl_s".into(), stated_u(params.cache_ttl_s));
    package.insert("wire_dialect".into(), Value::from(wire));
    package.insert(
        "supported_params".into(),
        params
            .supported_params
            .as_ref()
            .map(|names| Value::Array(names.iter().cloned().map(Value::String).collect()))
            .unwrap_or(Value::Null),
    );
    package.insert(
        "chars_per_token".into(),
        if params.chars_per_token.is_finite() && params.chars_per_token > 0.0 {
            Value::from(params.chars_per_token)
        } else {
            Value::Null
        },
    );
    // GH #1532: the row's image cost beside its rate; 0 is "not stated".
    package.insert(
        "tokens_per_image".into(),
        if params.tokens_per_image > 0 {
            Value::from(params.tokens_per_image)
        } else {
            Value::Null
        },
    );
    // GH #1665 (R-78-4): the form the model writes its tool calls in; null is
    // the classic form, so a curator that reads no form reads the old line.
    package.insert(
        "tool_form".into(),
        match params.tool_form {
            Some(crate::llm::params::ToolForm::Code) => Value::from("code"),
            None => Value::Null,
        },
    );
    // GH #1665 (R-34-3, review I1 of strand rang): the provider of the row,
    // so a reader learns from the row, never from a name, which target is a
    // decider (`decisions`). Always set, also while `model` is still empty.
    package.insert("provider".into(), Value::from(params.provider.clone()));
    // Review M2 (Fix-Runde 4): a file may name `base_url` as a line key; its
    // form here drops any userinfo, as `params_line` does, so the
    // serialized fallback below never carries a credential onto the line.
    package.insert(
        "base_url".into(),
        params
            .base_url
            .as_deref()
            .map(|u| Value::from(without_userinfo(u)))
            .unwrap_or(Value::Null),
    );
    package
}

/// The package keys a slot names, in the constant's order — for the line
/// that says a turn's slot was not applied.
pub(crate) fn package_keys_in(update: &Map<String, Value>) -> Vec<&'static str> {
    MODEL_PACKAGE_KEYS
        .iter()
        .copied()
        .filter(|k| update.contains_key(*k))
        .chain(update.contains_key(RESET_KEY).then_some(RESET_KEY))
        .collect()
}

/// `llm: params <path> model=<m>[start] … (overlay: <keys>)`.
///
/// Only package keys, and only those with a value. Never a secret: `api_key`
/// and the credential keys are not package keys, a `base_url` loses any
/// userinfo, `provider_extra` shows its keys only (a provider knob may carry
/// anything), and `model_prompt` shows length and the first 8 hex digits of
/// its sha256 — enough to tell two prompts apart, nothing to read.
pub(crate) fn params_line(path: &str, params: &LlmParams, overlay: &Map<String, Value>) -> String {
    let source = |key: &str| {
        if overlay.contains_key(key) {
            "overlay"
        } else {
            "start"
        }
    };
    let mut parts: Vec<String> = Vec::new();
    for key in MODEL_PACKAGE_KEYS.iter() {
        let value = match *key {
            "model" => Some(params.model.clone()),
            "base_url" => params.base_url.as_deref().map(without_userinfo),
            "wire_dialect" => Some(
                match params.effective_wire_dialect() {
                    crate::llm::params::WireDialect::ChatCompletions => "chat_completions",
                    crate::llm::params::WireDialect::Responses => "responses",
                }
                .to_string(),
            ),
            "reasoning_effort" => params.reasoning_effort.clone(),
            "reasoning_wire" => Some(
                match params.reasoning_wire {
                    crate::llm::params::ReasoningWire::Nested => "nested",
                    crate::llm::params::ReasoningWire::TopLevel => "top_level",
                }
                .to_string(),
            ),
            "reasoning" => params.reasoning.as_ref().map(|r| r.to_string()),
            "thinking_budget" => params.thinking_budget.map(|b| b.to_string()),
            // GH #1037: 0 = the cell names no cap; the line then shows the
            // budget the request carries, marked as derived.
            "max_tokens" => Some(if params.max_tokens > 0 {
                params.max_tokens.to_string()
            } else {
                format!("auto:{}", params.effective_max_tokens())
            }),
            "temperature" => Some(params.temperature.to_string()),
            "external_timeout_ms" => Some(params.external_timeout_ms.to_string()),
            "provider_extra" => (!params.provider_extra.is_empty()).then(|| {
                let keys: Vec<&str> = params.provider_extra.keys().map(String::as_str).collect();
                format!("{{{}}}", keys.join(","))
            }),
            "model_prompt" => params
                .model_prompt
                .as_deref()
                .filter(|m| !m.is_empty())
                .map(|m| {
                    let digest = Sha256::digest(m.as_bytes());
                    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
                    format!("len:{},sha:{hex}", m.len())
                }),
            // GH #890: shown only when they say something, so the line of a
            // cell that sets none of them stays the line it always was.
            "cache_mode" => match params.cache_mode {
                CacheMode::Off => None,
                CacheMode::Implicit => Some("implicit".to_string()),
                CacheMode::Breakpoints => Some("breakpoints".to_string()),
            },
            "cache_ttl_s" => (params.cache_ttl_s > 0).then(|| params.cache_ttl_s.to_string()),
            "context_window" => {
                (params.context_window > 0).then(|| params.context_window.to_string())
            }
            // GH #993: shown only when the model names its params, so the
            // line of a cell without a list stays the line it always was.
            "supported_params" => params
                .supported_params
                .as_ref()
                .map(|names| format!("[{}]", names.join(","))),
            "max_output" => (params.max_output > 0).then(|| params.max_output.to_string()),
            // R-HK-15/16: shown only when stated.
            "input_soft" => (params.input_soft > 0).then(|| params.input_soft.to_string()),
            "input_hard" => (params.input_hard > 0).then(|| params.input_hard.to_string()),
            "cost_in" => (params.cost_in > 0.0).then(|| params.cost_in.to_string()),
            "cost_cached_in" => {
                (params.cost_cached_in > 0.0).then(|| params.cost_cached_in.to_string())
            }
            // GH #1431: shown only when stated.
            "cost_cache_write" => {
                (params.cost_cache_write > 0.0).then(|| params.cost_cache_write.to_string())
            }
            // GH #1318: shown only when the row has steps -- each as
            // `<above_input>:<cost_in>/<cost_out>`.
            "price_tiers" => (!params.price_tiers.is_empty()).then(|| {
                let steps: Vec<String> = params
                    .price_tiers
                    .iter()
                    .map(|t| format!("{}:{}/{}", t.above_input, t.cost_in, t.cost_out))
                    .collect();
                format!("[{}]", steps.join(","))
            }),
            // GH #1085: shown only when the row states them.
            "chars_per_token" => {
                (params.chars_per_token > 0.0).then(|| params.chars_per_token.to_string())
            }
            "tokens_per_image" => {
                (params.tokens_per_image > 0).then(|| params.tokens_per_image.to_string())
            }
            // GH #1260: shown only when the host cannot force a call.
            "tool_choice_required" => (!params.tool_choice_required).then(|| "false".to_string()),
            // GH #1273: shown once a push moved them, so the line of a cell on
            // its birth provider stays the line it always was. A ref is a
            // vault NAME, never a secret.
            "provider" => overlay
                .contains_key("provider")
                .then(|| params.provider.clone()),
            "credential_ref" => params.credential_ref.clone().filter(|r| !r.is_empty()),
            // GH #1350 (I1): shown only when stated.
            "output_tps" => (params.output_tps > 0).then(|| params.output_tps.to_string()),
            // GH #1558: shown only when stated, as the stamp an answer carries
            // (`decision.calibration`), so a line and an answer match by eye.
            "decision_calibration" => params
                .decision_calibration
                .as_ref()
                .map(|c| format!("sha:{}", c.sha12())),
            // GH #1665: shown only when stated, so the line of a classic
            // model stays the line it always was.
            "tool_form" => params.tool_form.map(|_| "code".to_string()),
            _ => None,
        };
        if let Some(v) = value {
            parts.push(format!("{key}={v}[{}]", source(key)));
        }
    }
    // GH #858: the requirement is no package key and never in the overlay (it
    // is immutable), but it is what the registry chose the package FOR. Its
    // hash is the one the registry keys its translation by -- sha256 of the
    // trimmed prose -- so a line and a `show` row can be matched by eye; the
    // prose itself is a `show` away and would make every line a paragraph.
    if let Some(req) = params
        .requirement
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        let digest = Sha256::digest(req.as_bytes());
        let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
        parts.push(format!("requirement=len:{},sha:{hex}[start]", req.len()));
    }
    let mut keys: Vec<&str> = overlay.keys().map(String::as_str).collect();
    keys.sort_unstable();
    format!(
        "llm: params {path} {} (overlay: {})",
        parts.join(" "),
        if keys.is_empty() {
            "-".to_string()
        } else {
            keys.join(",")
        }
    )
}

/// OR-KX-C1: the line that says `breakpoints` runs as `implicit` here.
///
/// The Responses wire has no block marks, so a cell on it that is told
/// `breakpoints` sends the `prompt_cache_key` of `implicit` instead. A hard
/// refusal would break a registry assignment at run time; silence would leave
/// an operator believing in marks that never travel. Written beside the params
/// line, on every restore and every update -- where the params are parsed.
pub(crate) fn cache_note(path: &str, params: &LlmParams) -> Option<String> {
    (params.cache_mode == CacheMode::Breakpoints
        && params.effective_wire_dialect() == WireDialect::Responses)
        .then(|| {
            format!(
                "llm: params {path} cache_mode=breakpoints runs as implicit: the responses \
                 wire carries no cache marks, only prompt_cache_key"
            )
        })
}

/// GH #1350 (review M2): the line that says `tool_call_limit` does not act
/// on this wire. Only the chat-completions wire streams and counts; on the
/// Messages and the Responses wire the dispatcher's budget stays the bound.
/// Since a registry push can move a cell onto such a wire at run time, the
/// guard would otherwise fall away in silence. A WARN, not a refusal: the
/// model change is the operator's, and the round is still bounded downstream.
/// Written beside the params line, on every restore and every update.
pub(crate) fn tool_call_limit_note(path: &str, params: &LlmParams) -> Option<String> {
    if params.tool_call_limit == 0 {
        return None;
    }
    let wire = if params.is_anthropic() {
        "messages"
    } else if params.effective_wire_dialect() == WireDialect::Responses {
        "responses"
    } else {
        return None;
    };
    Some(format!(
        "llm: params {path} tool_call_limit={} has no effect on the {wire} wire: only the \
         chat_completions wire stops a round at the limit",
        params.tool_call_limit
    ))
}

/// A URL for a log line: userinfo, query and fragment dropped, the rest as
/// given. An endpoint may carry its key as `?key=…` (review of L2, M-3), and
/// this line goes to stderr on every update and restore.
fn without_userinfo(raw: &str) -> String {
    match reqwest::Url::parse(raw) {
        Ok(mut url) => {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_query(None);
            url.set_fragment(None);
            url.to_string()
        }
        Err(_) => "<unparsable>".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meclaw_core::serde_json::json;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    /// GH #1678 pin (b): a key the schema file names is a package key and a
    /// key of the line, with no line of Rust that knows it -- `http_referer`
    /// stands in for a new field (a param, no package key in the shipped
    /// file). Review I4 (Fix-Runde 4): the pin installs the shipped file and
    /// reads the changed one from a template root of its own, so both halves
    /// compare against real lists.
    #[test]
    fn a_new_key_is_taken_from_the_schema_file_alone() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        use crate::llm::package_schema::{load_package_schema, schema_path};
        assert!(
            MODEL_PACKAGE_KEYS.contains(&"model") && PACKAGE_LINE_KEYS.contains(&"provider"),
            "the shipped file is installed"
        );
        let update = obj(json!({"http_referer": "https://example.com"}));
        assert!(
            !touches_package(&update),
            "the shipped file does not name it"
        );
        let repo = meclaw_testing::package_schema::repo_templates();
        let mut changed: Value = meclaw_core::serde_json::from_str(
            &std::fs::read_to_string(schema_path(&repo)).unwrap(),
        )
        .unwrap();
        for list in ["model_package_keys", "package_line_keys"] {
            changed[list]
                .as_array_mut()
                .unwrap()
                .push(json!("http_referer"));
        }
        let td = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(td.path().join("llm-registry")).unwrap();
        std::fs::write(schema_path(td.path()), changed.to_string()).unwrap();
        let schema = load_package_schema(td.path())
            .expect("the changed file is taken")
            .expect("the changed file is there");
        assert!(touches_package_in(&schema.model_package_keys, &update));
        let p = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "k",
            "http_referer": "https://example.com", "package_line": true,
        }))
        .unwrap();
        let sorted_keys = |line: &Value| {
            let mut keys: Vec<String> = line["package"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            keys.sort_unstable();
            keys
        };
        let line = package_line_in(&schema.package_line_keys, "/a", &p);
        let mut want: Vec<String> = PACKAGE_LINE_KEYS.iter().map(|k| k.to_string()).collect();
        want.push("http_referer".into());
        want.sort_unstable();
        assert_eq!(sorted_keys(&line), want, "{line}");
        assert_eq!(
            line["package"]["http_referer"], "https://example.com",
            "{line}"
        );
        // The shipped file keeps the line it always carried.
        let shipped = package_line("/a", &p);
        let mut want: Vec<String> = PACKAGE_LINE_KEYS.iter().map(|k| k.to_string()).collect();
        want.sort_unstable();
        assert_eq!(sorted_keys(&shipped), want, "{shipped}");
        assert_eq!(shipped["package"]["provider"], "openai", "{shipped}");
    }

    /// Review M2 (Fix-Runde 4): a line key named by a file but without a
    /// form of its own never carries a `base_url` userinfo onto the line.
    #[test]
    fn a_line_base_url_carries_no_userinfo() {
        let p = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "k",
            "base_url": "https://user:secret@example.com/v1",
        }))
        .unwrap();
        let line = package_line_in(&["model", "base_url"], "/a", &p);
        let url = line["package"]["base_url"].as_str().unwrap_or_default();
        assert!(url.contains("example.com"), "{line}");
        assert!(!url.contains("secret") && !url.contains("user"), "{line}");
    }

    #[test]
    fn a_package_key_or_its_reset_touches_the_package() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        assert!(touches_package(&obj(json!({"model": "m"}))));
        assert!(touches_package(&obj(json!({"$reset": ["base_url"]}))));
        assert!(touches_package(&obj(json!({"$reset": "model"}))));
        assert!(!touches_package(&obj(
            json!({"http_referer": "https://example.com"})
        )));
        assert!(!touches_package(&obj(json!({"$reset": ["x_title"]}))));
    }

    #[test]
    fn the_line_hides_secrets_and_names_sources() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        let p = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "sk-secret",
            "base_url": "http://user:pw@127.0.0.1:1/v1",
            "provider_extra": {"seed": 7},
            "model_prompt": "quirks",
        }))
        .unwrap();
        let line = params_line("/a", &p, &obj(json!({"model": "m"})));
        assert!(
            line.starts_with("llm: params /a model=m[overlay] "),
            "{line}"
        );
        assert!(
            line.contains("base_url=http://127.0.0.1:1/v1[start]"),
            "{line}"
        );
        assert!(line.contains("provider_extra={seed}[start]"), "{line}");
        assert!(line.contains("model_prompt=len:6,sha:"), "{line}");
        for secret in ["sk-secret", "user:", "quirks"] {
            assert!(!line.contains(secret), "{secret} in {line}");
        }
        assert!(line.ends_with("(overlay: model)"), "{line}");
    }

    /// Review of L2, M-3: a key in the query never reaches the line.
    #[test]
    fn the_line_drops_query_and_fragment_of_the_endpoint() {
        assert_eq!(
            without_userinfo("https://u:p@host.example/v1?key=SECRET#frag"),
            "https://host.example/v1"
        );
    }

    #[test]
    fn the_line_names_the_requirement_by_the_registrys_hash() {
        let prose = "Answers one person briefly; fast and cheap.";
        let p = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "k",
            "requirement": format!("  {prose}\n"),
        }))
        .unwrap();
        let line = params_line("/a", &p, &Map::new());
        let digest = Sha256::digest(prose.as_bytes());
        let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
        assert!(
            line.contains(&format!("requirement=len:{},sha:{hex}[start]", prose.len())),
            "{line}"
        );
        assert!(
            !line.contains("briefly"),
            "the prose stays out of the line: {line}"
        );
        let bare =
            LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k"})).unwrap();
        assert!(!params_line("/a", &bare, &Map::new()).contains("requirement"));
    }

    /// GH #890: the three cache keys show when they say something, and a cell
    /// that sets none of them writes the line it always wrote.
    #[test]
    fn the_line_names_the_cache_keys_only_when_set() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        let bare =
            LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k"})).unwrap();
        let line = params_line("/a", &bare, &Map::new());
        for key in ["cache_mode", "cache_ttl_s", "context_window"] {
            assert!(!line.contains(key), "{key} in {line}");
        }
        let p = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "k",
            "cache_mode": "breakpoints", "cache_ttl_s": 300, "context_window": 64000,
        }))
        .unwrap();
        let line = params_line("/a", &p, &obj(json!({"cache_ttl_s": 300})));
        assert!(line.contains("cache_mode=breakpoints[start]"), "{line}");
        assert!(line.contains("cache_ttl_s=300[overlay]"), "{line}");
        assert!(line.contains("context_window=64000[start]"), "{line}");
    }

    /// GH #1037: a cell without its own cap shows the budget its request
    /// carries as derived, and the model's limit when a package stated one.
    #[test]
    fn gh1037_the_line_names_the_budget_and_its_source() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        let bare =
            LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k"})).unwrap();
        let line = params_line("/a", &bare, &Map::new());
        assert!(line.contains("max_tokens=auto:32768[start]"), "{line}");
        assert!(!line.contains("max_output"), "{line}");
        let p = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "k", "max_output": 65536,
        }))
        .unwrap();
        let line = params_line("/a", &p, &obj(json!({"max_output": 65536})));
        assert!(line.contains("max_tokens=auto:65536[start]"), "{line}");
        assert!(line.contains("max_output=65536[overlay]"), "{line}");
    }

    /// OR-KX-C1: `breakpoints` on the Responses wire is `implicit`, and that is
    /// said once per params change, not silently.
    #[test]
    fn breakpoints_on_the_responses_wire_is_named_as_implicit() {
        let raw = |mode: &str, dialect: &str| {
            LlmParams::parse(&json!({
                "provider": "openai", "model": "m", "api_key": "k",
                "cache_mode": mode, "wire_dialect": dialect,
            }))
            .unwrap()
        };
        let note = cache_note("/a", &raw("breakpoints", "responses")).expect("a note");
        assert!(note.contains("/a") && note.contains("implicit"), "{note}");
        assert!(cache_note("/a", &raw("breakpoints", "chat_completions")).is_none());
        assert!(cache_note("/a", &raw("implicit", "responses")).is_none());
        assert!(cache_note("/a", &raw("off", "responses")).is_none());
    }

    /// GH #1350 (review M2): a limit off the chat wire is said, once per
    /// parse; on the chat wire and without a limit nothing is said.
    #[test]
    fn a_tool_call_limit_off_the_chat_wire_is_said() {
        let p = |extra: Value| {
            let mut raw = json!({"provider": "openai", "model": "m", "api_key": "k",
                                 "tool_call_limit": 16});
            for (k, v) in extra.as_object().unwrap() {
                raw[k] = v.clone();
            }
            LlmParams::parse(&raw).unwrap()
        };
        let note = tool_call_limit_note("/a", &p(json!({"wire_dialect": "responses"})))
            .expect("a note on the responses wire");
        assert!(note.contains("/a") && note.contains("responses"), "{note}");
        let anthropic = p(json!({"provider": "anthropic", "wire_dialect": null,
                                 "base_url": "https://api.anthropic.com"}));
        assert!(
            tool_call_limit_note("/a", &anthropic).is_some_and(|n| n.contains("messages")),
            "a note on the messages wire"
        );
        assert!(tool_call_limit_note("/a", &p(json!({}))).is_none());
        assert!(
            tool_call_limit_note(
                "/a",
                &p(json!({"tool_call_limit": 0, "wire_dialect": "responses"}))
            )
            .is_none()
        );
    }

    /// GH #1532: the image cost of the row travels in the package line like
    /// `chars_per_token`, so the curator and its producers weigh an image at
    /// the row of the model whose window they measure; a row without one
    /// leaves the key `null` (the reader keeps its fallback of 1024).
    #[test]
    fn gh_d583_raten_the_package_line_carries_the_rows_image_cost() {
        meclaw_testing::install_repo_package_schema(crate::llm::package_schema::install_from);
        let with = LlmParams::parse(&json!({
            "provider": "openai", "model": "m", "api_key": "k", "tokens_per_image": 1600,
        }))
        .unwrap();
        let line = package_line("/a", &with);
        assert_eq!(line["package"]["tokens_per_image"], 1600, "{line}");
        assert!(PACKAGE_LINE_KEYS.contains(&"tokens_per_image"));
        let without =
            LlmParams::parse(&json!({"provider": "openai", "model": "m", "api_key": "k"})).unwrap();
        let line = package_line("/a", &without);
        let pkg = line["package"].as_object().expect("package is an object");
        assert!(pkg.contains_key("tokens_per_image"), "{line}");
        assert!(pkg["tokens_per_image"].is_null(), "{line}");
        assert!(pkg["chars_per_token"].is_null(), "{line}");
    }
}
