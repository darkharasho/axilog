//! The one-call-parse facade: `analyze_bytes` must reproduce
//! `parse_report_v1` exactly (after `strip_ei_only` when run for ei-json),
//! and `project` must select exactly what it is asked for.
use axilog_api::project::{check_paths, project, project_value, validate_paths, TOP_LEVEL};
use axilog_api::{analyze_bytes, json_bytes, parse_report_v1, render, Outputs, ParseOpts};
use serde_json::Value;

fn fixture(rel: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../fixtures/{rel}", env!("CARGO_MANIFEST_DIR"))).expect("fixture readable")
}

fn opt_sets() -> Vec<ParseOpts> {
    vec![
        ParseOpts::default(),
        ParseOpts { modifiers: true, ..Default::default() },
        ParseOpts { replay: true, timeseries: true, ..Default::default() },
        ParseOpts::everything(),
    ]
}

#[test]
fn analyze_for_ei_then_strip_equals_parse_report_v1() {
    for rel in ["wvw-small.anon.zevtc", "pve/golem-kitty-kill.anon.zevtc"] {
        let bytes = fixture(rel);
        for opts in opt_sets() {
            let want = serde_json::to_string(&parse_report_v1(&bytes, &opts, Some("x.zevtc")).unwrap()).unwrap();
            let plain = analyze_bytes(&bytes, &opts, Some("x.zevtc"), false).unwrap();
            assert!(plain.ei_replay.is_none());
            assert_eq!(serde_json::to_string(&plain.report).unwrap(), want, "{rel} {opts:?} for_ei=false");
            let mut for_ei = analyze_bytes(&bytes, &opts, Some("x.zevtc"), true).unwrap();
            assert_eq!(for_ei.ei_replay.is_some(), opts.replay || opts.everything);
            for_ei.strip_ei_only();
            assert_eq!(serde_json::to_string(&for_ei.report).unwrap(), want, "{rel} {opts:?} for_ei=true");
        }
    }
}

#[test]
fn for_ei_adds_the_per_target_split_only_when_modifiers_are_on() {
    let bytes = fixture("wvw-small.anon.zevtc");
    let a = analyze_bytes(&bytes, &ParseOpts { modifiers: true, ..Default::default() }, None, true).unwrap();
    let mods = a.report.blocks.damage_mods.as_ref().expect("damage_mods computed");
    assert!(
        mods.by_entity.iter().any(|(_, e)| !e.per_target.is_empty()),
        "the ei-json path must carry the per-target split -- otherwise strip_ei_only is testing nothing"
    );
}

fn full(opts: &ParseOpts) -> (axilog_api::v1::ReportV1, Value) {
    let r = parse_report_v1(&fixture("wvw-small.anon.zevtc"), opts, None).unwrap();
    let v = serde_json::to_value(&r).unwrap();
    (r, v)
}

fn paths(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
}

#[test]
fn projection_keeps_the_envelope_and_only_the_selected_blocks() {
    let (r, v) = full(&ParseOpts::everything());
    let out = project(&r, &paths(&["blocks.damage", "blocks.cc.taken_events"])).unwrap();
    for k in ["axilog", "encounter", "entities", "catalogs", "coverage"] {
        assert_eq!(out[k], v[k], "{k} is always kept, unchanged");
    }
    let blocks = out["blocks"].as_object().unwrap();
    assert_eq!(blocks.keys().collect::<Vec<_>>(), ["cc", "damage"]);
    assert_eq!(out["blocks"]["damage"], v["blocks"]["damage"]);
    let cc = out["blocks"]["cc"].as_object().unwrap();
    assert_eq!(cc.keys().collect::<Vec<_>>(), ["taken_events"]);
    assert_eq!(cc["taken_events"], v["blocks"]["cc"]["taken_events"]);
}

#[test]
fn projection_with_no_paths_is_the_envelope_alone() {
    let (r, v) = full(&ParseOpts::default());
    let out = project(&r, &[]).unwrap();
    assert_eq!(out["blocks"], serde_json::json!({}), "blocks stays an object");
    assert_eq!(out["entities"], v["entities"]);
}

#[test]
fn projecting_blocks_whole_or_overlapping_paths_matches_the_full_document() {
    let (r, v) = full(&ParseOpts::default());
    let out = project(&r, &paths(&["blocks", "blocks.damage", "encounter.map"])).unwrap();
    assert_eq!(out, v, "every top-level key selected -> the whole document");
    let out = project(&r, &paths(&["blocks.cc", "blocks.cc.squad"])).unwrap();
    assert_eq!(out["blocks"]["cc"], v["blocks"]["cc"], "the shorter path wins");
}

#[test]
fn a_valid_path_this_parse_did_not_compute_is_absent_not_an_error() {
    // `taken_events` rides `timeseries`; `missiles` its own flag.
    let (r, _) = full(&ParseOpts::default());
    let out = project(&r, &paths(&["blocks.cc.taken_events", "blocks.missiles"])).unwrap();
    assert!(out["blocks"]["cc"].get("taken_events").is_none());
    assert!(out["blocks"].get("missiles").is_none());
    assert_eq!(out["coverage"]["missiles"], "not_computed");
}

