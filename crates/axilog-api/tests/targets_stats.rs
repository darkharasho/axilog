//! The native `pov_targets` and `stats` lists, read from an `.axlog`'s `TRGT` and `STAT`
//! sections.
use axilog_api::{json_bytes, render, Outputs, ParseOpts};
use axlog_format::columns::ColumnWriter;
use axlog_format::stats::{encode_stats, StatRow, STAT_ID, STAT_KIND_CORE, STAT_KIND_GEAR, STAT_KIND_GEAR_ALT};
use axlog_format::target::{encode_targets, TargetRow, TRGT_ID};
use axlog_format::{add_section, Codec, Section};
use serde_json::{json, Value};

const NATIVE: Outputs = Outputs { native: true, ei: false };
/// An address no agent in the fixture has.
const NOBODY: u64 = 0xDEAD_0000_BEEF;

fn plain_axlog() -> Vec<u8> {
    let z = std::fs::read(format!("{}/../../fixtures/wvw-small.anon.zevtc", env!("CARGO_MANIFEST_DIR"))).expect("fixture");
    let evtc = axilog_core::evtc::inflate_zevtc(&z).expect("inflate");
    let f = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).expect("convert");
    axlog_format::write_axlog(&f).expect("write_axlog")
}

fn native(bytes: &[u8]) -> Value {
    let r = render(bytes, &ParseOpts::default(), NATIVE, Some("t.axlog")).expect("render");
    serde_json::to_value(r.native.unwrap()).unwrap()
}

fn with(base: &[u8], id: [u8; 4], data: Vec<u8>, codec: Codec) -> Vec<u8> {
    add_section(base, &Section { id, codec, data }).expect("add_section")
}

/// (entity id, agent_addr) of two squad entities and one enemy-side entity, and the log's
/// first and last event time.
fn facts() -> ([(u64, u64); 3], u64, u64) {
    let doc = native(&plain_axlog());
    let ents = doc["entities"].as_array().unwrap();
    let pick = |f: &dyn Fn(&Value) -> bool| -> Vec<(u64, u64)> {
        ents.iter().filter(|e| f(e)).map(|e| (e["id"].as_u64().unwrap(), e["agent_addr"].as_u64().unwrap())).collect()
    };
    let sq = pick(&|e| e["role"] == "squad");
    let foe = pick(&|e| e["role"] == "enemy_player");
    let raw = axilog_core::evtc::decode_raw(&plain_axlog()).unwrap();
    ([sq[0], sq[1], foe[0]], raw.events.first().unwrap().time, raw.events.last().unwrap().time)
}

fn t(time: u64, agent: u64) -> TargetRow {
    TargetRow { time, agent }
}

fn s(time: u64, agent: u64, kind: u8, level: u16, power: i16) -> StatRow {
    let mut attrs = [0i16; 12];
    attrs[1] = power;
    attrs[7] = power / 2;
    StatRow { time, agent, kind, level, attrs }
}

#[test]
fn pov_targets_are_intervals_per_target() {
    let ([a, b, foe], t0, end) = facts();
    assert!(end > t0 + 9000, "fixture is long enough");
    let rows = vec![
        t(t0, foe.1),
        t(t0 + 1000, foe.1), // same target again: no new interval
        t(t0 + 2000, a.1),
        t(t0 + 3000, 0),
        t(t0 + 4000, 0), // cleared again: nothing
        t(t0 + 5000, NOBODY),
        t(t0 + 6000, b.1), // held at log end
    ];
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&rows).unwrap(), Codec::Zstd);
    assert_eq!(
        native(&ax)["pov_targets"],
        json!([
            {"entity": foe.0, "start_ms": t0, "end_ms": t0 + 2000},
            {"entity": a.0, "start_ms": t0 + 2000, "end_ms": t0 + 3000},
            {"entity": null, "start_ms": t0 + 5000, "end_ms": t0 + 6000},
            {"entity": b.0, "start_ms": t0 + 6000, "end_ms": end},
        ])
    );
}

#[test]
fn pov_target_rows_past_the_log_end_are_clamped() {
    let ([a, b, _], t0, end) = facts();
    let rows = vec![t(t0, a.1), t(end + 1000, b.1), t(end + 2000, 0)];
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&rows).unwrap(), Codec::Zstd);
    assert_eq!(native(&ax)["pov_targets"], json!([{"entity": a.0, "start_ms": t0, "end_ms": end}]));
}

#[test]
fn stats_are_rows_in_time_order_with_kind_names() {
    let ([a, _, foe], t0, _) = facts();
    let rows = vec![
        s(t0, a.1, STAT_KIND_CORE, 80, 1000),
        s(t0, a.1, STAT_KIND_GEAR, 0, 600),
        s(t0, a.1, STAT_KIND_GEAR_ALT, 0, 500),
        s(t0, NOBODY, STAT_KIND_CORE, 80, 900),
        s(t0 + 4000, a.1, STAT_KIND_CORE, 80, 1200),
        s(t0 + 5000, foe.1, 42, 3, -7),
    ];
    let ax = with(&plain_axlog(), STAT_ID, encode_stats(&rows).unwrap(), Codec::Zstd);
    let attrs = |p: i16| json!([0, p, 0, 0, 0, 0, 0, p / 2, 0, 0, 0, 0]);
    assert_eq!(
        native(&ax)["stats"],
        json!([
            {"entity": a.0, "kind": "core", "time_ms": t0, "level": 80, "attributes": attrs(1000)},
            {"entity": a.0, "kind": "gear", "time_ms": t0, "level": 0, "attributes": attrs(600)},
            {"entity": a.0, "kind": "gear_alt", "time_ms": t0, "level": 0, "attributes": attrs(500)},
            {"entity": null, "kind": "core", "time_ms": t0, "level": 80, "attributes": attrs(900)},
            {"entity": a.0, "kind": "core", "time_ms": t0 + 4000, "level": 80, "attributes": attrs(1200)},
            {"entity": foe.0, "kind": "unknown", "time_ms": t0 + 5000, "level": 3, "attributes": attrs(-7)},
        ])
    );
}

