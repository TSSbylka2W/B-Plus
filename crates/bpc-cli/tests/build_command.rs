use std::path::PathBuf;
use std::process::Command;

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-build-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn builds_native_and_release_executables() {
    let dir = temp_dir();
    let source = dir.join("main.bplus");
    std::fs::write(&source, "fn main() { print_i64(6 * 7) }\n").expect("write source");
    let source_text = source.to_string_lossy().into_owned();
    let native = dir.join(if cfg!(windows) {
        "native.exe"
    } else {
        "native"
    });
    let output = bpc()
        .args(["build", &source_text, "--backend", "native", "-o"])
        .arg(&native)
        .output()
        .expect("build native");
    assert!(output.status.success(), "{output:?}");
    let ran = Command::new(&native).output().expect("run native image");
    assert!(ran.status.success());
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "42");
    let release = dir.join(if cfg!(windows) {
        "release.exe"
    } else {
        "release"
    });
    let output = bpc()
        .args(["build", &source_text, "--release", "-o"])
        .arg(&release)
        .output()
        .expect("build release");
    assert!(output.status.success(), "{output:?}");
    let ran = Command::new(&release).output().expect("run release image");
    assert!(ran.status.success());
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "42");
    let _ = std::fs::remove_dir_all(&dir);
}
