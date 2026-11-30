//! GH #494 — an interior round-trip marker does not leave a sealed hive.
//!
//! A hive has no `cell.db`. When one of its cells has to remember which round
//! trip an answer belongs to, the only place to put that memory is **context**,
//! promoted on one of the hive's own edges — `<name>_origin` plus a phase and a
//! carry is the shape the shipped tree converged on. And context is persistent
//! for the life of a chain: nothing removes those keys again. So unless the
//! exit edge clears them, they leave a sealed hive on the answer and ride on
//! the caller's next message, where the cell that reads the marker *before* it
//! reads the inbound lane dispatches a fresh request as this hive's own echo.
//!
//! That is GH #481 (`access`: the second capability question of a submission
//! was refused without the policy table ever being read) and GH #490 (`submit`:
//! a permitted manifest was reported lost while it lay parked). Both were
//! repaired with the same pair, and the second half of that pair is the rule
//! this file holds for the whole library:
//!
//! > **No context key a hive sets on one of its own edges survives an exit
//! > edge.** What a hive remembers about its own interior is the hive's; the
//! > rim is where it ends.
//!
//! Two named exemptions, and they are named rather than inferred:
//!
//! * [`SHARED`] — the context vocabulary the templates pass **between** hives on
//!   purpose. `session_id` is minted inside `talky` and read by `member` on the
//!   edge that carries a write to the memory hive; clearing it at `talky`'s rim
//!   would cut the memory off from the session it belongs to. `happened_at`
//!   joined it with GH #527 for the same reason one level over: the member
//!   promotes it off the hop onto the memory hive's `in_episode` door, and the
//!   writer reads it off the context as the EVENT half of its bi-temporal split
//!   — cleared, every replayed turn is stamped with the writer's own clock.
//!   `recall_caller` joined it with GH #533: the reply-to token of ADR-0019 is
//!   stamped by the ASKER (an assistant's surface or core) or by the member's own
//!   `in_recall` door for an asker outside, travels four levels untouched and is
//!   turned back into a hop key by the memory hive's exit — a rim that cleared it
//!   would send every bundle to the default door and lose the addressing the
//!   whole mechanism exists for.
//! * [`CARRIED`] — a hive's own key that a round trip **out** of the hive has to
//!   bring back, because the answer re-enters through a door that does not
//!   re-establish it. Each entry names the edge pair that needs it.
//!
//! An exemption is an assertion, not a mute: a key listed in either table that
//! no hive sets any more fails this test, so the lists cannot rot into prose.
//!
//! GH #499 removed the third list. Two templates — `builder` and
//! `builder-librarian` — were held by another strand while this sweep ran and
//! stood in a deferral table, which was the only reason the rule did not bite
//! them; both clear their interior keys now, and the table is gone with them.
//! That pass also moved one key into [`SHARED`]: `build_call_id` is set by
//! `templates/tools` on its own exit edge and read back off `context` by
//! `tools/build-draft` and `tools/build-apply` when a build result returns through the
//! `in_build_result` door — clearing it at the builder's rim would leave the
//! assistant's build tool call open forever.
//!
//! The measuring tool is `workshop/tools/hive_context_sweep.py`, which carries
//! the same two lists and can write the fix; this test is what keeps the tree
//! from drifting back. The rule is written down where a template author meets
//! it: `templates/README.md` § The hive boundary, authoring rule 5.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use meclaw_core::serde_json::{Value, from_str};