#[test]
fn empty_sections_give_empty_lists() {
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&[t(5, 0)]).unwrap(), Codec::Zstd);
    let ax = with(&ax, STAT_ID, encode_stats(&[]).unwrap(), Codec::Zstd);
    let doc = native(&ax);
    assert_eq!(doc["pov_targets"], json!([]));
    assert_eq!(doc["stats"], json!([]));
}

#[test]
fn no_sections_means_no_keys_and_output_is_unchanged() {
    let doc = native(&plain_axlog());
    assert!(doc.get("pov_targets").is_none());
    assert!(doc.get("stats").is_none());
    let other = with(&plain_axlog(), *b"ZZZZ", vec![1], Codec::None);
    assert_eq!(json_bytes(&native(&other)).unwrap(), json_bytes(&doc).unwrap());
}

#[test]
fn zevtc_input_has_neither() {
    let z = std::fs::read(format!("{}/../../fixtures/wvw-small.anon.zevtc", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let doc = native(&z);
    assert!(doc.get("pov_targets").is_none());
    assert!(doc.get("stats").is_none());
}

#[test]
fn sections_do_not_change_anything_else() {
    let ([a, _, foe], t0, _) = facts();
    let plain = native(&plain_axlog());
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&[t(t0, foe.1)]).unwrap(), Codec::Zstd);
    let ax = with(&ax, STAT_ID, encode_stats(&[s(t0, a.1, STAT_KIND_CORE, 80, 1000)]).unwrap(), Codec::Zstd);
    let mut doc = native(&ax);
    let o = doc.as_object_mut().unwrap();
    assert!(o.remove("pov_targets").is_some());
    assert!(o.remove("stats").is_some());
    assert_eq!(doc, plain);
}

#[test]
fn corrupt_sections_parse_without_the_block() {
    let plain = native(&plain_axlog());
    let mut wrong_type = ColumnWriter::new(1);
    wrong_type.scalars::<u64>("time", [1]);
    wrong_type.scalars::<u32>("agent", [1]);
    let wrong_type = wrong_type.finish().unwrap();
    let mut only_time = ColumnWriter::new(1);
    only_time.scalars::<u64>("time", [1]);
    let only_time = only_time.finish().unwrap();
    for data in [wrong_type, only_time, b"garbage".to_vec(), Vec::new()] {
        for id in [TRGT_ID, STAT_ID] {
            let doc = native(&with(&plain_axlog(), id, data.clone(), Codec::None));
            assert_eq!(doc, plain, "{}", String::from_utf8_lossy(&id));
        }
    }
    // Declared zstd but not zstd.
    for id in [TRGT_ID, STAT_ID] {
        assert_eq!(native(&with(&plain_axlog(), id, vec![1, 2, 3], Codec::Zstd)), plain);
    }
}

#[test]
fn one_corrupt_section_keeps_the_other() {
    let ([a, _, _], t0, end) = facts();
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&[t(t0, a.1)]).unwrap(), Codec::Zstd);
    let ax = with(&ax, STAT_ID, b"garbage".to_vec(), Codec::None);
    let doc = native(&ax);
    assert_eq!(doc["pov_targets"], json!([{"entity": a.0, "start_ms": t0, "end_ms": end}]));
    assert!(doc.get("stats").is_none());
}

#[test]
fn stored_results_include_both() {
    use axilog_api::results::{results_section, stored_hit, ServeRequest, Stored, STORED_DEFAULT_OPTS};
    use axlog_format::RSLT_ID;
    let ([a, _, foe], t0, _) = facts();
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&[t(t0, foe.1)]).unwrap(), Codec::Zstd);
    let ax = with(&ax, STAT_ID, encode_stats(&[s(t0, a.1, STAT_KIND_CORE, 80, 1000)]).unwrap(), Codec::Zstd);
    let data = results_section(&ax, &STORED_DEFAULT_OPTS, "t.axlog").unwrap();
    let ax = with(&ax, RSLT_ID, data, Codec::Zstd);
    let req = ServeRequest { opts: STORED_DEFAULT_OPTS, outputs: NATIVE, blocks: None, raw: false };
    let Some(Stored::Value(doc)) = stored_hit(&ax, &req, Some("t.axlog")).and_then(|h| h.native) else {
        panic!("expected a stored hit")
    };
    assert_eq!(doc["pov_targets"].as_array().unwrap().len(), 1);
    assert_eq!(doc["stats"].as_array().unwrap().len(), 1);
}

#[test]
fn projection_keeps_both() {
    let ([a, _, foe], t0, _) = facts();
    let ax = with(&plain_axlog(), TRGT_ID, encode_targets(&[t(t0, foe.1)]).unwrap(), Codec::Zstd);
    let ax = with(&ax, STAT_ID, encode_stats(&[s(t0, a.1, STAT_KIND_CORE, 80, 1000)]).unwrap(), Codec::Zstd);
    let report = axilog_api::analyze_bytes(&ax, &ParseOpts::default(), Some("t.axlog"), false).unwrap().report;
    let doc = axilog_api::project::project(&report, &["blocks.damage".to_string()]).unwrap();
    assert_eq!(doc["pov_targets"].as_array().unwrap().len(), 1);
    assert_eq!(doc["stats"].as_array().unwrap().len(), 1);
}
