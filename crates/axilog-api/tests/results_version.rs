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
const HASHED_AT: u32 = 5;

/// (`.axlog` name, native sha256 hex, ei sha256 hex)
const EXPECTED: &[(&str, &str, &str)] = &[
    ("wvw-small.anon.axlog", "5dbfb19dde4996f46e16852a10652302303f92690e8cdb77296f2daeeb26f57c", "0746f63ea2a361c7bdfdea0020c68e6ec82543538eb89a6a0468e066d1e4b160"),
    ("fractal-kanaxai-wipe.anon.axlog", "dba5749e3ec3ad6c425e512dc67399b651b30a2e462e5e4fb43141268193d585", "20b1d7e6e00eeb03a9f6387f438c3237494496da2a2437ea71881f5501c358ee"),
    ("fractal-whispering-shadow-kill.anon.axlog", "3220fdff7cd5364fa9ee981262d4cdeca010a2410c79c845173f5c4f2e18e2a1", "5ea3c2a3ab85bb5e8158ca3ee634503761e1d540ef59d4fae55250a982b105f5"),
    ("golem-kitty-abort-1.anon.axlog", "3acf66a4eca42af898302dfabc8a262263e624f7e53de057f5f9d073eabacd06", "18987965293f8037576ce60f48890d7cfcb5244d15d13691e0aa63a190cc4b3a"),
    ("golem-kitty-abort-2.anon.axlog", "a37926d093fc9b46849632c0b90e7c5e7527f0655e910d1c2a30e98062725c50", "c7c3c50e026cb743d33f8d7d34ffeb8d29d96d9f85507ae7c0ab327f43d533ab"),
    ("golem-kitty-kill.anon.axlog", "25a578d6bd2545a92e24880e866310a883b30a2e86219b2a57caf76cd406436e", "64598407bb74f84f88d44fc71a071ab5882abdabbb9b2041b4f03f7fa692c5f2"),
    ("raid-w1-gorseval-kill.anon.axlog", "72b5af8e200f0cd972f169ac11b8dac66d8f9d2bb4845de3c2254593e302e8eb", "ec129aff3d9da119c9d0b4ce81282ef27fb3e2c5db8a7f1e5e987c7132aa3a4b"),
    ("raid-w2-slothasor-kill.anon.axlog", "4e521540a52326773b6fec611559b554069f201edead6e6265a6e382c30ae392", "68ed84954ef2301cd4b1eb1125aa8dc5c99c86f141fd7b1a7888745ddc95b382"),
    ("raid-w3-keep-construct-kill.anon.axlog", "c10b026bf10907c2c1a512dc1dc364ef630a987b89a55e6360b2a8ff2c14c2f7", "2eca69d98a35bfcc45a73defb267832ed5f09a17d11c0c0f0205fcc3243d1e53"),
    ("raid-w3-keep-construct-wipe.anon.axlog", "8981d0a8fea86ac1344c7aa7ae2afa729ecd59a2cd6e45c589e28395130b9840", "fb53b2bb103bc1cf5d3451e7f2b9b5d66d1b8a613a9b9e0d43ebac77cf6a2812"),
    ("raid-w3-xera-wipe.anon.axlog", "d867e1e030d64638ba89668dad0c34e4db82a4cbda04b44ca6fc888633c851d9", "da0a83681c36d77d3a744f95ecf7472fc044265bd85e8d834f202eb9251c99a1"),
    ("raid-w4-samarog-kill.anon.axlog", "01f5f13498224295bc9d71dee060d508e18a42ab9a7230207ef0c5d249468cd6", "9ae266d58a1e5453df33a658942d789c374eb46e6d11619771be43ca33d3442a"),
    ("strike-boneskinner-kill.anon.axlog", "8a7af28c8bd141c7e74801c01367005f0f072ca114b9136acaed07673f194516", "4949d86136eeae3a4e03739dba57e724ae301e7fca5d39c2c53b7bb0034936b7"),
    ("strike-harvest-temple-wipe.anon.axlog", "2a317756c8af4723b56ed49cd04c287cf34c7d00867a1d78bc1daa41852b3fcd", "06fb434529ecc4b81c5d080d5daf2dacfa5783095200481ed3183a27ac04f335"),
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
