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