/// Context the templates pass between hives on purpose. Never cleared at a rim.
const SHARED: [&str; 41] = [
    "actor",
    "asker",
    "audience_now",
    "audience_set",
    "build_auto_submit",
    "build_call_id",
    "build_caller",
    // GH #834 -- the member's reply-to token on the brief road, the ADR-0019
    // shape `recall_caller` has one level over: the member stamps it on the way
    // INTO its own `affinity` (`inside` on the edge from `./assistants`,
    // `outside` at the door), and reads it on the way OUT of that hive, where it
    // decides whether an answer goes home to the generation or leaves the level.
    // It has to cross affinity's rim untouched -- a rim that cleared it would
    // send every internal answer out of the member.
    "brief_caller",
    // GH #896 -- the key a call's channel finds its connection by. A voice
    // channel's own entry edge stamps it, and it rides to the assistant and back
    // on the answer untouched (templates/voice/README.md); a renewed duplex
    // session's `renewed` has no answer to ride on, so the member and the talky
    // restate it off the hop on the way in and the curator's handover leaves
    // under it, to re-enter the channel as `in_advise`. Cleared at a rim, the
    // handover would reach no call.
    "call_id",
    "channel",
    // GH #1526 / #1532 -- the rate and the image cost of the asker's catalog
    // row, beside `recall_input_soft` (its window) and of the same kind: the
    // talky's, the cogny's and the simple agent's edges lift them off the hop
    // into the context of the model call and of the memory ask, the member
    // restates them into the memory hive, whose `./recall` and `./tool` read
    // them there. Cleared at a rim, every reader past it counts at the core's
    // 3 characters a token and 1024 tokens an image.
    "chars_per_token",
    // GH #1305 -- the delivery node of a turn. The firewall stamps it on its
    // exit for a person's turn, and talky's inner door stamps it from
    // `hop.deliver_channel_node` for an event without a speaking person; either
    // way the member's `./assistants -> ./channels` edge reads it on the answer
    // that comes back out of the assistant. Cleared at talky's rim, an inner
    // turn's answer would reach no channel.
    "channel_node",
    "chat_id",
    // GH #834 -- who a turn on a channel with many counterparts is WITH, as an
    // entity reference (`peer:<...>`). The entry edge of such a channel stamps
    // it beside `channel`, the member carries it over both turn doors into the
    // firewall, and the collector reads it three levels further in as the
    // subject of the brief leg -- past the firewall, which deletes `user_id` on
    // its `pass` exits (GH #494) and never touches this key.
    "counterpart",
    // The two keys a DUPLEX voice call travels on (welle-live). `engine` says
    // what is talking on the other end -- the collector reads it on every
    // assembly to decide whether the brain answers or ADVISES -- and
    // `delegation_id` is the correlation an errand the voice model handed the
    // backend comes home under. Both are set by the member's own edges off
    // `./channels` and both are read one level further in, past a store round
    // trip that re-establishes neither, so they belong beside `channel` rather
    // than to any one hive.
    "delegation_id",
    "engine",
    // GH #941 -- the person's episode of a turn, `<session>#<tag>-<index>`, set
    // on the brain edge of `talky`/`cogny` off the curator's model call. Every
    // sidecar section of the answer carries it out of the composite, the
    // generation and the member to whoever reads the section, which addresses
    // the memory hive's `in_affect` with it; a rim that cleared it would leave
    // the reader with the round's uuid, which names no episode.
    "episode_turn_id",
    "happened_at",
    "iter",
    // D58 live (GH #1482) -- the handle of a running session of its own, the
    // one key the curator knows such a session by. The member's and talky's
    // edges set it off the voice's `call_id` (only for a duplex call), it rides
    // into the curator, and the curator's answers (`sidecar`, `seed`,
    // `live_facts`, `live_feed`) leave under it, so the composition can give
    // the voice its `call_id` back on the way out. Cleared at a rim, no answer
    // would find its session.
    "live",
    "memory_call_id",
    // The five recall keys below (`memory_tier`, `recall_as_of`, `recall_query`,
    // `recall_window_from`, `recall_window_to`) are shared between the member and
    // its memory hive on purpose: the member's door sets them to put a question to
    // the hive. The hive deletes all five again on every one of its exit edges
    // (GH #823, memory-hive@3.4.1), and `gh823_no_recall_key_leaves_the_memory_hive.rs`
    // holds that rim — this list only keeps them from being read as a leak here.
    "memory_tier",
    // GH #855 -- the mark of the model registry's announcement lane, beside
    // `actor` and `asker`: `meclaw-os` stamps it on the bridge from `./orgs`
    // and the registry's hand, one hive in, reads it as "this is an
    // announcement and never a command". It is identity vocabulary the shell
    // hands to its registry, not a marker of the shell's own.
    "model_announcer",
    // GH #858 -- the two keys of an announcement itself. The builder's road
    // stamps them at `/os/orgs`; since meclaw-os 1.10.0 the shell stamps them
    // too, on its own announcement of `/os/argus/judge` and
    // `/os/builder/compose` to `./llm-registry`. They are the registry's
    // vocabulary like `model_announcer`, and the hand answers an announcement
    // with nothing, so no exit of the shell ever carries one it set.
    "model_announced",
    "model_generation",
    // GH #951 -- the object id of a facts question. The member's `facts` door
    // stamps it beside `recall_caller` for the memory hive's `in_query
    // {subject}`, whose refusal (`reject`) names no subject; it rides through
    // the memory hive, and the member's way back to `./objects` restates it as
    // `hop.subject` and deletes it there. Without it a refusal finds no object.
    "objects_subject",
    // GH #877 -- the delivery identity of an identity pack: which subscriber
    // row it serves and the hash of what it carries. `affinity/push` names both
    // on the pack, the builder's `in_pack` v-lane stamps them into context at
    // the member, they ride through the talky or cogny and its curator on the
    // way in and back out on the receipt, and the member's
    // `./assistants -> ./affinity` edge restates them into affinity's
    // `in_pack_ack` lane, where the delivery is booked. Four hives read or
    // carry them; clearing them at any rim would leave every pack unbooked.
    "pack_hash",
    "pack_sub",
    "recall_as_of",
    "recall_caller",
    "recall_query",
    "recall_window_from",
    "recall_window_to",
    // GH #1040: the asker's model package, a sixth recall key of the same kind
    // (the member's door sets it, the memory hive deletes it on every exit).
    "recall_input_soft",
    "requester",
    "session_id",
    // GH #949 -- who speaks in a turn, `member:<person>`, stamped by the entry
    // edge of a bound channel only with a sender proof (`hop.user_id` equal to
    // `bind_user`, else to `bind_chat`). The memory writer reads it on the
    // person's episode and the objects hive takes the owner from it, both
    // several rims further in, so no rim on the way may clear it. The edge
    // that sets it is drawn by `grow_level channel`, not shipped in a hive;
    // `examples/organism/grow-channel.json` carries it byte for byte.
    "speaker",
    "subscriber",
    // GH #1532 -- the image cost of the asker's row, see `chars_per_token`.
    "tokens_per_image",
    "turn_id",
    // GH #1664 -- the episode's row on the curator's wall, the shape of
    // `happened_at`: the member promotes it off the curator's `turn_write` hop
    // onto the memory hive's `in_episode` door, and the writer reads it off the
    // context one rim further in and files it beside the episode. Cleared at a
    // rim, every per-turn episode would be refused as `missing_wall_ref`.
    "wall_ref",
];

