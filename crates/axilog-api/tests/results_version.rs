//! Guards `RESULTS_VERSION`: stored results are only valid while parse output
//! is unchanged, so any change to it must come with a version bump.
//!
//! Hashes are pinned for Linux x86_64 only; other platforms' libm may differ in
//! the last float digits.

use axilog_api::results::{RESULTS_VERSION, STORED_DEFAULT_OPTS};
use axilog_api::{json_bytes, render, Outputs};
use sha2::{Digest, Sha256};

/// The `RESULTS_VERSION` that `EXPECTED` was generated at.
const HASHED_AT: u32 = 1;

/// (fixture, native sha256 hex, ei sha256 hex)
const EXPECTED: &[(&str, &str, &str)] = &[
    ("wvw-small.anon.zevtc", "2da8912688ffca3ed1a15e20f14d4eacce16afa737b08c0f20f852a1ae6e9816", "896ac37cca2db66e79e249a9f014aa000a4f0d257b5dd32f7d625c17e101e101"),
    ("fractal-kanaxai-wipe.anon.zevtc", "568b8b6caffd7e6b4c300788e6042aafd98c95eabd82ab633f2d1a76f571180c", "606dc2130ed125ca1f1914ef34e32bca540804a84755cccfc518bae50a43a908"),
    ("fractal-whispering-shadow-kill.anon.zevtc", "2e56d7d9edc69663b5897c153bf74a9d8c61c7c994b0a6644a10a24aaddd6cd9", "fe30a4c46eb379a345835b345f9878c2603d4ac74a07e769944f982145c06dc9"),
    ("golem-kitty-abort-1.anon.zevtc", "3762c3853bf0ad4dac2b4c35218ca5e597789b5ba3972bb4d249ac4dd3e230a7", "91e06ffa87bab7780667e06ab4df861343f6740f4885f6c769b10d47ffcc579a"),
    ("golem-kitty-abort-2.anon.zevtc", "5919f4d5f0b69d36472b67f5da5f291d143b90a99c080b6c576ee38c8cbe4d41", "f7ed6280c3b75780fb0e5a70000c4312d2a651fb0fd5ef9dfff2c64d11357a63"),
    ("golem-kitty-kill.anon.zevtc", "6b44f757a33360675d80ca8069202d5b30f623c71255615f8ace74692ded4d21", "8654ad88681b5134d8793f940d98a4140f63fea0b5be130f1a7da0ba36c5b52b"),
    ("raid-w1-gorseval-kill.anon.zevtc", "1e33ec0a69be49dbb302a4297abb514ecda1c63be2cb50d56189fada8f83d1bd", "6d8c45a3098d4e6801fee85e7dd8dff76629f60d0c494e0a5128454aba4c433d"),
    ("raid-w2-slothasor-kill.anon.zevtc", "756b6bca7203ebec19e1d1b2c9ac827618131f003896ad13b762384f6d5a36ac", "d2b0a29c51bbd5b1f5deb7f7e964a8f0a7ba7fc439e513b027abff089f07bebb"),
    ("raid-w3-keep-construct-kill.anon.zevtc", "cbe920782ee800d92eb5708fff0c28d4e6e25eede93b747f2643f36262ba2838", "52295c672baee1c75feac645542a63e6295708ca01d1b655fcfb2dbb043ce968"),
    ("raid-w3-keep-construct-wipe.anon.zevtc", "7d451272497e35c8b6bbfc081d6c2858d74c17597e0171ce6b2998c0477dc084", "942bcb198712f59476b50d4534633419e3d3c757ffbe9de93e1e6fc0d0ea898a"),
    ("raid-w3-xera-wipe.anon.zevtc", "380ca0c3e8ee4e4f5de8734bbfd87d7e675b449dde300d7b542c07b1939e00b8", "8f4426db4d1ab2feda2a0e7ab66beae41f68c006341bf4d4472de7bb48cab59e"),
    ("raid-w4-samarog-kill.anon.zevtc", "ad97227809900d2e8b04d2dc009e6a76149b8499488935350d8f06bc3dbb392f", "20f9af9138505f2f8060c6932a833efa0e28b2c275f4afa33cf169d749843645"),
    ("strike-boneskinner-kill.anon.zevtc", "f8c54885fd11111beba45ea5320c8cab4477d740fe831cb0ec994094b2d65bf5", "023d513987446a6db96636b6911fe1061699994bb848cbe81154980c1001d6cb"),
    ("strike-harvest-temple-wipe.anon.zevtc", "f3e23ce8b6d1e0b150b30ccc741c3261c151aadbb73cf41318de3de004daebc3", "1336e716244f328d6f619955fad45831adc90de607bbaecd8ac95bb9e73be5bf"),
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
#[cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), ignore)]
fn parse_output_changes_bump_results_version() {
    let mut actual: Vec<(String, String, String)> = Vec::new();
    for path in fixtures() {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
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

    let same = actual.len() == EXPECTED.len()
        && actual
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
