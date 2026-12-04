//! The native `squad` block, read from an `.axlog`'s `SQAD` section.
use axilog_api::{json_bytes, render, Outputs, ParseOpts};
use axlog_format::columns::ColumnWriter;
use axlog_format::squad::{
    encode_squad, SquadMember, SquadRoster, SquadRow, KIND_JOIN, KIND_LEAVE, KIND_READY, KIND_READY_CHECK, KIND_ROLE,
    KIND_SUBGROUP, SQAD_ID, SQUAD_WIDE,
};
use axlog_format::{add_section, Codec, Section};
use serde_json::{json, Value};

const NATIVE: Outputs = Outputs { native: true, ei: false };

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

fn with_squad(data: Vec<u8>, codec: Codec) -> Vec<u8> {
    add_section(&plain_axlog(), &Section { id: SQAD_ID, codec, data }).expect("add_section")
}

fn row(time: u64, member: u16, kind: u8, value: u8) -> SquadRow {
    SquadRow { time, member, kind, value }
}

/// (id, account, character) of the first two squad entities, and the log's first and last
/// event time.
fn facts() -> ([(u64, String, String); 2], u64, u64) {
    let doc = native(&plain_axlog());
    let sq: Vec<_> = doc["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["role"] == "squad")
        .map(|e| (e["id"].as_u64().unwrap(), e["account"].as_str().unwrap().to_owned(), e["character"].as_str().unwrap().to_owned()))
        .collect();
    let raw = axilog_core::evtc::decode_raw(&plain_axlog()).unwrap();
    ([sq[0].clone(), sq[1].clone()], raw.events.first().unwrap().time, raw.events.last().unwrap().time)
}

fn roster(t0: u64, end: u64, a: &(u64, String, String), b: &(u64, String, String)) -> SquadRoster {
    let m = |acc: &str, ch: &str| SquadMember { account: acc.into(), character: ch.into(), guid: None };
    SquadRoster {
        members: vec![m(&a.1, &a.2), m(&b.1, &b.2), m(":Nobody.0000", "Not In Range")],
        rows: vec![
            row(t0, 0, KIND_JOIN, 0),
            row(t0, 0, KIND_SUBGROUP, 2),
            row(t0, 0, KIND_ROLE, 5),
            row(t0 + 1000, 0, KIND_READY, 1),
            row(t0 + 2000, 0, KIND_READY, 0),
            row(t0, 1, KIND_JOIN, 0),
            row(t0, 1, KIND_SUBGROUP, 1),
            row(t0, 1, KIND_ROLE, 4),
            row(t0 + 5000, 1, KIND_LEAVE, 0),
            row(t0 + 8000, 1, KIND_JOIN, 0),
            row(t0 + 8000, 1, KIND_SUBGROUP, 3),
            row(t0 + 8000, 1, KIND_ROLE, 4),
            row(t0 + 100, SQUAD_WIDE, KIND_READY_CHECK, 1),
            row(t0 + 200, SQUAD_WIDE, KIND_READY_CHECK, 0),
            row(end - 500, SQUAD_WIDE, KIND_READY_CHECK, 1),
            row(t0 + 300, 2, KIND_ROLE, 7),
            row(t0 + 9, 2, 99, 7), // unknown kind: ignored
            row(t0 + 50, 2, KIND_READY_CHECK, 1), // per-member ready_check: ignored
            row(t0 + 60, 2, KIND_READY_CHECK, 0),
        ],
    }
}

#[test]
fn squad_block_reports_spans_subgroups_roles_ready_and_checks() {
    let (sq, t0, end) = facts();
    assert!(end > t0 + 9000, "fixture is long enough");
    let ax = with_squad(encode_squad(&roster(t0, end, &sq[0], &sq[1])).unwrap(), Codec::Zstd);
    let doc = native(&ax);
    let squad = &doc["squad"];
    assert_eq!(squad["ready_checks"], json!([{"start_ms": t0 + 100, "end_ms": t0 + 200}, {"start_ms": end - 500, "end_ms": end}]));
    let m = squad["members"].as_array().unwrap();
    assert_eq!(m.len(), 3);

    assert_eq!(m[0]["entity"], json!(sq[0].0));
    assert_eq!(m[0]["account"], json!(sq[0].1));
    assert_eq!(m[0]["spans"], json!([{"start_ms": t0, "end_ms": end}]));
    assert_eq!(m[0]["subgroups"], json!([{"subgroup": 2, "start_ms": t0, "end_ms": end}]));
    assert_eq!(m[0]["roles"], json!([{"role": "commander", "start_ms": t0, "end_ms": end}]));
    assert_eq!(m[0]["ready"], json!([{"start_ms": t0 + 1000, "end_ms": t0 + 2000}]));

    // Leave and rejoin: two spans, and nothing in the gap.
    assert_eq!(m[1]["entity"], json!(sq[1].0));
    assert_eq!(m[1]["spans"], json!([{"start_ms": t0, "end_ms": t0 + 5000}, {"start_ms": t0 + 8000, "end_ms": end}]));
    assert_eq!(
        m[1]["subgroups"],
        json!([{"subgroup": 1, "start_ms": t0, "end_ms": t0 + 5000}, {"subgroup": 3, "start_ms": t0 + 8000, "end_ms": end}])
    );
    assert_eq!(
        m[1]["roles"],
        json!([{"role": "member", "start_ms": t0, "end_ms": t0 + 5000}, {"role": "member", "start_ms": t0 + 8000, "end_ms": end}]),
        "a leave ends the role and the rejoin's role row starts a new one"
    );

    // Not in range: no entity, still reported. Only ever invited: a role, but never a span.
    assert_eq!(m[2]["entity"], Value::Null);
    assert_eq!(m[2]["spans"], json!([]));
    assert_eq!(m[2]["roles"], json!([{"role": "invited", "start_ms": t0 + 300, "end_ms": end}]));
}

#[test]
fn account_match_ignores_leading_colon_and_case() {
    let (sq, t0, end) = facts();
    let mut r = roster(t0, end, &sq[0], &sq[1]);
    r.members[0].account = format!(":{}", sq[0].1.trim_start_matches(':').to_ascii_uppercase());
    let doc = native(&with_squad(encode_squad(&r).unwrap(), Codec::Zstd));
    assert_eq!(doc["squad"]["members"][0]["entity"], json!(sq[0].0));
}

#[test]
fn no_sqad_means_no_squad_key_and_output_is_unchanged() {
    let doc = native(&plain_axlog());
    assert!(doc.as_object().unwrap().get("squad").is_none());
    // An unrelated extra section does not add one either.
    let other = add_section(&plain_axlog(), &Section { id: *b"ZZZZ", codec: Codec::None, data: vec![1] }).unwrap();
    assert_eq!(json_bytes(&native(&other)).unwrap(), json_bytes(&doc).unwrap());
}

#[test]
fn zevtc_input_has_no_squad() {
    let z = std::fs::read(format!("{}/../../fixtures/wvw-small.anon.zevtc", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert!(native(&z).as_object().unwrap().get("squad").is_none());
}

#[test]
fn sqad_does_not_change_anything_else() {
    let (sq, t0, end) = facts();
    let plain = native(&plain_axlog());
    let ax = with_squad(encode_squad(&roster(t0, end, &sq[0], &sq[1])).unwrap(), Codec::Zstd);
    let mut doc = native(&ax);
    assert!(doc.as_object_mut().unwrap().remove("squad").is_some());
    assert_eq!(doc, plain);
}

fn table(rows: &[SquadRow], members: &[u8]) -> Vec<u8> {
    let mut w = ColumnWriter::new(rows.len());
    w.scalars("time", rows.iter().map(|r| r.time));
    w.scalars("member", rows.iter().map(|r| r.member));
    w.scalars("kind", rows.iter().map(|r| r.kind));
    w.scalars("value", rows.iter().map(|r| r.value));
    w.blob("members", members);
    w.finish().unwrap()
}

#[test]
fn corrupt_sqad_parses_without_squad() {
    let plain = native(&plain_axlog());
    let good_members = br#"[{"account":"A.1","character":"A","guid":null}]"#;
    let bad: Vec<Vec<u8>> = vec![
        table(&[], b"not json"),
        table(&[row(1, 5, KIND_JOIN, 0)], good_members),
        b"garbage".to_vec(),
        Vec::new(),
    ];
    for data in bad {
        let doc = native(&with_squad(data, Codec::None));
        assert!(doc.as_object().unwrap().get("squad").is_none());
        assert_eq!(doc, plain);
    }
}

#[test]
fn undecompressable_sqad_parses_without_squad() {
    // Declared zstd but not zstd.
    let ax = with_squad(vec![1, 2, 3], Codec::Zstd);
    assert!(native(&ax).as_object().unwrap().get("squad").is_none());
}

#[test]
fn stored_results_include_squad() {
    use axilog_api::results::{results_section, stored_hit, ServeRequest, Stored, STORED_DEFAULT_OPTS};
    use axlog_format::RSLT_ID;
    let (sq, t0, end) = facts();
    let ax = with_squad(encode_squad(&roster(t0, end, &sq[0], &sq[1])).unwrap(), Codec::Zstd);
    let data = results_section(&ax, &STORED_DEFAULT_OPTS, "t.axlog").unwrap();
    let ax = add_section(&ax, &Section { id: RSLT_ID, codec: Codec::Zstd, data }).unwrap();
    let req = ServeRequest { opts: STORED_DEFAULT_OPTS, outputs: NATIVE, blocks: None, raw: false };
    let Some(Stored::Value(doc)) = stored_hit(&ax, &req, Some("t.axlog")).and_then(|h| h.native) else {
        panic!("expected a stored hit")
    };
    assert_eq!(doc["squad"]["members"].as_array().unwrap().len(), 3);
}

#[test]
fn rejoin_without_a_subgroup_row_has_no_subgroup() {
    let (sq, t0, end) = facts();
    let m = |a: &(u64, String, String)| SquadMember { account: a.1.clone(), character: a.2.clone(), guid: None };
    let r = SquadRoster {
        members: vec![m(&sq[0])],
        rows: vec![
            row(t0, 0, KIND_JOIN, 0),
            row(t0, 0, KIND_SUBGROUP, 2),
            row(t0 + 1000, 0, KIND_LEAVE, 0),
            row(t0 + 2000, 0, KIND_JOIN, 0),
        ],
    };
    let doc = native(&with_squad(encode_squad(&r).unwrap(), Codec::Zstd));
    let mem = &doc["squad"]["members"][0];
    assert_eq!(mem["spans"], json!([{"start_ms": t0, "end_ms": t0 + 1000}, {"start_ms": t0 + 2000, "end_ms": end}]));
    assert_eq!(mem["subgroups"], json!([{"subgroup": 2, "start_ms": t0, "end_ms": t0 + 1000}]));
}

#[test]
fn a_commander_who_leaves_stops_being_commander() {
    let (sq, t0, end) = facts();
    let m = |a: &(u64, String, String)| SquadMember { account: a.1.clone(), character: a.2.clone(), guid: None };
    let r = SquadRoster {
        members: vec![m(&sq[0]), m(&sq[1])],
        rows: vec![
            row(t0, 0, KIND_JOIN, 0),
            row(t0, 0, KIND_ROLE, 5),
            row(t0 + 1000, 0, KIND_LEAVE, 0),
            // Invited, then joined: the invited role may sit outside a span.
            row(t0, 1, KIND_ROLE, 3),
            row(t0 + 500, 1, KIND_JOIN, 0),
            row(t0 + 500, 1, KIND_ROLE, 4),
        ],
    };
    let doc = native(&with_squad(encode_squad(&r).unwrap(), Codec::Zstd));
    let a = &doc["squad"]["members"][0];
    assert_eq!(a["spans"], json!([{"start_ms": t0, "end_ms": t0 + 1000}]));
    assert_eq!(a["roles"], json!([{"role": "commander", "start_ms": t0, "end_ms": t0 + 1000}]));
    let b = &doc["squad"]["members"][1];
    assert_eq!(
        b["roles"],
        json!([{"role": "invited", "start_ms": t0, "end_ms": t0 + 500}, {"role": "member", "start_ms": t0 + 500, "end_ms": end}])
    );
}

#[test]
fn a_commander_who_rejoins_without_a_role_row_has_no_role() {
    let (sq, t0, end) = facts();
    let m = |a: &(u64, String, String)| SquadMember { account: a.1.clone(), character: a.2.clone(), guid: None };
    let r = SquadRoster {
        members: vec![m(&sq[0])],
        rows: vec![
            row(t0, 0, KIND_JOIN, 0),
            row(t0, 0, KIND_ROLE, 5),
            row(t0 + 1000, 0, KIND_LEAVE, 0),
            row(t0 + 2000, 0, KIND_JOIN, 0),
        ],
    };
    let doc = native(&with_squad(encode_squad(&r).unwrap(), Codec::Zstd));
    let a = &doc["squad"]["members"][0];
    assert_eq!(
        a["spans"],
        json!([{"start_ms": t0, "end_ms": t0 + 1000}, {"start_ms": t0 + 2000, "end_ms": end}])
    );
    assert_eq!(a["roles"], json!([{"role": "commander", "start_ms": t0, "end_ms": t0 + 1000}]));
}

#[test]
fn rows_after_the_last_event_are_clamped_and_empty_intervals_dropped() {
    let (sq, t0, end) = facts();
    let m = |a: &(u64, String, String)| SquadMember { account: a.1.clone(), character: a.2.clone(), guid: None };
    let r = SquadRoster {
        members: vec![m(&sq[0]), m(&sq[1])],
        rows: vec![
            row(t0, 0, KIND_JOIN, 0),
            row(t0, 0, KIND_ROLE, 4),
            row(end + 1000, 0, KIND_ROLE, 5), // starts past the end: dropped
            row(end + 2000, 0, KIND_LEAVE, 0),
            row(end, 1, KIND_JOIN, 0), // starts exactly at the end: empty, dropped
            row(end + 500, SQUAD_WIDE, KIND_READY_CHECK, 1),
            row(end + 900, SQUAD_WIDE, KIND_READY_CHECK, 0),
        ],
    };
    let doc = native(&with_squad(encode_squad(&r).unwrap(), Codec::Zstd));
    let sqd = &doc["squad"];
    let a = &sqd["members"][0];
    assert_eq!(a["spans"], json!([{"start_ms": t0, "end_ms": end}]));
    assert_eq!(a["roles"], json!([{"role": "member", "start_ms": t0, "end_ms": end}]));
    assert_eq!(sqd["members"][1]["spans"], json!([]));
    assert_eq!(sqd["ready_checks"], json!([]));
}
