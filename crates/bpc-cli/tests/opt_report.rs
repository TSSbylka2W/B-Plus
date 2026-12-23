use std::process::Command;

const SOURCE: &str = "fn bump(x: i64) -> i64 { return x * 2 + 1 }\n\
fn main() {\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < 8 {\n\
        total += bump(i)\n\
        i += 1\n\
    }\n\
    print_i64(total)\n\
}\n";

#[test]
fn opt_report_streams_pass_counters_and_skip_reasons() {
    let dir = std::env::temp_dir().join(format!("bpc-opt-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("report.bplus");
    std::fs::write(&path, SOURCE).expect("write source");
    let path_text = path.to_string_lossy().into_owned();
    let output = Command::new(env!("CARGO_BIN_EXE_bpc"))
        .arg("run")
        .arg(&path_text)
        .arg("--opt-report")
        .output()
        .expect("run bpc");
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert!(text.starts_with("opt-report\n"), "{text}");
    assert!(text.contains("pass inline: runs="), "{text}");
    assert!(text.contains("pass vectorize: runs="), "{text}");
    assert!(text.contains("pass if_convert: runs="), "{text}");
    assert!(text.contains("pass egraph: runs="), "{text}");
    assert!(text.contains("  skip 1. "), "{text}");
    assert!(text.trim_end().ends_with("64"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
