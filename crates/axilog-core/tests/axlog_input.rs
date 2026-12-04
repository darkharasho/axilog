//! `.axlog` input: decoded by magic into the same `RawLog` as the `.zevtc`.

use axilog_core::evtc::{decode_raw, decode_raw_with_meta, inflate_zevtc, input_is_axlog};
use axlog_format::{from_evtc_bytes, write_axlog, Meta};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn fixtures() -> Vec<PathBuf> {
    let mut v = vec![root().join("wvw-small.anon.zevtc")];
    let mut pve: Vec<PathBuf> = std::fs::read_dir(root().join("pve"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "zevtc"))
        .collect();
    pve.sort();
    v.extend(pve);
    v
}

fn to_axlog(z: &[u8], meta: Meta) -> Vec<u8> {
    let evtc = inflate_zevtc(z).unwrap();
    write_axlog(&from_evtc_bytes(&evtc, meta).unwrap()).unwrap()
}

#[test]
fn axlog_decodes_identically_to_zevtc() {
    for p in fixtures() {
        let z = std::fs::read(&p).unwrap();
        let ax = to_axlog(&z, Meta::default());
        assert!(input_is_axlog(&ax));
        assert_eq!(decode_raw(&ax).unwrap(), decode_raw(&z).unwrap(), "{}", p.display());
    }
}

#[test]
fn axlog_inflates_to_same_evtc() {
    for p in fixtures() {
        let z = std::fs::read(&p).unwrap();
        let ax = to_axlog(&z, Meta::default());
        assert_eq!(inflate_zevtc(&ax).unwrap(), inflate_zevtc(&z).unwrap());
    }
}

#[test]
fn meta_only_for_axlog() {
    let z = std::fs::read(root().join("wvw-small.anon.zevtc")).unwrap();
    assert!(decode_raw_with_meta(&z).unwrap().1.is_none());
    let meta = Meta { fight_name: Some("t".into()), ..Meta::default() };
    let ax = to_axlog(&z, meta);
    let (_, m) = decode_raw_with_meta(&ax).unwrap();
    assert_eq!(m.unwrap().fight_name.as_deref(), Some("t"));
}

#[test]
fn magic_not_extension() {
    let z = std::fs::read(root().join("wvw-small.anon.zevtc")).unwrap();
    let ax = to_axlog(&z, Meta::default());
    let dir = std::env::temp_dir().join(format!("axlog_input_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("x.axlog");
    let b = dir.join("y.zevtc");
    std::fs::write(&a, &z).unwrap();
    std::fs::write(&b, &ax).unwrap();
    let expect = decode_raw(&z).unwrap();
    assert_eq!(decode_raw(&std::fs::read(&a).unwrap()).unwrap(), expect);
    assert_eq!(decode_raw(&std::fs::read(&b).unwrap()).unwrap(), expect);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn truncated_axlog_is_container_error() {
    let z = std::fs::read(root().join("wvw-small.anon.zevtc")).unwrap();
    let ax = to_axlog(&z, Meta::default());
    let mut n = 9;
    while n < ax.len() {
        let err = decode_raw(&ax[..n]).unwrap_err();
        let text = err.to_string();
        assert!(
            matches!(err, axilog_core::evtc::EvtcError::Axlog(_)) || text.contains("axlog"),
            "prefix {n}: {text}"
        );
        assert!(!text.to_lowercase().contains("deflate"), "prefix {n}: {text}");
        n += 997;
    }
}

#[test]
fn empty_evtc_axlog() {
    let mut b = Vec::new();
    b.extend_from_slice(b"EVTC20260114");
    b.push(1);
    b.extend_from_slice(&1u16.to_le_bytes());
    b.push(0);
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    let ax = write_axlog(&from_evtc_bytes(&b, Meta::default()).unwrap()).unwrap();
    let raw = decode_raw(&ax).unwrap();
    assert_eq!(raw.log_start_ms(), 0);
    assert!(raw.events.is_empty() && raw.agents.is_empty() && raw.skills.is_empty());
    assert_eq!(raw, decode_raw(&b).unwrap());
}
