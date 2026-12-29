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
const HASHED_AT: u32 = 9;

/// (`.axlog` name, native sha256 hex, ei sha256 hex)
const EXPECTED: &[(&str, &str, &str)] = &[
    ("wvw-small.anon.axlog", "8773a5284cb1ca1781c0b8913ac1ebc6679ee13d5e27906e40898f24d193da42", "c9c7a0b6fac6c9c3cdb98dc8e76ad466768541f4d3e0e66fa61ed4240194d468"),
    ("fractal-kanaxai-wipe.anon.axlog", "d3ee3a28549e63ea22084c0adabd1b2bdf32d914435c76f9c0afca50c0e8fe72", "20b1d7e6e00eeb03a9f6387f438c3237494496da2a2437ea71881f5501c358ee"),
    ("fractal-whispering-shadow-kill.anon.axlog", "98e4b17415bcb74256fed4df4404b37b0a4a8e3be0bb04b0b11a5e930a7133cb", "2bda22b08a5ffb4dfc0bd88ab7916ad10e905140f10f00cc4ff2cff49d18d4f5"),
    ("golem-kitty-abort-1.anon.axlog", "3acf66a4eca42af898302dfabc8a262263e624f7e53de057f5f9d073eabacd06", "18987965293f8037576ce60f48890d7cfcb5244d15d13691e0aa63a190cc4b3a"),
    ("golem-kitty-abort-2.anon.axlog", "a37926d093fc9b46849632c0b90e7c5e7527f0655e910d1c2a30e98062725c50", "c7c3c50e026cb743d33f8d7d34ffeb8d29d96d9f85507ae7c0ab327f43d533ab"),
    ("golem-kitty-kill.anon.axlog", "25a578d6bd2545a92e24880e866310a883b30a2e86219b2a57caf76cd406436e", "64598407bb74f84f88d44fc71a071ab5882abdabbb9b2041b4f03f7fa692c5f2"),
    ("raid-w1-gorseval-kill.anon.axlog", "f22b86205e8537399decf4933a0af10d22605cda8d0f2a9d83864777d9632319", "0792f35481f25e405cf800f5623eeb5977dd93235163be1c3eda0c7967f978fd"),
    ("raid-w2-slothasor-kill.anon.axlog", "45336b4f7619e416a699cb0db1aaac19b27eb74952d53a0bf6860612d6e984cd", "740a4f9d16706b88f9896237c2c7e783d32c39098f99e600b74f86a39b348d0f"),
    ("raid-w3-keep-construct-kill.anon.axlog", "d01cfb3689108fdae7dabe5c4c02253da07e726777e7560325f2818a34fc5d7b", "531dd21dc37e7dd464fb92d8289f90545f8e14c030ec844162f4c02c9ec90467"),
    ("raid-w3-keep-construct-wipe.anon.axlog", "f28468497cc72ecaa1b3710fa978eb729ef4025bd6fd6d0faf0a979ff1939060", "fc363e8fdd885aa6a7560e629ec54381283e93c0d97fd662d8a3374eefd15ca8"),
    ("raid-w3-xera-wipe.anon.axlog", "0e1396119708c1885213f2374317234189f3302cb45a2a6207b4f5316998350d", "7570b6c74b792beb86ee18bec39872b5d09f1b0cd34bdfd0b8956f4e623c1b99"),
    ("raid-w4-samarog-kill.anon.axlog", "dba1e63e839913fa031214e77ccfb584744adde9cba6abf488ae0d5ec8554e9b", "9ae266d58a1e5453df33a658942d789c374eb46e6d11619771be43ca33d3442a"),
    ("strike-boneskinner-kill.anon.axlog", "94f70ec36346b85646912f086d53df5760dc41b9cc6d92f4903b6fe6553e3ee5", "1065f90bd7efd5caad31f27125d0e81b56d6f8c390f775a9f58b915dc15a4297"),
    ("strike-harvest-temple-wipe.anon.axlog", "dd78edc49eda1bcdf6fd83248e189189271e5d9f6228dd55c881be08ccfed2b4", "119718ebf21bf634bed96f86ff4bd3336eef70ec8952ecdaac38813faa8e1253"),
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
