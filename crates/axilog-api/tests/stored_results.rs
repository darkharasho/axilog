//! Stored results: what `results_section` writes, and what `stored_hit` serves back.
use axilog_api::project::{project, ALWAYS_KEPT};
use axilog_api::results::{
    options_byte, results_section, stored_hit, ResultsError, ServeRequest, Stored, RESULTS_VERSION, STORED_DEFAULT_OPTS,
};
use axilog_api::{json_bytes, render, Outputs, ParseOpts};
use axlog_format::{add_section, encode_results, Codec, Section, StoredResults, RSLT_ID};
use serde_json::Value;

const NAME: &str = "wvw-small.axlog";
const BOTH: Outputs = Outputs { native: true, ei: true };

fn zevtc() -> Vec<u8> {
    std::fs::read(format!("{}/../../fixtures/wvw-small.anon.zevtc", env!("CARGO_MANIFEST_DIR"))).expect("fixture")
}

fn plain_axlog() -> Vec<u8> {
    let evtc = axilog_core::evtc::inflate_zevtc(&zevtc()).expect("inflate");
    let f = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).expect("convert");
    axlog_format::write_axlog(&f).expect("write_axlog")
}

fn axlog_with_results(name: &str, opts: &ParseOpts) -> Vec<u8> {
    let axlog = plain_axlog();
    let data = results_section(&axlog, opts, name).expect("results_section");
    add_section(&axlog, &Section { id: RSLT_ID, codec: Codec::Zstd, data }).expect("add_section")
}

/// An `.axlog` with a hand-built `RSLT`.
fn axlog_with(r: &StoredResults) -> Vec<u8> {
    let data = encode_results(r).unwrap();
    add_section(&plain_axlog(), &Section { id: RSLT_ID, codec: Codec::Zstd, data }).unwrap()
}

fn stamp(opts: &ParseOpts, native: Option<&[u8]>, ei: Option<&[u8]>) -> StoredResults {
    StoredResults {
        results_version: RESULTS_VERSION,
        options: options_byte(opts),
        generated_from: NAME.into(),
        native: native.map(<[u8]>::to_vec),
        ei: ei.map(<[u8]>::to_vec),
    }
}

fn req<'a>(opts: ParseOpts, outputs: Outputs, blocks: Option<&'a [String]>, raw: bool) -> ServeRequest<'a> {
    ServeRequest { opts, outputs, blocks, raw }
}

fn fresh(opts: &ParseOpts) -> (Vec<u8>, Vec<u8>) {
    let r = render(&plain_axlog(), opts, BOTH, Some(NAME)).unwrap();
    (json_bytes(&r.native.unwrap()).unwrap(), json_bytes(&r.ei.unwrap()).unwrap())
}

fn raw(s: Option<Stored>) -> Vec<u8> {
    match s {
        Some(Stored::Raw(b)) => b,
        _ => panic!("expected Stored::Raw"),
    }
}

fn value(s: Option<Stored>) -> Value {
    match s {
        Some(Stored::Value(v)) => v,
        _ => panic!("expected Stored::Value"),
    }
}

fn block_paths() -> Vec<String> {
    [
        "blocks.replay",
        "blocks.damage",
        "blocks.series",
        "blocks.contribution",
        "blocks.boons",
        "blocks.conditions",
        "blocks.cc.taken_events",
        "blocks.focus",
    ]
    .map(String::from)
    .to_vec()
}

#[test]
fn hit_serves_exactly_what_a_fresh_parse_returns() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    let hit = stored_hit(&axlog, &req(STORED_DEFAULT_OPTS, BOTH, None, true), Some(NAME)).expect("hit");
    let (fn_, fe) = fresh(&STORED_DEFAULT_OPTS);
    let (n, e) = (raw(hit.native), raw(hit.ei));
    assert!(n == fn_, "native bytes differ");
    assert!(e == fe, "ei bytes differ");
    let doc: Value = serde_json::from_slice(&n).unwrap();
    assert_eq!(doc["axilog"]["input_format"], "axlog");
    assert_eq!(doc["axilog"]["generated_from"], NAME);
}

#[test]
fn hit_with_blocks_equals_fresh_projection() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    let paths = block_paths();
    let hit = stored_hit(&axlog, &req(STORED_DEFAULT_OPTS, BOTH, Some(&paths), true), Some(NAME)).expect("hit");
    let fresh_native = render(&plain_axlog(), &STORED_DEFAULT_OPTS, BOTH, Some(NAME)).unwrap().native.unwrap();
    let want = project(&fresh_native, &paths).unwrap();
    assert_eq!(json_bytes(&value(hit.native)).unwrap(), json_bytes(&want).unwrap());
    // ei with raw stays raw even when blocks is set (P13).
    assert!(raw(hit.ei) == fresh(&STORED_DEFAULT_OPTS).1);
}