/// `(template, key, why)` — a hive's own key that has to survive its own rim.
///
/// `cogny`/`consult_class` was the second entry and left with the lane that read
/// it ([#528](https://github.com/mmeyerlein/meclaw/issues/528)): the core has one
/// brain, so no edge inside it decides anything on a class and there is no key to
/// carry across the rim.
const CARRIED: [(&str, &str, &str); 11] = [
    (
        "assistant",
        "tool_caller",
        "the `build` round trip leaves on `./tools -> .` and comes back on the \
         `in_build_result` door, which does not re-establish it — and \
         `./tools -> ./talky` against `./tools -> ./cogny` is decided on it",
    ),
    (
        "assistant",
        "called_tool",
        "the name of a brain's tool call (GH #995): it leaves on the call's own \
         exit edge to the member's holders, rides through the answerer, and the \
         run tap one level up writes it on `run_tool_result` -- the file space \
         and the library write no `tool_name` of their own",
    ),
    (
        "assistant",
        "consult_id",
        "the reasoning core's memory leg leaves on `./cogny -> .` and the bundle \
         comes back through the `in_bundle` door, which does not re-establish it \
         — and the advice the core finally produces is filed by the surface's \
         collector under exactly this id (GH #532)",
    ),
    (
        "talky",
        "inner_source",
        "the marker of an inner turn (GH #1320, a bare source name, no content): \
         the turn's round trips leave on `./curator -> .` recall, \
         `./curator -> .` consult/research and `./dispatcher -> .` tool, and \
         the answer re-enters through the `in_bundle`/`in_advice`/`in_tool` \
         doors, which do not re-establish it -- and `./curator -> ./brain` \
         and `./quick` set `silence_ok` on it, so a turn that recalled or \
         called a tool first could not stay silent any more. Every other exit \
         clears it, held edge by edge in `gh1316_an_inner_turn_crosses_the_member_to_its_channel`",
    ),
    (
        "collector",
        "assistant",
        "the turn's own key, restored by the wake (GH #1564, OR-54g-274): a woken turn fires on the clock's strike, a fresh chain with an empty context, so `./clock -> ./assemble` lifts back what the turn carried in (the window leg's snapshot; `speaker`/`turn_round` through `contract.parks_context`). It entered with the turn and leaves on `./assemble -> .` as an unwoken turn does -- cleared there, every turn would lose it",
    ),
    (
        "collector",
        "counterpart_name",
        "GH #1564, OR-54g-274 -- see `assistant` above",
    ),
    (
        "collector",
        "inner_source",
        "GH #1564, OR-54g-274 -- see `assistant` above",
    ),
    (
        "collector",
        "tools_allow",
        "GH #1564, OR-54g-274 -- see `assistant` above",
    ),
    (
        "collector",
        "tools_deny",
        "GH #1564, OR-54g-274 -- see `assistant` above",
    ),
    (
        "collector",
        "turn_round",
        "GH #1564, OR-54g-274 -- see `assistant` above",
    ),
    (
        "meclaw-os",
        "sub_ask",
        "the shell's own correlation of a capability question it put through \
         `./access`, read on the way back out of that hive",
    ),
];

