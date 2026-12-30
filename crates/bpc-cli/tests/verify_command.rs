use std::path::PathBuf;
use std::process::Command;

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-verify-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn verify_clean_program_prints_all_axes_and_passes() {
    let dir = temp_dir("clean");
    let source = dir.join("clean.bplus");
    std::fs::write(
        &source,
        "fn work(n: i64[0..8]) -> i64 {\n\
         var a: [8]i64 = [1, 1, 1, 1, 1, 1, 1, 1]\n\
         for i in 0..n { a[i] = a[i] + 1 }\n\
         return a[0]\n\
         }\n\
         fn main() { print_i64(work(4)) }\n",
    )
    .expect("write source");
    let output = bpc()
        .arg("verify")
        .arg(&source)
        .output()
        .expect("run bpc verify");
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("bpc verify: 7-axis compiler verification"));
    for number in 1..=7 {
        assert!(
            text.contains(&format!("axis {number} [")),
            "missing axis {number} in:\n{text}"
        );
    }
    assert!(text.contains("result: passed (0 finding(s))"));
    assert!(text.contains("vm=ready"));
    assert!(text.contains("native-x64=ready"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verify_reports_findings_and_fails_on_narrowing_cast() {
    let dir = temp_dir("cast");
    let source = dir.join("cast.bplus");
    std::fs::write(
        &source,
        "fn main() {\n\
         let x: i64 = read_i64()\n\
         let y: i8 = x as i8\n\
         print_i64(y as i64)\n\
         }\n",
    )
    .expect("write source");
    let output = bpc()
        .arg("verify")
        .arg(&source)
        .output()
        .expect("run bpc verify");
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("V1-CAST-LOSS"), "missing finding:\n{text}");
    assert!(text.contains("axis 1 ["));
    assert!(text.contains("]: FAIL"));
    assert!(text.contains("result: failed (1 finding(s))"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verify_rejects_missing_file_and_help_lists_command() {
    let dir = temp_dir("missing");
    let missing = dir.join("absent.bplus");
    let output = bpc()
        .arg("verify")
        .arg(&missing)
        .output()
        .expect("run bpc verify");
    assert_eq!(output.status.code(), Some(1));
    let help = bpc().arg("help").output().expect("run bpc help");
    assert!(help.status.success(), "{help:?}");
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("bpc verify <file>"));
    let _ = std::fs::remove_dir_all(&dir);
}
