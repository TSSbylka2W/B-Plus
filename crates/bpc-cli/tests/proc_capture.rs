use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let dir = root.join(format!("bpc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn std_proc_path() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root");
    root.join("std")
        .join("proc.bplus")
        .to_string_lossy()
        .replace('\\', "/")
}

fn normalize(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn process_source() -> String {
    let import = std_proc_path();
    let (ok_prog, ok_args, bad_prog, bad_args, mix_prog, mix_args, slow_prog, slow_args) =
        if cfg!(windows) {
            (
                "cmd",
                "/c echo hello",
                "cmd",
                "/c exit 7",
                "cmd",
                "/c echo out & echo err 1>&2",
                "cmd",
                "/c ping -n 6 127.0.0.1 > nul",
            )
        } else {
            (
                "echo hello",
                "",
                "exit 7",
                "",
                "echo out; echo err 1>&2",
                "",
                "sleep 6",
                "",
            )
        };
    let missing = if cfg!(windows) {
        "    let missing: ProcResult = exec_capture(cap: cap_proc(), program: PROC_TEST_MISSING_PROGRAM, args: PROC_TEST_EMPTY_ARGUMENT, timeout_ms: 5000)\n    print_i64(missing.exit_code)\n    print_bool(missing.timed_out)\n"
    } else {
        ""
    };
    format!(
        "import \"{import}\"\nconst PROC_TEST_EMPTY_ARGUMENT: string = \"\"\nconst PROC_TEST_MISSING_PROGRAM: string = \"bpc_missing_program_xyz_12345\"\nconst PROC_TEST_OK_PROGRAM: string = \"{ok_prog}\"\nconst PROC_TEST_OK_ARGS: string = \"{ok_args}\"\nconst PROC_TEST_BAD_PROGRAM: string = \"{bad_prog}\"\nconst PROC_TEST_BAD_ARGS: string = \"{bad_args}\"\nconst PROC_TEST_MIX_PROGRAM: string = \"{mix_prog}\"\nconst PROC_TEST_MIX_ARGS: string = \"{mix_args}\"\nconst PROC_TEST_SLOW_PROGRAM: string = \"{slow_prog}\"\nconst PROC_TEST_SLOW_ARGS: string = \"{slow_args}\"\nfn main() {{\n    let ok: ProcResult = exec_capture(cap: cap_proc(), program: PROC_TEST_OK_PROGRAM, args: PROC_TEST_OK_ARGS, timeout_ms: 5000)\n    print_i64(ok.exit_code)\n    print_bool(ok.timed_out)\n    print(ok.output)\n    let bad: ProcResult = exec_capture(cap: cap_proc(), program: PROC_TEST_BAD_PROGRAM, args: PROC_TEST_BAD_ARGS, timeout_ms: 5000)\n    print_i64(bad.exit_code)\n    print_bool(bad.timed_out)\n    let mixed: ProcResult = exec_capture(cap: cap_proc(), program: PROC_TEST_MIX_PROGRAM, args: PROC_TEST_MIX_ARGS, timeout_ms: 5000)\n    print_i64(mixed.exit_code)\n    print_bool(mixed.timed_out)\n    print(mixed.output)\n    let slow: ProcResult = exec_capture(cap: cap_proc(), program: PROC_TEST_SLOW_PROGRAM, args: PROC_TEST_SLOW_ARGS, timeout_ms: 500)\n    print_i64(slow.exit_code)\n    print_bool(slow.timed_out)\n{missing}}}\n"
    )
}

fn strict_run(path: &Path) -> std::process::Output {
    bpc()
        .args(["strict"])
        .arg(path)
        .output()
        .expect("run bpc strict")
}

#[test]
fn strict_accepts_std_proc_and_rejects_missing_or_leaked_capability() {
    let dir = temp_dir("proc-strict");
    let accepted = dir.join("accepted.bplus");
    std::fs::write(&accepted, process_source()).expect("write accepted source");
    let ok = strict_run(&accepted);
    assert!(
        ok.status.success(),
        "strict should accept std/proc usage: {}",
        String::from_utf8_lossy(&ok.stderr)
    );

    let missing = dir.join("missing.bplus");
    std::fs::write(
        &missing,
        "const MISSING_PROCESS: string = \"cmd\"\nconst MISSING_EMPTY: string = \"\"\nfn launch() { let result: string = proc_exec_capture(cap: MISSING_PROCESS, program: MISSING_PROCESS, args: MISSING_EMPTY, timeout_ms: 100) print(result) }\nfn main() { }\n",
    )
    .expect("write missing source");
    let rejected = strict_run(&missing);
    assert!(
        !rejected.status.success(),
        "strict should reject missing capability"
    );
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    assert!(stderr.contains("E0430"), "expected E0430, got: {stderr}");

    let leaked = dir.join("leaked.bplus");
    std::fs::write(
        &leaked,
        "fn leak() -> Proc { return cap_proc() }\nfn main() { }\n",
    )
    .expect("write leaked source");
    let rejected = strict_run(&leaked);
    assert!(
        !rejected.status.success(),
        "strict should reject leaked Proc"
    );
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    assert!(stderr.contains("E0431"), "expected E0431, got: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vm_and_native_capture_processes() {
    let dir = temp_dir("proc-capture");
    let source_path = dir.join("case.bplus");
    std::fs::write(&source_path, process_source()).expect("write source");

    let vm_run = bpc()
        .arg("run")
        .arg(&source_path)
        .args(["--backend", "vm"])
        .output()
        .expect("run vm backend");
    assert!(
        vm_run.status.success(),
        "vm run failed: {}",
        String::from_utf8_lossy(&vm_run.stderr)
    );
    let vm = normalize(&vm_run.stdout);

    let exe = dir.join(format!("proc_case{}", std::env::consts::EXE_SUFFIX));
    let build = bpc()
        .args(["build"])
        .arg(&source_path)
        .args(["--backend", "native", "-o"])
        .arg(&exe)
        .output()
        .expect("build native backend");
    assert!(
        build.status.success(),
        "native build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let started = Instant::now();
    let native_run = Command::new(&exe).output().expect("run native image");
    let elapsed = started.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        native_run.status.success(),
        "native run failed: {}",
        String::from_utf8_lossy(&native_run.stderr)
    );
    let native = normalize(&native_run.stdout);

    let mut vm_lines: Vec<&str> = vm.lines().collect();
    let mut native_lines: Vec<&str> = native.lines().collect();
    vm_lines.sort_unstable();
    native_lines.sort_unstable();
    assert_eq!(native_lines, vm_lines, "VM/native process output mismatch");
    for (label, output) in [("vm", &vm), ("native", &native)] {
        assert!(
            output.starts_with("0\nfalse\n"),
            "unexpected {label} success prefix: {output:?}"
        );
        assert!(
            output.contains("hello"),
            "missing {label} captured stdout: {output:?}"
        );
        assert!(
            output.contains("7\nfalse\n"),
            "missing {label} nonzero exit: {output:?}"
        );
        assert!(
            output.contains("out") && output.contains("err"),
            "missing {label} combined stdout/stderr: {output:?}"
        );
        assert!(
            output.contains("-1\ntrue\n"),
            "missing {label} timeout result: {output:?}"
        );
        if cfg!(windows) {
            assert!(
                output.ends_with("-1\nfalse\n"),
                "missing {label} spawn failure: {output:?}"
            );
        }
    }
    assert!(
        elapsed < Duration::from_secs(6),
        "native timeout took too long: {elapsed:?}"
    );
}
