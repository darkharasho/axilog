//! `.axlog` input must produce the same report as the `.zevtc` it was
//! converted from, apart from the one additive `axilog.input_format` key.

use axilog_api::{parse_report_v1, ParseOpts};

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

fn to_axlog(zevtc: &[u8]) -> Vec<u8> {
    let evtc = axilog_core::evtc::inflate_zevtc(zevtc).expect("inflate");
    let f = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).expect("convert");
    axlog_format::write_axlog(&f).expect("write_axlog")
}

#[test]
fn axlog_reports_match_zevtc_except_input_format() {
    for path in fixtures() {
        let z = std::fs::read(&path).unwrap();
        let a = to_axlog(&z);
        let name = path.file_name().unwrap().to_str().unwrap();
        for (label, opts) in [("default", ParseOpts::default()), ("everything", ParseOpts::everything())] {
            let rz = parse_report_v1(&z, &opts, Some(name)).unwrap();
            let ra = parse_report_v1(&a, &opts, Some(name)).unwrap();
            assert_eq!(ra.axilog.input_format.as_deref(), Some("axlog"), "{name} {label}");

            let jz = serde_json::to_value(&rz).unwrap();
            let mut ja = serde_json::to_value(&ra).unwrap();
            assert!(ja["axilog"].as_object_mut().unwrap().remove("input_format").is_some());
            assert!(jz["axilog"].get("input_format").is_none());
            assert_eq!(jz, ja, "{name} {label}: native value differs");
            assert_eq!(
                serde_json::to_string(&jz).unwrap(),
                serde_json::to_string(&ja).unwrap(),
                "{name} {label}: native text differs"
            );

            let ez = serde_json::to_string(&axilog_ei::to_ei_json(&rz, None)).unwrap();
            let ea = serde_json::to_string(&axilog_ei::to_ei_json(&ra, None)).unwrap();
            assert_eq!(ez, ea, "{name} {label}: ei-json differs");
        }
    }
}

#[test]
fn zevtc_report_has_no_input_format() {
    let z = std::fs::read(&fixtures()[0]).unwrap();
    let r = parse_report_v1(&z, &ParseOpts::everything(), Some("x.zevtc")).unwrap();
    let v = serde_json::to_value(&r).unwrap();
    assert!(v["axilog"].get("input_format").is_none());
    assert!(!serde_json::to_string(&v).unwrap().contains("input_format"));
}
