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
const HASHED_AT: u32 = 1;

/// (`.axlog` name, native sha256 hex, ei sha256 hex)
const EXPECTED: &[(&str, &str, &str)] = &[
    ("wvw-small.anon.axlog", "a95ede0eba5bf1ed450f0a9d5c2a45ff0d736a1d5af677211fbde532d2391c05", "896ac37cca2db66e79e249a9f014aa000a4f0d257b5dd32f7d625c17e101e101"),
    ("fractal-kanaxai-wipe.anon.axlog", "77c3aac1dc38d00d88faff80d43026355edb8d9483b9774bb7618f4d071bd708", "606dc2130ed125ca1f1914ef34e32bca540804a84755cccfc518bae50a43a908"),
    ("fractal-whispering-shadow-kill.anon.axlog", "6c6bac3eba708735807238b6f7d87b75e4861ce30c889b2d02450bc087818aa8", "fe30a4c46eb379a345835b345f9878c2603d4ac74a07e769944f982145c06dc9"),
    ("golem-kitty-abort-1.anon.axlog", "83da7e1aec503e21575406229647f012ac6fa6edd7b556035b35c9a01493ecb9", "91e06ffa87bab7780667e06ab4df861343f6740f4885f6c769b10d47ffcc579a"),
    ("golem-kitty-abort-2.anon.axlog", "1b520fab735866924d0cf8e0fc39a5beb49983473b62fd911c163db75147a854", "f7ed6280c3b75780fb0e5a70000c4312d2a651fb0fd5ef9dfff2c64d11357a63"),
    ("golem-kitty-kill.anon.axlog", "a5e5326a163fabe84b57736f82e0eb815a2eb135666bd6442ecd320353222ae1", "8654ad88681b5134d8793f940d98a4140f63fea0b5be130f1a7da0ba36c5b52b"),
    ("raid-w1-gorseval-kill.anon.axlog", "4f64fb7a70bbbc3696e962d4ca58d08134e014561c63172756ec0c7ba3040c59", "6d8c45a3098d4e6801fee85e7dd8dff76629f60d0c494e0a5128454aba4c433d"),
    ("raid-w2-slothasor-kill.anon.axlog", "cad6d3d5018496647e2b6a8f8051543b04f6a7e1dbad2969d04c886aa6cd637a", "d2b0a29c51bbd5b1f5deb7f7e964a8f0a7ba7fc439e513b027abff089f07bebb"),
    ("raid-w3-keep-construct-kill.anon.axlog", "eecf34828f3e5f8e5147c5cacd1d57e28fc7bb8348829b2870fd438e0b3d35ea", "52295c672baee1c75feac645542a63e6295708ca01d1b655fcfb2dbb043ce968"),
    ("raid-w3-keep-construct-wipe.anon.axlog", "cbcee4ed13572bd94233b72373ba0872c73d358f24838f84d0de1a3eb4878ed1", "942bcb198712f59476b50d4534633419e3d3c757ffbe9de93e1e6fc0d0ea898a"),
    ("raid-w3-xera-wipe.anon.axlog", "ef29b7074df9b25f2ab782432b286c4b32e8e7bdf27e5641c99111ace61fefa6", "8f4426db4d1ab2feda2a0e7ab66beae41f68c006341bf4d4472de7bb48cab59e"),
    ("raid-w4-samarog-kill.anon.axlog", "f58cad132511e40816f8a64c2e02c3ab79120feb6ef0eb04e6dad0726d474581", "20f9af9138505f2f8060c6932a833efa0e28b2c275f4afa33cf169d749843645"),
    ("strike-boneskinner-kill.anon.axlog", "32013a83c22f9eed38ac93b5a724f50461e5b08d175376f8d3848a885f4db83f", "023d513987446a6db96636b6911fe1061699994bb848cbe81154980c1001d6cb"),
    ("strike-harvest-temple-wipe.anon.axlog", "39e8c076ad022b6ac61a791b3c2a991439475ba32723294f4108dc49e74bbf3b", "1336e716244f328d6f619955fad45831adc90de607bbaecd8ac95bb9e73be5bf"),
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
