//! Enemy rotation: `targets[].rotation` for enemy PLAYERS, in EI's shape,
//! only with `--rotation`. See
//! `docs/superpowers/specs/2026-12-23-enemy-rotation-design.md`.

mod common;

use serde_json::Value;

/// One log as ei-json, with only the rotation gate varied.
fn ei_json(bytes: &[u8], rotation: bool) -> Value {
    let raw = axilog_core::evtc::decode_raw(bytes).expect("decode");
    let enc = axilog_core::model::resolve(&raw);
    let metrics = axilog_core::analysis::analyze(&enc, &raw);
    let legacy =
        axilog_schema::build_report(&enc, &metrics, "0.0.0-test", None, None, false, false, rotation, None);
    let v1 = axilog_schema::v1::build_report_v1(
        &enc,
        &metrics,
        &legacy,
        "0.0.0-test",
        None,
        &axilog_schema::v1::Passes::default(),
    );
    axilog_ei::to_ei_json(&v1, None)
}

fn fixture(rel: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))).expect("read fixture")
}

fn targets(v: &Value) -> &Vec<Value> {
    v["targets"].as_array().expect("targets[] is an array")
}

#[test]
fn committed_fixture_enemy_players_get_rotation() {
    let v = ei_json(&fixture("fixtures/wvw-small.anon.zevtc"), true);
    let mut with_casts = 0;
    for t in targets(&v) {
        if t["enemyPlayer"] != true {
            assert!(t.get("rotation").is_none(), "non-player target {} has rotation", t["name"]);
            continue;
        }
        let rotation = t["rotation"].as_array().expect("enemy player has rotation when gated");
        if !rotation.is_empty() {
            with_casts += 1;
        }
        for entry in rotation {
            assert!(entry["id"].is_i64(), "rotation entry id");
            for s in entry["skills"].as_array().expect("skills[]") {
                let mut keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
                keys.sort_unstable();
                assert_eq!(keys, ["castTime", "duration", "quickness", "timeGained"]);
            }
        }
    }
    assert!(with_casts > 0, "at least one enemy player has casts");
}

#[test]
fn committed_fixture_no_rotation_key_when_ungated() {
    let v = ei_json(&fixture("fixtures/wvw-small.anon.zevtc"), false);
    assert!(targets(&v).iter().all(|t| t.get("rotation").is_none()));
}

#[test]
fn pve_boss_targets_have_no_rotation() {
    let v = ei_json(&fixture("fixtures/pve/raid-w1-gorseval-kill.anon.zevtc"), true);
    assert!(!targets(&v).is_empty(), "boss log has targets");
    assert!(targets(&v).iter().all(|t| t.get("rotation").is_none()));
}

/// Casts split into EI's three families, as `rotation_golden.rs` does:
/// weapon swap (id -2), animated (`duration > 1`), instant (the rest).
#[derive(Debug, Default, PartialEq, Clone, Copy)]
struct Families {
    animated: usize,
    swaps: usize,
    instants: usize,
}

fn families(t: &Value) -> Families {
    let mut f = Families::default();
    for entry in t["rotation"].as_array().into_iter().flatten() {
        for s in entry["skills"].as_array().into_iter().flatten() {
            if entry["id"] == -2 {
                f.swaps += 1;
            } else if s["duration"].as_i64().unwrap_or(0) > 1 {
                f.animated += 1;
            } else {
                f.instants += 1;
            }
        }
    }
    f
}

/// Join key for enemy players: `instanceID`.
fn by_instance(v: &Value) -> std::collections::BTreeMap<i64, Families> {
    targets(v)
        .iter()
        .filter(|t| t["enemyPlayer"] == true)
        .filter_map(|t| Some((t["instanceID"].as_i64()?, families(t))))
        .collect()
}

/// Calibration against a real EI 3.27 export of a post-rework log. Local
/// only (gitignored); skips when absent.
#[test]
fn postrework_enemy_casts_match_ei() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/local");
    let Some(bytes) = common::read_bytes_or_skip(&format!("{root}/wvw-postrework.zevtc"), "enemy rotation")
    else {
        return;
    };
    let Some(golden) = common::read_bytes_or_skip(&format!("{root}/wvw-postrework.ei.json"), "enemy rotation")
    else {
        return;
    };
    let ours = by_instance(&ei_json(&bytes, true));
    let golden: Value = serde_json::from_slice(&golden).expect("golden json");
    let theirs = by_instance(&golden);

    let (mut ours_tot, mut theirs_tot) = (Families::default(), Families::default());
    let mut animated_mismatch = Vec::new();
    let mut swap_mismatch = Vec::new();
    for (inst, t) in &theirs {
        let o = ours.get(inst).copied().unwrap_or_default();
        ours_tot.animated += o.animated;
        ours_tot.swaps += o.swaps;
        ours_tot.instants += o.instants;
        theirs_tot.animated += t.animated;
        theirs_tot.swaps += t.swaps;
        theirs_tot.instants += t.instants;
        if o.animated != t.animated {
            animated_mismatch.push((*inst, o.animated, t.animated));
        }
        if o.swaps != t.swaps {
            swap_mismatch.push((*inst, o.swaps, t.swaps));
        }
    }
    println!("enemy players joined: {} (ours {}, EI {})", theirs.len(), ours.len(), theirs.len());
    println!("ours  {ours_tot:?}");
    println!("EI    {theirs_tot:?}");
    println!("animated mismatches (inst, ours, EI): {animated_mismatch:?}");
    println!("swap mismatches (inst, ours, EI): {swap_mismatch:?}");
    assert!(animated_mismatch.is_empty(), "per-enemy animated cast count must match EI exactly");
    assert!(swap_mismatch.is_empty(), "per-enemy weapon swap count must match EI exactly");
    // Instants: the finder catalog has documented coverage gaps, so hold
    // enemies to the squad's own total recovery band
    // (`rotation_golden.rs`: INSTANT_TOTAL_RECOVERY_FLOOR/CEILING).
    let recovery = ours_tot.instants as f64 / theirs_tot.instants.max(1) as f64;
    println!("instant recovery: {recovery:.3}");
    assert!(
        (0.90..=1.02).contains(&recovery),
        "instant recovery {recovery:.3} outside 0.90..=1.02 (ours {} vs EI {})",
        ours_tot.instants,
        theirs_tot.instants
    );
}
