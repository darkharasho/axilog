//! Guards `RESULTS_VERSION`: stored results are only valid while parse output
//! is unchanged, so any change to it must come with a version bump.
//!
//! Each fixture is converted to `.axlog` and rendered with `STORED_DEFAULT_OPTS`, exactly
//! what a writer stores. Float math goes through the pure-Rust `libm` crate, so the hashes
//! are the same on every platform.

use axilog_api::results::{RESULTS_VERSION, STORED_DEFAULT_OPTS};
use axilog_api::{json_bytes, render, Outputs};
use sha2::{Digest, Sha256};

/// The `RESULTS_VERSION` that `EXPECTED` was generated at.
const HASHED_AT: u32 = 3;

/// (`.axlog` name, native sha256 hex, ei sha256 hex)
const EXPECTED: &[(&str, &str, &str)] = &[
    ("wvw-small.anon.axlog", "829ef6e64f02a23e6f033632dc42021ce44e348444468603a6fdb3448601fabf", "0746f63ea2a361c7bdfdea0020c68e6ec82543538eb89a6a0468e066d1e4b160"),
    ("fractal-kanaxai-wipe.anon.axlog", "f22f6e4ae1be29d5ce2cd4f09633ad08b9353d8afd948be56e146fdea295316e", "20b1d7e6e00eeb03a9f6387f438c3237494496da2a2437ea71881f5501c358ee"),
    ("fractal-whispering-shadow-kill.anon.axlog", "0d1db36e2cca2936fd184840aedfb1e707725c778f95c39536fcda6d4cdc5b02", "5ea3c2a3ab85bb5e8158ca3ee634503761e1d540ef59d4fae55250a982b105f5"),
    ("golem-kitty-abort-1.anon.axlog", "b86e8d199b7fea6fa467c74793e0e0af1b677b938b4e0ebea835a10805f627de", "18987965293f8037576ce60f48890d7cfcb5244d15d13691e0aa63a190cc4b3a"),
    ("golem-kitty-abort-2.anon.axlog", "6730cf2c3891e7387498dafbd3eeae9407fc3cdc2216bd3d2ebe53c0b932e0d5", "c7c3c50e026cb743d33f8d7d34ffeb8d29d96d9f85507ae7c0ab327f43d533ab"),
    ("golem-kitty-kill.anon.axlog", "bdff42bd0208e2b517abf08d5649cf31c0224700e4f432778f7b0a879027a8a4", "64598407bb74f84f88d44fc71a071ab5882abdabbb9b2041b4f03f7fa692c5f2"),
    ("raid-w1-gorseval-kill.anon.axlog", "590730a9982f95351fc355ea272d4931249bbb0f00e36196f3bb5bf059c0875c", "ec129aff3d9da119c9d0b4ce81282ef27fb3e2c5db8a7f1e5e987c7132aa3a4b"),
    ("raid-w2-slothasor-kill.anon.axlog", "a83902cc613b2bb3c8d9b8cff98add97a4576cf68f7a9135571c95e3381423d2", "68ed84954ef2301cd4b1eb1125aa8dc5c99c86f141fd7b1a7888745ddc95b382"),
    ("raid-w3-keep-construct-kill.anon.axlog", "a99f7a3643587d5b86716973c20e1cd784ea68019ac5883814eee99fdb0b407b", "2eca69d98a35bfcc45a73defb267832ed5f09a17d11c0c0f0205fcc3243d1e53"),
    ("raid-w3-keep-construct-wipe.anon.axlog", "a60ca1af3e19fffe4aaf2d9a9bef02393755090091059a98d177318853aef90d", "6f4987fb916f3ec553671d000bc7a7cf6214a91b4569ce2204917dd8d0658bdf"),
    ("raid-w3-xera-wipe.anon.axlog", "5082bd91f16ccdf3dbd538fe893d522d0a9c71a533c00512fd8c5ca414733e8a", "c82a1e9bb858a1e54e0ad49440de8ba2cdf002d05f3aad95ecdabf54f1dda8d8"),
    ("raid-w4-samarog-kill.anon.axlog", "51b8d3f28a2fef271a93d6d65dede5a697d6362cb0e86cc72a9b5d6ccc58186b", "66399eb74cb2483a83b2ccfa2c28d2896e57244b64dd850f2836b689489ee17c"),
    ("strike-boneskinner-kill.anon.axlog", "165ae1656ff5c7fd7f78beeb2258e41b94fec2608be64788512d612c5f72800a", "3176e3ef53334d872424bec0741e873275b0b44681af20b570702828ed801dd8"),
    ("strike-harvest-temple-wipe.anon.axlog", "501706df034017e281321e9978a718abd66b59acb35e7ebde869616c737172d5", "06fb434529ecc4b81c5d080d5daf2dacfa5783095200481ed3183a27ac04f335"),
];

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

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn parse_output_changes_bump_results_version() {
    let mut actual: Vec<(String, String, String)> = Vec::new();
    for path in fixtures() {
        let zevtc = std::fs::read(&path).unwrap();
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let name = format!("{stem}.axlog");
        let evtc = axilog_core::evtc::inflate_zevtc(&zevtc).expect("inflate");
        let file = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).expect("convert");
        let bytes = axlog_format::write_axlog(&file).expect("write_axlog");
        let rendered = render(
            &bytes,
            &STORED_DEFAULT_OPTS,
            Outputs { native: true, ei: true },
            Some(&name),
        )
        .unwrap_or_else(|e| panic!("{name}: render failed: {e:?}"));

        let mut native = serde_json::to_value(rendered.native.expect("native output")).unwrap();
        native["axilog"]["version"] = serde_json::Value::String(String::new());
        let native_hash = sha256_hex(&json_bytes(&native).unwrap());
        let ei_hash = sha256_hex(&json_bytes(&rendered.ei.expect("ei output")).unwrap());
        actual.push((name, native_hash, ei_hash));
    }

    let table: String = actual
        .iter()
        .map(|(n, a, b)| format!("    (\"{n}\", \"{a}\", \"{b}\"),\n"))
        .collect();

    assert_eq!(
        HASHED_AT, RESULTS_VERSION,
        "RESULTS_VERSION changed: paste the table below into EXPECTED and set HASHED_AT\n{table}"
    );

    let names: Vec<&str> = actual.iter().map(|a| a.0.as_str()).collect();
    let pinned: Vec<&str> = EXPECTED.iter().map(|e| e.0).collect();
    if names != pinned {
        panic!(
            "new or removed fixture: re-pin EXPECTED without bumping RESULTS_VERSION. \
             Paste this table into EXPECTED:\n\
             const EXPECTED: &[(&str, &str, &str)] = &[\n{table}];"
        );
    }
    let same = actual
        .iter()
        .zip(EXPECTED)
        .all(|(a, e)| (a.0.as_str(), a.1.as_str(), a.2.as_str()) == *e);
    if !same {
        panic!(
            "parse output changed: bump RESULTS_VERSION in crates/axilog-api/src/results.rs, \
             set HASHED_AT to it and paste this table into EXPECTED:\n\
             const EXPECTED: &[(&str, &str, &str)] = &[\n{table}];"
        );
    }
}