#[test]
fn hit_non_raw_equals_fresh_value() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    let hit = stored_hit(&axlog, &req(STORED_DEFAULT_OPTS, BOTH, None, false), Some(NAME)).expect("hit");
    let r = render(&plain_axlog(), &STORED_DEFAULT_OPTS, BOTH, Some(NAME)).unwrap();
    assert_eq!(value(hit.native), serde_json::to_value(r.native.unwrap()).unwrap());
    assert_eq!(value(hit.ei), serde_json::to_value(r.ei.unwrap()).unwrap());
}

#[test]
fn hit_serves_only_requested_outputs() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    let outputs = Outputs { native: false, ei: true };
    let hit = stored_hit(&axlog, &req(STORED_DEFAULT_OPTS, outputs, None, true), Some(NAME)).expect("hit");
    assert!(hit.native.is_none());
    assert!(hit.ei.is_some());
}

#[test]
fn everything_matches_the_same_resolved_options() {
    let six = ParseOpts {
        replay: true,
        skill_damage: true,
        timeseries: true,
        missiles: true,
        rotation: true,
        modifiers: true,
        everything: false,
    };
    let axlog = axlog_with_results(NAME, &six);
    assert!(stored_hit(&axlog, &req(ParseOpts::everything(), BOTH, None, true), Some(NAME)).is_some());
}

#[test]
fn served_from_storage_not_reparsed() {
    let axlog = axlog_with(&stamp(&STORED_DEFAULT_OPTS, None, Some(br#"{"sentinel":1}"#)));
    let outputs = Outputs { native: false, ei: true };
    let hit = stored_hit(&axlog, &req(STORED_DEFAULT_OPTS, outputs, None, true), Some(NAME)).expect("hit");
    assert_eq!(raw(hit.ei), br#"{"sentinel":1}"#);
}

fn miss(axlog: &[u8], opts: ParseOpts, outputs: Outputs, blocks: Option<&[String]>, gf: Option<&str>) {
    assert!(stored_hit(axlog, &req(opts, outputs, blocks, true), gf).is_none());
}

#[test]
fn miss_when_results_version_differs() {
    let mut r = stamp(&STORED_DEFAULT_OPTS, Some(b"{}"), Some(b"{}"));
    r.results_version = RESULTS_VERSION + 1;
    miss(&axlog_with(&r), STORED_DEFAULT_OPTS, BOTH, None, Some(NAME));
}

#[test]
fn miss_when_options_differ() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    let other = ParseOpts { timeseries: false, modifiers: false, ..STORED_DEFAULT_OPTS };
    miss(&axlog, other, BOTH, None, Some(NAME));
}

#[test]
fn miss_when_generated_from_differs() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    miss(&axlog, STORED_DEFAULT_OPTS, BOTH, None, Some("other.axlog"));
    miss(&axlog, STORED_DEFAULT_OPTS, BOTH, None, None);
}

#[test]
fn miss_when_an_output_is_not_held() {
    let axlog = axlog_with(&stamp(&STORED_DEFAULT_OPTS, None, Some(b"{}")));
    miss(&axlog, STORED_DEFAULT_OPTS, Outputs { native: true, ei: false }, None, Some(NAME));
}

#[test]
fn miss_on_bad_crc() {
    let mut axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    *axlog.last_mut().unwrap() ^= 0xff; // RSLT is the last section
    miss(&axlog, STORED_DEFAULT_OPTS, BOTH, None, Some(NAME));
}

#[test]
fn miss_on_bad_json() {
    let axlog = axlog_with(&stamp(&STORED_DEFAULT_OPTS, Some(b"{"), Some(b"{}")));
    miss(&axlog, STORED_DEFAULT_OPTS, BOTH, None, Some(NAME));
    // Also when it would be served as a value.
    assert!(stored_hit(&axlog, &req(STORED_DEFAULT_OPTS, BOTH, None, false), Some(NAME)).is_none());
}

#[test]
fn miss_on_zevtc_input() {
    miss(&zevtc(), STORED_DEFAULT_OPTS, BOTH, None, Some(NAME));
}

#[test]
fn miss_without_rslt() {
    miss(&plain_axlog(), STORED_DEFAULT_OPTS, BOTH, None, Some(NAME));
}

#[test]
fn miss_on_envelope_subpath() {
    let axlog = axlog_with_results(NAME, &STORED_DEFAULT_OPTS);
    assert!(ALWAYS_KEPT.contains(&"axilog"));
    let paths = vec!["axilog.version".to_string()];
    miss(&axlog, STORED_DEFAULT_OPTS, BOTH, Some(&paths), Some(NAME));
    let bad = vec!["blocks.nope".to_string()];
    miss(&axlog, STORED_DEFAULT_OPTS, BOTH, Some(&bad), Some(NAME));
}

#[test]
fn results_section_refuses_zevtc() {
    assert!(matches!(results_section(&zevtc(), &STORED_DEFAULT_OPTS, NAME), Err(ResultsError::NotAxlog)));
}
