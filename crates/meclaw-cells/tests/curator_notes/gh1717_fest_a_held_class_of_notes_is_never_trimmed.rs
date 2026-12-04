//! w4 fest (GH #1717) -- a held class of notes is never trimmed.
//!
//! WHY this file exists: the notes block cuts by rank once it fills the
//! role's `notes_share`; a note that must stand in every window (an anchor
//! of the companion's character, say) went like any other. `in_note` now
//! takes a `class`, and the curator knows no class name: only the knob
//! `keep_classes` of `curator/policy` (shipped `[]`) names the classes the
//! composition holds. A note of such a class is never cut from the block, it
//! counts first against the share, and when the held notes alone are over the
//! share they still go out and the window's `notes` mark says so
//! (`over_share`). Shipped, every window is the window of before, byte for
//! byte. The seed and the feed on the phone are the second order of the
//! strand and not pinned here.
//!
//! The hive runs in one process (`support/curator_hive.rs`); the byte pin
//! runs behind the corpus clock (`PRELUDE`, the text of
//! `gh_d38_c0_policy_corpus_is_byte_identical.rs`). No model is called.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

const HEAD_PROBE: &str =
    "[notes for this turn -- from probe; guidance, not something the person said]";
const T0_S: i64 = 1_772_445_600;
const STEP_S: i64 = 5;

const PRELUDE: &str = r#"import datetime as _c0_dt, time as _c0_time, uuid as _c0_uuid, sys as _c0_sys, io as _c0_io, re as _c0_re
if not hasattr(_c0_dt, "_c0_state"):
    _c0_dt._c0_state = {"us": 0, "k": 0, "u": 0}
    _c0_real = _c0_dt.datetime
    _c0_epoch = _c0_real(1970, 1, 1, tzinfo=_c0_dt.timezone.utc)

    def _c0_tick():
        st = _c0_dt._c0_state
        st["k"] += 1
        return st["us"] + st["k"]

    class _C0DateTime(_c0_real):
        @classmethod
        def now(cls, tz=None):
            t = _c0_epoch + _c0_dt.timedelta(microseconds=_c0_tick())
            t = cls.combine(t.date(), t.timetz())
            return t.astimezone(tz) if tz is not None else t.replace(tzinfo=None)

        @classmethod
        def utcnow(cls):
            return cls.now(None)

    _c0_dt.datetime = _C0DateTime
    _c0_time.time = lambda: _c0_tick() / 1e6
    _c0_time.time_ns = lambda: _c0_tick() * 1000
    def _c0_uuid4():
        st = _c0_dt._c0_state
        st["u"] += 1
        return _c0_uuid.UUID(int=st["us"] << 64 | st["u"] << 8 | 0xc0, version=4)

    _c0_uuid.uuid4 = _c0_uuid4
_c0_text = _c0_sys.stdin.read()
_c0_sys.stdin = _c0_io.StringIO(_c0_text)
_c0_m = _c0_re.match(r'\{"c0_clock_us":(\d+),', _c0_text)
if _c0_m:
    _c0_dt._c0_state["us"] = int(_c0_m.group(1))
    _c0_dt._c0_state["k"] = 0
    _c0_dt._c0_state["u"] = 0
del _c0_text, _c0_m"#;

fn line(c: char) -> String {
    c.to_string().repeat(40)
}

/// A talky hive whose block holds the head and two lines of 40: 100000
/// tokens x 0.0006 x 3 characters = 180 characters. `keep`: the param
/// `keep_classes`, None for unset.
fn hive(keep: Option<Value>, prelude: &str) -> Hive {
    let mut over = vec![("policy", "notes_share", json!("0.0006"))];
    if let Some(k) = keep {
        over.push(("policy", "keep_classes", k));
    }
    Hive::with_prelude(&over, prelude).reporting_composite("talky")
}

fn note(id: &str, c: char, priority: u8, class: Option<&str>) -> Value {
    let mut n = json!({"id": id, "source": "probe", "text": line(c), "scope": "until",
                       "priority": priority});
    if let Some(k) = class {
        n["class"] = json!(k);
    }
    n
}

fn note_door(h: &mut Hive, notes: Value) {
    h.lane("in_note", json!({}), json!({}), json!({"notes": notes}));
}

fn last_text(c: &Msg) -> String {
    texts(c).last().cloned().unwrap_or_default()
}

/// The `notes` marks the window builds left, parsed.
fn note_marks(h: &Hive) -> Vec<Value> {
    h.rows("SELECT value FROM marks WHERE kind = 'notes' ORDER BY seq")
        .into_iter()
        .map(|r| meclaw_core::serde_json::from_str(r[0].as_str().unwrap_or("{}")).unwrap())
        .collect()
}

/// One window of `notes` under `keep`: the newest text and the last mark.
fn window(keep: Option<Value>, notes: Value) -> (String, Value) {
    let mut h = hive(keep, "");
    turn(&mut h, "s1", "t1", "a", "b", json!({"input_soft": 100000}));
    note_door(&mut h, notes);
    let c = h.curate("s1", "t2", 0, json!([user("c")]), mode("Be brief."));
    let mark = note_marks(&h).last().cloned().unwrap_or(json!(null));
    (last_text(&c), mark)
}

