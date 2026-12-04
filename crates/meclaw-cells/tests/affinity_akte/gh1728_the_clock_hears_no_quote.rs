//! GH #1728 (affinity 4.0.x) -- the order to the clock carries no lane state.
//!
//! WHY: the push debounce an accepted write arms leaves the gate in the run
//! that answers the store, and the edge `./gate -> ./clock` did not clear the
//! lane state that answer brought back (`context.aff_carry`, `aff_phase`).
//! The words of the person rode along to the timer cell in every `propose`,
//! after a verdict had emptied them from every table. The clock here is a
//! stand-in that reports the header it was handed; the pin reads its hop and
//! its context.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The clock stand-in: every order it is handed comes back out as its header.
const CLOCK: &str = r#"
import sys, json
doc = json.load(sys.stdin)
head = (doc.get("envelope") or {}).get("header") or {}
seen = {"hop": head.get("hop") or {}, "context": head.get("context") or {}}
sys.stdout.write(json.dumps({"header": {"route": "clock_heard"},
    "messages": [{"origin": "assistant", "type": "text", "text": json.dumps(seen)}]}))
"#;

fn clock_stand_in() -> Value {
    json!({
        "cell": {"type": "code"},
        "params": {"runner": "python3", "script_inline": CLOCK, "external_timeout_ms": 15000},
        "contract": {
            "version": "1.0.0",
            "settings": {},
            "multi_send_capable": true,
            "emits": {
                "body": {"messages": {"type": "array", "required": true}},
                "hop": {"route": {"type": "string", "values": ["clock_heard"], "required": false}}
            },
            "consumes": {},
            "capabilities": ["shell:exec"]
        },
        "description": {
            "purpose": "Test stand-in for the timer cell of the affinity hive.",
            "use_when": "Test fixture only.",
            "not_in_scope": "Not a template."
        }
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_the_clock_hears_no_quote() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    build_tree(&td, &root, Some(JUDGE), &[]);
    let hive = td.path().join("main/affinity");
    std::fs::write(
        hive.join("clock/config.json"),
        meclaw_core::serde_json::to_string_pretty(&clock_stand_in()).unwrap(),
    )
    .unwrap();
    let p = hive.join("config.json");
    let mut graph = read_json(&p);
    graph["params"]["graph"]["edges"]
        .as_array_mut()
        .expect("the hive's edges")
        .push(json!({"from": "./clock", "to": "/sink",
                     "condition": "has(hop.route) && hop.route == 'clock_heard'"}));
    std::fs::write(
        &p,
        meclaw_core::serde_json::to_string_pretty(&graph).unwrap(),
    )
    .unwrap();
    let (h, mut rx) = boot(&td).await;

    let quote = "QUOTE-CLOCK please do not call me darling";
    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("taboo", "darling", quote, "t-1"),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let heard = match seen
        .iter()
        .position(|m| hop_of(m, "route") == "clock_heard")
    {
        Some(i) => seen.remove(i),
        None => recv_route(&mut rx, "clock_heard").await,
    };
    let heard = turn_json(&heard);
    // The order did reach the clock: the debounce of the accepted write.
    assert_eq!(heard["hop"]["route"].as_str(), Some("clock"), "{heard}");
    for key in ["aff_carry", "aff_phase"] {
        assert!(
            heard["context"].get(key).is_none(),
            "the order to the clock carries `{key}`: {heard}"
        );
    }
    assert!(
        !heard.to_string().contains("QUOTE-CLOCK"),
        "the words of the person reach the clock: {heard}"
    );
    h.shutdown().await;
}
