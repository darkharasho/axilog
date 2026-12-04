//! The native `revives` list on real fixtures: present exactly when the log
//! has resurrect channels, entity ids that resolve, and the same list for a
//! `.zevtc` and its `.axlog` conversion.
use axilog_api::{render, Outputs, ParseOpts};
use serde_json::Value;

const NATIVE: Outputs = Outputs { native: true, ei: false };

fn fixtures() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut v = vec![root.join("wvw-small.anon.zevtc")];
    let mut pve: Vec<_> = std::fs::read_dir(root.join("pve"))
        .expect("fixtures/pve readable")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "zevtc"))
        .collect();
    pve.sort();
    v.extend(pve);
    v
}

fn native(bytes: &[u8]) -> Value {
    let r = render(bytes, &ParseOpts::default(), NATIVE, Some("t")).expect("render");
    serde_json::to_value(r.native.unwrap()).unwrap()
}

#[test]
fn revives_match_the_core_pass_and_resolve_to_entities() {
    let mut seen = 0;
    for path in fixtures() {
        let zevtc = std::fs::read(&path).unwrap();
        let raw = axilog_core::evtc::decode_raw(&zevtc).unwrap();
        let enc = axilog_core::model::resolve(&raw);
        let core = axilog_core::analysis::revives::build(&raw, &enc);
        let doc = native(&zevtc);
        let name = path.display().to_string();
        let entities = doc["entities"].as_array().unwrap();
        let Some(list) = doc.get("revives") else {
            assert!(core.is_empty(), "{name}: channels found but no revives key");
            continue;
        };
        seen += 1;
        let list = list.as_array().unwrap();
        assert!(!list.is_empty(), "{name}: an empty list must be omitted");
        assert_eq!(list.len(), core.len(), "{name}: every reviver of a fixture is an entity");
        for (out, c) in list.iter().zip(&core) {
            let reviver = &entities[out["reviver"].as_u64().unwrap() as usize];
            assert_eq!(reviver["agent_addr"].as_u64(), Some(c.reviver), "{name}");
            match c.target {
                Some(t) => {
                    let target = &entities[out["target"].as_u64().unwrap() as usize];
                    assert_eq!(target["agent_addr"].as_u64(), Some(t), "{name}");
                }
                None => assert!(out["target"].is_null(), "{name}"),
            }
            assert_eq!(out["start_ms"].as_u64(), Some(c.start_ms));
            assert_eq!(out["end_ms"].as_u64(), Some(c.end_ms));
            assert_eq!(out["outcome"], c.outcome.as_str());
            assert!(c.start_ms <= c.end_ms, "{name}: channel ends before it starts");
        }

        let evtc = axilog_core::evtc::inflate_zevtc(&zevtc).unwrap();
        let file = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).unwrap();
        let axlog = native(&axlog_format::write_axlog(&file).unwrap());
        assert_eq!(axlog["revives"], doc["revives"], "{name}: .axlog and .zevtc differ");
    }
    assert!(seen > 0, "no fixture has a resurrect channel; this test proves nothing");
}

#[test]
fn revives_is_kept_by_projection() {
    let zevtc = std::fs::read(format!("{}/../../fixtures/wvw-small.anon.zevtc", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let full = native(&zevtc);
    let opts = ParseOpts::default();
    let report = axilog_api::parse_report_v1(&zevtc, &opts, Some("t")).unwrap();
    let projected = axilog_api::project::project(&report, &["blocks.damage".to_owned()]).unwrap();
    assert_eq!(projected["revives"], full["revives"]);
}