#[test]
fn a_kept_class_is_never_trimmed() {
    if !shipped() {
        return;
    }
    // The lowest of the order carries a held class: it stands, and first;
    // the room left takes the top of the others.
    let (shown, mark) = window(
        Some(json!(["anchor-k"])),
        json!([
            note("low", 'l', 7, Some("anchor-k")),
            note("top", 't', 0, None),
            note("mid", 'm', 3, None)
        ]),
    );
    assert!(
        shown.starts_with(&format!(
            "{HEAD_PROBE}\n- {}\n- {}\n\n",
            line('l'),
            line('t')
        )),
        "{shown}"
    );
    assert!(!shown.contains(&line('m')), "{shown}");
    assert_eq!(
        mark["notes_dropped"],
        json!([{"id": "mid", "source": "probe", "scope": "until"}]),
        "{mark}"
    );
    assert!(mark.get("over_share").is_none(), "within the share: {mark}");
}

#[test]
fn a_kept_class_over_the_share_is_sent_and_marked() {
    if !shipped() {
        return;
    }
    // Three held notes need more than the share: all three go out, the other
    // note goes, and the mark says the share was torn.
    let (shown, mark) = window(
        Some(json!(["anchor-k"])),
        json!([
            note("a", 'a', 5, Some("anchor-k")),
            note("b", 'b', 6, Some("anchor-k")),
            note("c", 'c', 7, Some("anchor-k")),
            note("top", 't', 0, None)
        ]),
    );
    assert!(
        shown.starts_with(&format!(
            "{HEAD_PROBE}\n- {}\n- {}\n- {}\n\n",
            line('a'),
            line('b'),
            line('c')
        )),
        "{shown}"
    );
    assert!(!shown.contains(&line('t')), "{shown}");
    assert_eq!(mark["over_share"], json!(true), "{mark}");
    assert_eq!(
        mark["notes_dropped"],
        json!([{"id": "top", "source": "probe", "scope": "until"}]),
        "{mark}"
    );
}

#[test]
fn the_curator_names_no_class() {
    // The knob ships empty, in `params` and in the setting.
    let policy = read_json(&repo("templates/curator/policy/config.json"));
    assert_eq!(policy["params"]["keep_classes"], json!([]));
    assert_eq!(
        policy["contract"]["settings"]["keep_classes"]["default"],
        json!([])
    );
    if !shipped() {
        return;
    }
    let notes = |k: &str| {
        json!([
            note("low", 'l', 7, Some(k)),
            note("top", 't', 0, None),
            note("mid", 'm', 3, None)
        ])
    };
    // Without the knob a class is nothing: the classed note is cut by rank.
    let (plain, _) = window(None, notes("anchor-k"));
    assert!(!plain.contains(&line('l')), "{plain}");
    // Any name the set gives holds its notes -- no name is the curator's.
    for name in ["zeta-one", "omega.two"] {
        let (held, _) = window(Some(json!([name])), notes(name));
        assert!(held.contains(&line('l')), "{name}: {held}");
        // A held name the note does not carry holds nothing.
        let (other, _) = window(Some(json!([name])), notes("anchor-k"));
        assert_eq!(other, plain, "{name}");
    }
}

/// One conversation behind the corpus clock under `keep`: the bodies of its
/// calls, the `notes` marks and the `notes` table.
fn conversation(keep: Option<Value>) -> (Vec<String>, Vec<Value>, Vec<Vec<Value>>) {
    let mut h = hive(keep, PRELUDE);
    h.set_clock((T0_S + STEP_S) * 1_000_000);
    turn(&mut h, "s1", "t1", "a", "b", json!({"input_soft": 100000}));
    h.set_clock((T0_S + 2 * STEP_S) * 1_000_000);
    note_door(
        &mut h,
        json!([
            note("low", 'l', 7, Some("anchor-k")),
            note("top", 't', 0, None),
            note("mid", 'm', 3, None)
        ]),
    );
    let mut calls = Vec::new();
    for (step, t) in ["t2", "t3"].into_iter().enumerate() {
        h.set_clock((T0_S + STEP_S * (step as i64 + 3)) * 1_000_000);
        let c = h.curate("s1", t, 0, json!([user("c")]), mode("Be brief."));
        calls.push(canonical(&json!({"body": c.body})));
        h.tap(&c, "stop", json!({}), json!([said("d")]));
    }
    let rows = h.rows("SELECT * FROM notes ORDER BY source, note_id");
    (calls, note_marks(&h), rows)
}

#[test]
fn shipped_the_notes_are_byte_identical() {
    if !shipped() {
        return;
    }
    let (unset, unset_marks, unset_rows) = conversation(None);
    let (empty, empty_marks, empty_rows) = conversation(Some(json!([])));
    let (other, other_marks, other_rows) = conversation(Some(json!(["not-carried"])));
    assert!(
        !unset.iter().any(|b| b.contains(&line('l'))),
        "the share cuts the classed note of the lowest rank: {unset:?}"
    );
    assert_eq!(unset, empty, "[] is the curator of before");
    assert_eq!(unset_marks, empty_marks);
    assert_eq!(unset_rows, empty_rows);
    assert_eq!(unset, other, "a held class no note carries changes nothing");
    assert_eq!(unset_marks, other_marks);
    assert_eq!(unset_rows, other_rows);
}
