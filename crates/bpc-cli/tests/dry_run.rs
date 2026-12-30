use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const OVERFLOW_CASES: &[(&str, &str)] = &[
    (
        "add",
        "fn main() {\n    let maximum: i64 = 9223372036854775807\n    print_i64(maximum + 1)\n}\n",
    ),
    (
        "subtract",
        "fn main() {\n    let minimum: i64 = -9223372036854775808\n    print_i64(minimum - 1)\n}\n",
    ),
    (
        "multiply",
        "fn main() {\n    let factor: i64 = 3037000500\n    print_i64(factor * factor)\n}\n",
    ),
    (
        "shift",
        "fn main() {\n    let base: i64[1..2] = 1\n    let amount: i64 = 63\n    print_i64(base << amount)\n}\n",
    ),
    (
        "negate",
        "fn main() {\n    let minimum: i64 = -9223372036854775808\n    print_i64(-minimum)\n}\n",
    ),
    (
        "min_divide",
        "fn main() {\n    let minimum: i64 = -9223372036854775808\n    let divisor: i64 = -1\n    assert(divisor != 0)\n    print_i64(minimum / divisor)\n}\n",
    ),
];

const BOUNDS_SOURCE: &str = "struct Row {\n    cells: [2]i64\n}\n\
fn main() {\n\
    let rows: [2]Row = [Row { cells: [1, 2] }, Row { cells: [3, 4] }]\n\
    let i: i64 = 2\n\
    print_i64(rows[i].cells[0])\n\
}\n";

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("bpc-dry-run-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_source(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(format!("{name}.bplus"));
    fs::write(&path, source).expect("write source");
    path
}

fn dry_run(path: &Path) -> Output {
    bpc()
        .arg("dry-run")
        .arg(path)
        .output()
        .expect("run bpc dry-run")
}

fn assert_ok(output: &Output) {
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim(), "ok");
}

fn assert_finding(output: &Output, label: &str) {
    assert!(!output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(label), "{stdout}");
}

fn divide_source(op: &str) -> String {
    format!(
        "fn main() {{\n    let amount: i64 = 64\n    let shifted: i64 = 1 << amount\n    let zeroed: i64 = shifted - shifted\n    assert(zeroed != 0)\n    print_i64(100 {op} zeroed)\n}}\n"
    )
}

#[test]
fn dry_run_green_prints_ok() {
    let dir = temp_dir("green");
    let path = write_source(&dir, "green", "fn main() {\n    print_i64(40 + 2)\n}\n");
    let output = dry_run(&path);
    assert_ok(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.is_empty(), "{stderr}");
}

#[test]
fn dry_run_reports_divide_and_remainder_by_zero() {
    let dir = temp_dir("divzero");
    for (name, op) in [("divide", "/"), ("remainder", "%")] {
        let path = write_source(&dir, name, &divide_source(op));
        assert_finding(&dry_run(&path), "divide by zero");
    }
}

#[test]
fn dry_run_reports_array_bounds() {
    let dir = temp_dir("bounds");
    let path = write_source(&dir, "bounds", BOUNDS_SOURCE);
    assert_finding(&dry_run(&path), "array bounds");
}

#[test]
fn dry_run_reports_i64_overflow_cases() {
    let dir = temp_dir("overflow");
    for (name, source) in OVERFLOW_CASES {
        let path = write_source(&dir, name, source);
        assert_finding(&dry_run(&path), "i64 overflow");
    }
}

#[test]
fn dry_run_flags_do_not_execute_or_create_files() {
    let dir = temp_dir("flags");
    let source = "fn main() {\n    print(\"RAN\")\n}\n";
    let path = write_source(&dir, "green", source);
    let run = bpc()
        .arg("run")
        .arg(&path)
        .arg("--dry-run")
        .output()
        .expect("run bpc run --dry-run");
    assert_ok(&run);
    let native_output = dir.join(format!("dry-run-out{}", std::env::consts::EXE_SUFFIX));
    let build = bpc()
        .arg("build")
        .arg(&path)
        .arg("--dry-run")
        .arg("-o")
        .arg(&native_output)
        .output()
        .expect("run bpc build --dry-run");
    assert_ok(&build);
    assert!(!native_output.exists());
    let hazard = write_source(
        &dir,
        "overflow",
        "fn main() {\n    let maximum: i64 = 9223372036854775807\n    print_i64(maximum + 1)\n}\n",
    );
    let log = dir.join("diag.log");
    let hazard_build = bpc()
        .arg("build")
        .arg(&hazard)
        .arg("--dry-run")
        .arg("-o")
        .arg(&native_output)
        .env("BPC_DIAG_LOG", &log)
        .output()
        .expect("run bpc build --dry-run hazard");
    assert_finding(&hazard_build, "i64 overflow");
    assert!(!native_output.exists());
    assert!(!log.exists());
    let hazard_run = bpc()
        .arg("run")
        .arg(&hazard)
        .arg("--dry-run")
        .output()
        .expect("run bpc run --dry-run hazard");
    assert_finding(&hazard_run, "i64 overflow");
}
