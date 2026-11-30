//! GH #1657 (R-34-3) -- the catalog line of a target names its provider,
//! and `./policy` hands it on to `./history` with the target's limits.
//!
//! WHY this file exists: what a decider is, the target's catalog line says
//! (`provider` "decisions", as `talky/decide` ships it), never a name and
//! never a list of names. `./history` learns a target's line only by message
//! (lane `in_limits`, sent by `./policy` for every package line it takes on
//! `in_catalog` or `in_limits_row`), so the provider has to ride that
//! message. Before, `./policy` sent only `input_soft`, `chars_per_token` and
//! `tokens_per_image`, and it dropped the line of `talky/decide` outright:
//! that cell ships `model` "" ("a row without a model"), so `./history`
//! never heard of it. Now the provider rides along when the line names one,
//! and a line that names a provider but no model still arrives (as limits;
//! no catalogue row is kept of it). A line without a provider is the bytes of
//! before.
//!
//! Runs the shipped `./policy` for one message, no hive around it.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{self as sj, Map, Value, json};

/// The class of the deciders: the provider of a decider's catalog line.
const DECIDERS: &str = "decisions";

/// What the shipped `./policy` emits for the package line `row` of the model
/// cell `cell` of talky arriving on `lane`, and what it said on stderr.
fn policy_on(lane: &str, cell: &str, row: Value) -> (Vec<Value>, String) {
    let mut params = obj(cell_config("policy")["params"].clone());
    params.remove("script_inline");
    let doc = json!({
        "envelope": {"header": {"context": {},
                                "hop": {"route": lane, "package_of": format!("/talky/{cell}")}},
                     "target": "/x/curator/policy",
                     "reply_to": ""},
        "body": {"messages": [], "package": row, "window_profile": {}, "system_order": []},
        "params": Value::Object(params),
    })
    .to_string();
    let out = run_python(&script_of("policy"), &doc);
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "./policy fails on {lane}: {err}");
    let msgs: Vec<Value> = sj::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}", String::from_utf8_lossy(&out.stdout)));
    (msgs, err)
}

/// The `limits` of every `in_limits` message `./policy` sends.
fn limits_sent(msgs: &[Value]) -> Vec<Map<String, Value>> {
    msgs.iter()
        .filter(|m| m["header"]["route"] == "in_limits")
        .map(|m| m["limits"].as_object().cloned().unwrap_or_default())
        .collect()
}

fn line(model: &str, provider: Option<&str>) -> Value {
    let mut row = json!({"model": model, "input_soft": 8000, "input_hard": 32000,
                         "chars_per_token": 3});
    if let Some(p) = provider {
        row["provider"] = json!(p);
    }
    row
}

#[test]
fn each_target_carries_the_provider_of_its_own_line() {
    if !shipped() {
        return;
    }
    for lane in ["in_limits_row", "in_catalog"] {
        // Named like nothing, but its line is a decider's ...
        let (kettle, err) = policy_on(lane, "kettle", line("test/kettle", Some(DECIDERS)));
        // ... and named like the shipped decider, but its line another's.
        let (decide, err2) = policy_on(lane, "decide", line("test/judge", Some("openai")));
        for (target, msgs, provider, err) in [
            ("kettle", &kettle, DECIDERS, &err),
            ("decide", &decide, "openai", &err2),
        ] {
            let sent = limits_sent(msgs);
            assert_eq!(
                sent.len(),
                1,
                "{lane}: one in_limits for {target}: {msgs:?} {err}"
            );
            assert_eq!(sent[0]["target"], json!(target), "{lane}: {sent:?}");
            assert_eq!(
                sent[0].get("provider"),
                Some(&json!(provider)),
                "{lane}: the limits of {target} name the provider of its own line: {sent:?}"
            );
            assert_eq!(sent[0]["input_soft"], json!(8000), "{lane}: {sent:?}");
        }
    }
}

#[test]
fn a_line_without_a_model_arrives_when_it_names_a_provider() {
    if !shipped() {
        return;
    }
    // talky's `./decide` ships `model` "" and `provider` "decisions".
    for lane in ["in_limits_row", "in_catalog"] {
        let (msgs, err) = policy_on(lane, "decide", json!({"model": "", "provider": DECIDERS}));
        let sent = limits_sent(&msgs);
        assert_eq!(
            sent.len(),
            1,
            "{lane}: the line is not dropped: {msgs:?} {err}"
        );
        assert_eq!(sent[0]["target"], json!("decide"), "{sent:?}");
        assert_eq!(sent[0].get("provider"), Some(&json!(DECIDERS)), "{sent:?}");
        assert!(
            !err.contains("without a cell or a model"),
            "{lane}: nothing parked: {err}"
        );
        // A row without a model is no catalogue row (OR-d38-3.c3a.3): only
        // the limits travel, nothing is stored.
        assert!(
            msgs.iter().all(|m| m["header"]["route"] == "in_limits"),
            "{lane}: no catalogue row of a line without a model: {msgs:?}"
        );
    }
}

#[test]
fn without_a_provider_the_line_is_the_bytes_of_before() {
    if !shipped() {
        return;
    }
    for lane in ["in_limits_row", "in_catalog"] {
        let (msgs, err) = policy_on(lane, "decide", line("test/judge", None));
        let sent = limits_sent(&msgs);
        assert_eq!(sent.len(), 1, "{lane}: {msgs:?} {err}");
        assert_eq!(
            Value::Object(sent[0].clone()),
            json!({"target": "decide", "input_soft": 8000, "chars_per_token": 3}),
            "{lane}: the limits of a line without a provider are the ones of before"
        );
        // A line with neither model nor provider is dropped as before.
        let (none, err) = policy_on(lane, "decide", json!({"model": ""}));
        assert!(none.is_empty(), "{lane}: dropped: {none:?}");
        assert!(
            err.contains("without a cell or a model -- dropped"),
            "{lane}: the park of before: {err}"
        );
    }
}
