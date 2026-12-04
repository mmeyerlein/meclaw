//! GH #1552 (affinity 4.0.0, w4 akte, contract 2, R-51-16 no. 6) -- a protected
//! class never leaves the companion.
//!
//! WHY: health facts and the bond markers are classes of their own. The
//! `classes` seed marks them `protected`; an entry of such a class is written
//! to `protected_entries` and never to `entries`, and a release wider than
//! `companion` is refused (`protected_beyond_companion`) instead of narrowed --
//! a model must not learn that guessing a wider release costs nothing.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_protected_class_never_leaves_the_companion() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    // The seed says which classes are protected.
    let classes = std::fs::read_to_string(root.join("store/seed/classes.jsonl"))
        .expect("the classes seed ships");
    let protected: Vec<String> = classes
        .lines()
        .skip(1)
        .filter_map(|l| meclaw_core::serde_json::from_str::<Value>(l).ok())
        .filter(|r| r["protected"].as_i64() == Some(1))
        .map(|r| r["name"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        protected,
        ["allergy", "medication", "condition", "limitation", "marker"],
        "the protected classes of the seed"
    );

    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let consent = json!({"wording": "may I keep that in mind?", "at": "2026-11-16T08:00:00Z"});
    let mut wide = judged_entry("allergy", "peanuts", "t-1");
    wide["release"] = json!("counterpart");
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "assert_entry", "entry": wide, "status": "valid", "consent": consent}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("protected_beyond_companion")
    );

    for cls in &protected {
        // The bond marker is no fact of the person's own speech: the judge
        // sets it from a count; the health facts come the immediate way.
        let op = if cls == "marker" {
            let mut e = judged_entry(cls, "a count of the week", "t-2");
            e["origin"] = json!("measured");
            e["value"] = json!({"text": "a count of the week", "kind": "late_calls",
                                "count": 3, "observed_at": "2026-11-16"});
            json!({"op": "set_entry", "entry": e, "status": "valid"})
        } else {
            json!({"op": "assert_entry", "entry": judged_entry(cls, "a health fact", "t-2"),
                   "status": "valid", "consent": consent})
        };
        let (ack, _) = write_as(&h, &mut rx, JUDGE, op).await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{cls}: {ack}");
    }
    let open = entries_of(&h, &mut rx, "entries", PERSON).await;
    assert!(
        open.iter()
            .all(|r| !protected.iter().any(|c| r["class"] == c.as_str())),
        "no protected class in `entries`: {open:?}"
    );
    let kept = entries_of(&h, &mut rx, "protected_entries", PERSON).await;
    assert_eq!(kept.len(), protected.len(), "protected_entries: {kept:?}");
    assert!(kept.iter().all(|r| r["release"] == "companion"), "{kept:?}");

    // Contracts 2 and 4: the release of a protected class stops at the
    // companion too (review fix round 2). A fact of the round and an ordinary
    // one beside it, so every refusal below has its positive control.
    let round = json!(["member:alex", "agent:aiden"]);
    let mut peanut = judged_entry("allergy", "PEANUT-WORD", "t-3");
    peanut["audience_set"] = round.clone();
    let mut hint = judged_entry("hint", "HINT-WORD", "t-4");
    hint["audience_set"] = round.clone();
    for op in [
        json!({"op": "assert_entry", "entry": peanut, "status": "valid", "consent": consent}),
        json!({"op": "set_entry", "entry": hint, "status": "valid"}),
    ] {
        let (ack, _) = write_as(&h, &mut rx, JUDGE, op).await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    }
    let release = |path: &str, audience: &str, aset: Value| {
        json!({"op": "set_disclosure", "entity_id": PERSON, "field_path": path,
               "audience": audience, "audience_set": aset, "mode": "share"})
    };
    // Past the companion: another member, everybody, a directory.
    for (aud, aset) in [
        ("member:bo", json!(["member:bo"])),
        ("*", json!(["*"])),
        ("directory:club", json!(["directory:club"])),
        ("agent:aiden", json!(["*"])),
    ] {
        let (ack, _) = write_as(&h, &mut rx, OWNER, release("entry:allergy", aud, aset)).await;
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("protected_beyond_companion"),
            "{aud}: {ack}"
        );
    }
    // An internal class takes no release at all.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        release("entry:marker", "agent:aiden", round.clone()),
    )
    .await;
    assert_eq!(ack["reason_code"].as_str(), Some("internal_class"), "{ack}");
    // The whole record released to the companion opens the ordinary class and
    // never a protected one.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        release("*", "agent:aiden", round.clone()),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let query = json!({"op": "entries_query", "entity_ref": PERSON});
    let (route, answer) = ask_as(&h, &mut rx, "agent:aiden", query.clone()).await;
    assert_eq!(route, "entries_result", "{answer}");
    let text = answer.to_string();
    assert!(
        text.contains("HINT-WORD"),
        "the ordinary class is read: {answer}"
    );
    assert!(
        !text.contains("PEANUT-WORD"),
        "a wide release opened a protected class: {answer}"
    );
    // The release of the class to the companion itself, in the round, is the
    // one that opens it.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        release("entry:allergy", "agent:aiden", round.clone()),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (route, answer) = ask_as(&h, &mut rx, "agent:aiden", query).await;
    assert_eq!(route, "entries_result", "{answer}");
    assert!(
        answer.to_string().contains("PEANUT-WORD"),
        "the companion reads it: {answer}"
    );

    h.shutdown().await;
}