fn templates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates")
}

fn edges(config: &Value) -> Vec<&Value> {
    config["params"]["graph"]["edges"]
        .as_array()
        .map(|list| list.iter().collect())
        .unwrap_or_default()
}

/// Every `set_context` key on any edge of the shipped `examples/organism`
/// declarations -- what the builder's recipes draw.
fn recipe_set_keys() -> BTreeSet<String> {
    fn walk(v: &Value, out: &mut BTreeSet<String>) {
        match v {
            Value::Object(map) => {
                if let Some(Value::Object(ctx)) =
                    map.get("modifier").and_then(|m| m.get("set_context"))
                {
                    out.extend(ctx.keys().cloned());
                }
                for child in map.values() {
                    walk(child, out);
                }
            }
            Value::Array(list) => {
                for child in list {
                    walk(child, out);
                }
            }
            _ => {}
        }
    }
    let dir = templates_dir()
        .parent()
        .expect("the repo root")
        .join("examples/organism");
    let mut out = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).expect("examples/organism") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("example");
        let value: Value = from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        walk(&value, &mut out);
    }
    out
}

fn set_context_keys(edge: &Value) -> Vec<String> {
    edge["modifier"]["set_context"]
        .as_object()
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default()
}

fn deleted_keys(edge: &Value) -> BTreeSet<String> {
    edge["modifier"]["delete_context"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|key| key.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn describe(edge: &Value) -> String {
    let condition = edge["condition"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| {
            if edge["default"].as_bool() == Some(true) {
                "<default>".to_string()
            } else {
                "<unconditional>".to_string()
            }
        });
    format!(
        "{} -> . [{condition}]",
        edge["from"].as_str().unwrap_or("?")
    )
}

/// Every shipped hive marker, by template name.
fn shipped_hives() -> BTreeMap<String, Value> {
    let mut found = BTreeMap::new();
    let root = templates_dir();
    let mut entries: Vec<_> = std::fs::read_dir(&root)
        .expect("templates/ is readable")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        let config = path.join("config.json");
        if !config.is_file() {
            continue;
        }
        let raw = std::fs::read_to_string(&config).expect("a shipped config.json is readable");
        let value: Value = from_str(&raw).unwrap_or_else(|err| panic!("{config:?}: {err}"));
        if value["cell"]["type"].as_str() == Some("hive") {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("a template directory has a name")
                .to_string();
            found.insert(name, value);
        }
    }
    found
}

/// The keys a hive sets on one of its OWN edges. An exit edge is not one of
/// them: what it sets, it sets on the way out, and that is the caller's.
fn interior_keys(config: &Value) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for edge in edges(config) {
        if edge["to"].as_str() == Some(".") {
            continue;
        }
        keys.extend(set_context_keys(edge));
    }
    keys
}

