use std::path::PathBuf;
use std::process::Command;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/wvw-small.anon.zevtc");

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("axilog-convert-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn convert_then_parse_matches() {
    let dir = temp_dir("ok");
    let input = dir.join("in.zevtc");
    std::fs::copy(FIXTURE, &input).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_axilog"))
        .args(["convert", input.to_str().unwrap()])
        .output()
        .expect("run axilog");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let axlog = dir.join("in.axlog");
    assert!(axlog.exists());
    let a = axilog_core::evtc::decode_raw(&std::fs::read(FIXTURE).unwrap()).unwrap();
    let b = axilog_core::evtc::decode_raw(&std::fs::read(&axlog).unwrap()).unwrap();
    assert_eq!(a, b);
    // No temp files left behind.
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn convert_refuses_axlog_input() {
    let dir = temp_dir("refuse");
    let input = dir.join("in.zevtc");
    std::fs::copy(FIXTURE, &input).unwrap();
    let bin = env!("CARGO_BIN_EXE_axilog");
    assert!(Command::new(bin).args(["convert", input.to_str().unwrap()]).status().unwrap().success());
    // Magic, not extension: a renamed copy is still refused.
    let renamed = dir.join("renamed.zevtc");
    std::fs::copy(dir.join("in.axlog"), &renamed).unwrap();
    for p in [dir.join("in.axlog"), renamed] {
        let out = Command::new(bin).args(["convert", p.to_str().unwrap()]).output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("already .axlog"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn convert_refuses_to_overwrite_its_input() {
    let dir = temp_dir("same");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let original = std::fs::read(FIXTURE).unwrap();
    let bin = env!("CARGO_BIN_EXE_axilog");
    // A .zevtc renamed to .axlog: the default output path is the input itself.
    let renamed = dir.join("X.axlog");
    std::fs::write(&renamed, &original).unwrap();
    // An explicit output naming the input, directly or through another spelling.
    let input = dir.join("in.zevtc");
    std::fs::write(&input, &original).unwrap();
    let other_spelling = dir.join("sub").join("..").join("in.zevtc");
    let cases: [Vec<&std::ffi::OsStr>; 3] = [
        vec![renamed.as_os_str()],
        vec![input.as_os_str(), input.as_os_str()],
        vec![input.as_os_str(), other_spelling.as_os_str()],
    ];
    for args in cases {
        let out = Command::new(bin).arg("convert").args(&args).output().unwrap();
        assert!(!out.status.success(), "{args:?} succeeded");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("same file as the input"), "{args:?}: {err}");
    }
    assert_eq!(std::fs::read(&renamed).unwrap(), original);
    assert_eq!(std::fs::read(&input).unwrap(), original);
    let _ = std::fs::remove_dir_all(&dir);
}
