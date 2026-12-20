use std::process::Command;

const SOURCE: &str = "fn pick(x: i64) -> i64 {\n\
    var y: i64 = 0\n\
    if x > 0 { y = x + 1 } else { y = x - 1 }\n\
    return y\n\
    }\n\
    fn main() {\n\
    print_i64(pick(1))\n\
    print_i64(pick(-1))\n\
    print_i64(pick(0))\n\
    }\n";

#[test]
fn inlined_select_keeps_remapped_operands() {
    let dir = std::env::temp_dir().join(format!("bpc-select-inline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("select_inline.bplus");
    std::fs::write(&path, SOURCE).expect("write source");
    let output = Command::new(env!("CARGO_BIN_EXE_bpc"))
        .arg("run")
        .arg(&path)
        .output()
        .expect("run native");
    assert!(
        output.status.success(),
        "native failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert_eq!(text, "2\n-2\n-1\n");
    let _ = std::fs::remove_dir_all(&dir);
}