#[test]
fn unknown_paths_are_errors_that_name_the_path() {
    let (r, _) = full(&ParseOpts::default());
    for bad in ["blocks.nope", "blocks.damage.nope", "nope", "blocks.damage.by_entity.1", "entities.name", "", "blocks..damage"] {
        let err = project(&r, &paths(&[bad])).unwrap_err().to_string();
        assert!(err.contains(&format!("\"{bad}\"")), "{bad}: {err}");
        if !bad.starts_with("entities") {
            let pre = check_paths(&paths(&[bad])).unwrap_err().to_string();
            assert!(pre.contains(&format!("\"{bad}\"")), "pre-parse {bad}: {pre}");
        }
    }
    // A bad path under an always-kept key is caught once a document exists.
    assert!(check_paths(&paths(&["encounter.nope"])).is_ok());
    assert!(project(&r, &paths(&["encounter.nope"])).unwrap_err().to_string().contains("encounter.nope"));
}

#[test]
fn every_block_and_its_skipped_fields_are_addressable() {
    let (r, v) = full(&ParseOpts::everything());
    let blocks: Vec<String> = v["blocks"].as_object().unwrap().keys().map(|k| format!("blocks.{k}")).collect();
    assert!(blocks.len() >= 17, "{blocks:?}");
    // `focus` has no rows on this fixture, but is still a known block.
    check_paths(&paths(&["blocks.focus"])).unwrap();
    check_paths(&blocks).unwrap();
    validate_paths(&r, &blocks).unwrap();
    // Every field any block emits under `everything` is a valid path.
    for (name, block) in v["blocks"].as_object().unwrap() {
        if let Some(obj) = block.as_object() {
            let fields: Vec<String> = obj.keys().map(|k| format!("blocks.{name}.{k}")).collect();
            check_paths(&fields).unwrap();
        }
    }
}

#[test]
fn top_level_list_matches_the_real_document() {
    let (_, v) = full(&ParseOpts::default());
    for k in v.as_object().unwrap().keys() {
        assert!(TOP_LEVEL.contains(&k.as_str()), "{k} missing from TOP_LEVEL");
    }
}

#[test]
fn render_matches_parse_report_v1_and_ei() {
    for rel in ["wvw-small.anon.zevtc", "pve/golem-kitty-kill.anon.zevtc"] {
        let bytes = fixture(rel);
        for opts in opt_sets() {
            let want_native =
                serde_json::to_string(&parse_report_v1(&bytes, &opts, Some("x.zevtc")).unwrap())
                    .unwrap();
            let mut a = analyze_bytes(&bytes, &opts, Some("x.zevtc"), true).unwrap();
            let want_ei = axilog_ei::to_ei_json(&a.report, a.ei_replay.take().as_ref());

            let both = render(
                &bytes,
                &opts,
                Outputs {
                    native: true,
                    ei: true,
                },
                Some("x.zevtc"),
            )
            .unwrap();
            let native = both.native.expect("native asked for");
            assert_eq!(
                serde_json::to_string(&native).unwrap(),
                want_native,
                "{rel} {opts:?} native"
            );
            assert_eq!(both.ei.expect("ei asked for"), want_ei, "{rel} {opts:?} ei");

            let ei_only = render(
                &bytes,
                &opts,
                Outputs {
                    native: false,
                    ei: true,
                },
                Some("x.zevtc"),
            )
            .unwrap();
            assert!(ei_only.native.is_none());
            assert_eq!(
                ei_only.ei.expect("ei asked for"),
                want_ei,
                "{rel} {opts:?} ei only"
            );

            let native_only = render(
                &bytes,
                &opts,
                Outputs {
                    native: true,
                    ei: false,
                },
                Some("x.zevtc"),
            )
            .unwrap();
            assert!(native_only.ei.is_none());
            assert_eq!(
                serde_json::to_string(&native_only.native.unwrap()).unwrap(),
                want_native
            );

            let parsed: Value = serde_json::from_slice(&json_bytes(&native).unwrap()).unwrap();
            assert_eq!(
                parsed,
                serde_json::to_value(&native).unwrap(),
                "{rel} {opts:?} json_bytes"
            );
        }
    }
}

#[test]
fn project_value_equals_project() {
    let option_sets = [
        ParseOpts::default(),
        ParseOpts::everything(),
        ParseOpts {
            replay: true,
            skill_damage: true,
            timeseries: true,
            rotation: true,
            modifiers: true,
            ..Default::default()
        },
    ];
    let path_sets: [&[&str]; 5] = [
        &[],
        &["blocks"],
        &[
            "blocks.replay",
            "blocks.damage",
            "blocks.series",
            "blocks.contribution",
            "blocks.boons",
            "blocks.conditions",
            "blocks.cc.taken_events",
            "blocks.focus",
        ],
        &["blocks.missiles"],
        &["blocks.cc.taken_events", "blocks.cc"],
    ];
    for rel in ["wvw-small.anon.zevtc", "pve/golem-kitty-kill.anon.zevtc"] {
        let bytes = fixture(rel);
        for opts in &option_sets {
            let report = parse_report_v1(&bytes, opts, Some("x.zevtc")).unwrap();
            let doc: Value = serde_json::from_slice(&json_bytes(&report).unwrap()).unwrap();
            for set in path_sets {
                let p = paths(set);
                let got = project_value(&doc, &p).unwrap();
                let want = project(&report, &p).unwrap();
                assert_eq!(got, want, "{rel} {opts:?} {set:?}");
                assert_eq!(
                    json_bytes(&got).unwrap(),
                    json_bytes(&want).unwrap(),
                    "{rel} {opts:?} {set:?} bytes"
                );
            }
        }
    }
}

#[test]
fn project_value_rejects_unknown_block_paths() {
    let doc = serde_json::json!({});
    let err = project_value(&doc, &paths(&["blocks.nope"])).unwrap_err();
    assert_eq!(err.path, "blocks.nope");
    assert!(err.to_string().contains("blocks.nope"));
}
