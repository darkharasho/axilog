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
const HASHED_AT: u32 = 8;

/// (`.axlog` name, native sha256 hex, ei sha256 hex)
const EXPECTED: &[(&str, &str, &str)] = &[
    ("wvw-small.anon.axlog", "9923a20a2493046f53c98ebc454690a18bd2dc5e36db73587d5ebb96bff2a536", "c9c7a0b6fac6c9c3cdb98dc8e76ad466768541f4d3e0e66fa61ed4240194d468"),
    ("fractal-kanaxai-wipe.anon.axlog", "dba5749e3ec3ad6c425e512dc67399b651b30a2e462e5e4fb43141268193d585", "20b1d7e6e00eeb03a9f6387f438c3237494496da2a2437ea71881f5501c358ee"),
    ("fractal-whispering-shadow-kill.anon.axlog", "f01205c15fc052c9c22a29c13448b8b4a007dc04a1b8e9cb4ec5cd3b58507f34", "2bda22b08a5ffb4dfc0bd88ab7916ad10e905140f10f00cc4ff2cff49d18d4f5"),
    ("golem-kitty-abort-1.anon.axlog", "3acf66a4eca42af898302dfabc8a262263e624f7e53de057f5f9d073eabacd06", "18987965293f8037576ce60f48890d7cfcb5244d15d13691e0aa63a190cc4b3a"),
    ("golem-kitty-abort-2.anon.axlog", "a37926d093fc9b46849632c0b90e7c5e7527f0655e910d1c2a30e98062725c50", "c7c3c50e026cb743d33f8d7d34ffeb8d29d96d9f85507ae7c0ab327f43d533ab"),
    ("golem-kitty-kill.anon.axlog", "25a578d6bd2545a92e24880e866310a883b30a2e86219b2a57caf76cd406436e", "64598407bb74f84f88d44fc71a071ab5882abdabbb9b2041b4f03f7fa692c5f2"),
    ("raid-w1-gorseval-kill.anon.axlog", "772fd82df93800410e715815333ee56561e7d3152f3203f66b2763022f6dcca0", "0792f35481f25e405cf800f5623eeb5977dd93235163be1c3eda0c7967f978fd"),
    ("raid-w2-slothasor-kill.anon.axlog", "1b23369a7420e5c6a9a8147825d38b1a71aba7541c6d3c2f66ad517d7437835b", "740a4f9d16706b88f9896237c2c7e783d32c39098f99e600b74f86a39b348d0f"),
    ("raid-w3-keep-construct-kill.anon.axlog", "71d0e90c9ef08b28def90040f4a96903843b33fa399628d0f88dd37f0802945d", "531dd21dc37e7dd464fb92d8289f90545f8e14c030ec844162f4c02c9ec90467"),
    ("raid-w3-keep-construct-wipe.anon.axlog", "5d01b0e30ae1c79f77b285741956a376811a6284d6e3bf775adc742a4e7a8bae", "fc363e8fdd885aa6a7560e629ec54381283e93c0d97fd662d8a3374eefd15ca8"),
    ("raid-w3-xera-wipe.anon.axlog", "1adf854322768350dcd5d88da6856563457c1d93e86c6502b9e2aea0d4235714", "7570b6c74b792beb86ee18bec39872b5d09f1b0cd34bdfd0b8956f4e623c1b99"),
    ("raid-w4-samarog-kill.anon.axlog", "0116ee6b53ad93302c8190ac12679e21322523ac6a2ad94280b33ae7c0b31843", "9ae266d58a1e5453df33a658942d789c374eb46e6d11619771be43ca33d3442a"),
    ("strike-boneskinner-kill.anon.axlog", "02c5616a16cdd446201204b17125b3730593fc27a8316bc6c93a3aab01a58dbc", "1065f90bd7efd5caad31f27125d0e81b56d6f8c390f775a9f58b915dc15a4297"),
    ("strike-harvest-temple-wipe.anon.axlog", "d00ce5603b023224c1cf2470a9cb2ede0e0667dd4ae79d1926e157e5ba097c22", "119718ebf21bf634bed96f86ff4bd3336eef70ec8952ecdaac38813faa8e1253"),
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