#[test]
fn no_interior_context_key_of_a_hive_survives_one_of_its_exit_edges() {
    let hives = shipped_hives();
    assert!(
        hives.len() >= 25,
        "the sweep must see the shipped library, not a fragment of it: {} hives",
        hives.len()
    );

    let shared: BTreeSet<&str> = SHARED.into_iter().collect();

    let mut leaks: Vec<String> = Vec::new();
    let mut edges_checked = 0usize;
    let mut keys_checked = 0usize;

    for (name, config) in &hives {
        let carried: BTreeSet<&str> = CARRIED
            .iter()
            .filter(|(template, ..)| template == name)
            .map(|(_, key, _)| *key)
            .collect();
        let must_clear: Vec<String> = interior_keys(config)
            .into_iter()
            .filter(|key| !shared.contains(key.as_str()) && !carried.contains(key.as_str()))
            .collect();
        if must_clear.is_empty() {
            continue;
        }
        keys_checked += must_clear.len();
        for edge in edges(config) {
            if edge["to"].as_str() != Some(".") {
                continue;
            }
            edges_checked += 1;
            let cleared = deleted_keys(edge);
            let missing: Vec<&str> = must_clear
                .iter()
                .map(String::as_str)
                .filter(|key| !cleared.contains(*key))
                .collect();
            if !missing.is_empty() {
                leaks.push(format!(
                    "{name}: {} lets {} out",
                    describe(edge),
                    missing.join(", ")
                ));
            }
        }
    }

    // The floor catches a DEGENERATE sweep -- a refactor that leaves
    // `shipped_hives()` empty, or an `interior_keys()` that stops recognising
    // the shape -- and it has to be a number BOTH trees clear. The published
    // subset carries 38 of the 44 templates (`PUBLIC_TEMPLATES`), so a floor
    // read off the private tree is a floor the public CI cannot meet: measured
    // 2026-08-30, the published tree sweeps 99 exit edges over 98 keys while
    // the private one is at or above 98/99, and a floor of 99 keys turned the
    // 0.28.0 release CI red for a reason that was not the code's. Same class,
    // same remedy as the count floor in `gh80_shipped_conditions_are_guarded`.
    assert!(
        edges_checked >= 80 && keys_checked >= 80,
        "the sweep degenerated: {edges_checked} exit edges, {keys_checked} keys"
    );
    assert!(
        leaks.is_empty(),
        "an interior context marker leaves a sealed hive — clear it with \
         `delete_context` on the exit edge, or name it in SHARED / CARRIED with \
         the reason (GH #494):\n  {}",
        leaks.join("\n  ")
    );
}

#[test]
fn every_named_exemption_still_names_a_key_a_hive_sets() {
    let hives = shipped_hives();
    let mut all_interior: BTreeSet<String> = BTreeSet::new();
    for config in hives.values() {
        all_interior.extend(interior_keys(config));
    }
    // A key only a recipe-drawn level sets (GH #949: `speaker` on a bound
    // channel's entry edge) counts as set when the shipped examples carry it:
    // `examples/organism` is byte-pinned to the renderer (gh466, gh422), so
    // the exemption still rots into a red line once the recipe stops setting it.
    all_interior.extend(recipe_set_keys());

    let stale: Vec<&str> = SHARED
        .into_iter()
        .filter(|key| !all_interior.contains(*key))
        .collect();
    assert!(
        stale.is_empty(),
        "SHARED names context no hive sets any more, so the exemption is prose: {stale:?}"
    );

    for (template, key, why) in CARRIED {
        let config = hives
            .get(template)
            .unwrap_or_else(|| panic!("CARRIED names `{template}`, which is not a shipped hive"));
        assert!(
            interior_keys(config).contains(key),
            "CARRIED says `{template}` carries `{key}` ({why}), but the hive no \
             longer sets it — drop the entry"
        );
    }
}
