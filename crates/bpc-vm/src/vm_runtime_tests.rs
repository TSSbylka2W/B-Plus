use crate::vm_test_support::{normalize, run};

fn proc_source(program: &str, args: &str, timeout_ms: i64) -> String {
    format!(
        "fn main() {{\n let r: string = proc_exec_capture(cap_proc(), \"{program}\", \"{args}\", {timeout_ms})\n print(r)\n}}\n"
    )
}

fn proc_case(program: &str, args: &str, timeout_ms: i64) -> String {
    let source = proc_source(program, args, timeout_ms);
    normalize(&run(&source))
}

#[test]
fn proc_capture_returns_exit_code_and_stdout_stderr() {
    if cfg!(windows) {
        let ok = proc_case("cmd", "/c echo hello", 5000);
        assert!(ok.starts_with("0\n0\n"), "unexpected envelope: {ok:?}");
        assert!(ok.contains("hello"), "missing stdout: {ok:?}");
        let bad = proc_case("cmd", "/c exit 7", 5000);
        assert!(bad.starts_with("7\n0\n"), "unexpected exit: {bad:?}");
        let mixed = proc_case("cmd", "/c echo out & echo err 1>&2", 5000);
        assert!(mixed.starts_with("0\n0\n"), "unexpected mix: {mixed:?}");
        assert!(
            mixed.contains("out") && mixed.contains("err"),
            "missing combined output: {mixed:?}"
        );
    } else {
        let ok = proc_case("echo hello", "", 5000);
        assert!(ok.starts_with("0\n0\n"), "unexpected envelope: {ok:?}");
        assert!(ok.contains("hello"), "missing stdout: {ok:?}");
        let bad = proc_case("exit 7", "", 5000);
        assert!(bad.starts_with("7\n0\n"), "unexpected exit: {bad:?}");
        let mixed = proc_case("echo out; echo err 1>&2", "", 5000);
        assert!(mixed.starts_with("0\n0\n"), "unexpected mix: {mixed:?}");
        assert!(
            mixed.contains("out") && mixed.contains("err"),
            "missing combined output: {mixed:?}"
        );
    }
}

#[test]
fn proc_capture_enforces_timeout() {
    let started = std::time::Instant::now();
    let out = if cfg!(windows) {
        proc_case("cmd", "/c ping -n 6 127.0.0.1 > nul", 500)
    } else {
        proc_case("sleep 6", "", 500)
    };
    assert!(out.starts_with("-1\n1\n"), "unexpected timeout: {out:?}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(4),
        "timeout took too long: {:?}",
        started.elapsed()
    );
}

#[cfg(windows)]
#[test]
fn proc_capture_reports_spawn_failure() {
    let out = proc_case("bpc_missing_program_xyz_12345", "", 5000);
    assert!(
        out.starts_with("-1\n0\n"),
        "unexpected spawn failure: {out:?}"
    );
}

#[test]
fn evaluates_file_directory_builtins() {
    let base = format!("bpc_vm_dirs_{}", std::process::id());
    let files = format!("{base}/files");
    let empty = format!("{base}/empty");
    let nested = format!("{base}/nested/deep");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&files).expect("create files dir");
    std::fs::create_dir_all(&empty).expect("create empty dir");
    std::fs::create_dir_all(format!("{files}/sub")).expect("create subdir");
    std::fs::write(format!("{files}/b.txt"), "b").expect("write b");
    std::fs::write(format!("{files}/a.txt"), "a").expect("write a");
    std::fs::write(format!("{files}/.hidden"), "h").expect("write hidden");
    let source = format!(
        "fn main() {{\n print(file_list(\"{files}\"))\n print_i64(strlen(file_list(\"{empty}\")))\n print_i64(strlen(file_list(\"{base}/missing\")))\n print_i64(strlen(file_list(\"{files}/a.txt\")))\n print_i64(file_make_dir(\"{nested}\"))\n print_i64(file_make_dir(\"{nested}\"))\n print_i64(file_make_dir(\"\"))\n}}\n"
    );
    let output = run(&source);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(output, ".hidden\na.txt\nb.txt\n0\n0\n0\n0\n0\n-1\n");
}

#[test]
fn evaluates_threads_and_collects_results() {
    let source = "fn square(x: i64) -> i64 {\n return x * x\n}\nfn main() {\n let first: i64 = thread_spawn(square, 3)\n let second: i64 = thread_spawn(square, 4)\n print_i64(thread_join(first) + thread_join(second))\n print_i64(thread_join(first))\n print_i64(thread_spawn(9999, 1))\n print_i64(thread_join(0))\n}\n";
    assert_eq!(run(source), "25\n0\n0\n0\n");
}

#[test]
fn evaluates_io_uring_lifecycle_and_completions() {
    let source = "fn main() {\n print_bool(io_uring_create(0) < 0)\n print_bool(io_uring_create(32769) < 0)\n let ring: i64 = io_uring_create(64)\n print_bool(ring > 0)\n let buf: i64 = mem_alloc(16)\n print_i64(io_uring_wait(ring, 100))\n print_i64(io_uring_wait(ring, -1))\n print_i64(io_uring_recv(ring, 999, buf, 4))\n print_i64(io_uring_wait(ring, 100))\n print_i64(io_uring_wait(ring, 100))\n print_i64(io_uring_send(ring, -1, buf, 4))\n print_i64(io_uring_recv(ring, 999, buf, -1))\n print_i64(io_uring_close(ring))\n print_i64(io_uring_close(ring))\n print_i64(io_uring_wait(ring, 100))\n}\n";
    assert_eq!(
        run(source),
        "true\ntrue\ntrue\n0\n-1\n0\n1\n0\n-1\n-1\n0\n-1\n-1\n"
    );
}

#[test]
fn evaluates_io_uring_over_loopback_sockets() {
    let source = "fn main() {\n let listener: i64 = net_tcp_listen(0)\n let port: i64 = net_local_port(listener)\n let client: i64 = net_tcp_connect(port)\n let server: i64 = net_tcp_accept(listener)\n let ring: i64 = io_uring_create(8)\n let out: i64 = mem_alloc(4)\n let data: i64 = mem_alloc(4)\n mem_set(out, 65, 4)\n mem_set(data, 0, 4)\n print_i64(io_uring_send(ring, client, out, 4))\n print_i64(io_uring_recv(ring, server, data, 4))\n print_i64(io_uring_wait(ring, 1000))\n print_i64(io_uring_wait(ring, 1000))\n print_i64(mem_read_u8(data, 3))\n print_i64(io_uring_wait(ring, 1000))\n print_i64(io_uring_close(ring))\n}\n";
    assert_eq!(run(source), "0\n0\n1\n1\n65\n0\n0\n");
}

#[test]
fn mutex_rank_and_futex_results_are_stable() {
    let source = "fn main() {\n let word: i64 = mem_alloc(8)\n if word == 0 { return }\n mutex_rank(0, 3)\n atomic_store(word, 7)\n print_i64(futex_wait(word, 8, 10))\n print_i64(futex_wait(word, 7, 10))\n print_i64(futex_wait(word, 7, 0))\n print_i64(futex_wait(0, 0, 0))\n print_i64(futex_wake(word, 1))\n print_i64(futex_wake(word, -1))\n print_i64(futex_wake(0, 1))\n mem_free(word)\n}\n";
    assert_eq!(run(source), "1\n-1\n-1\n-2\n0\n0\n-2\n");
}

#[test]
fn futex_wait_infinite_timeout_is_rejected_by_vm() {
    let source = "fn main() {\n let word: i64 = mem_alloc(8)\n if word == 0 { return }\n atomic_store(word, 4)\n print_i64(futex_wait(word, 4, -1))\n mem_free(word)\n}\n";
    let mir = crate::vm_test_support::lower_source(source, "test.bplus");
    assert!(crate::run_program(&mir).is_err());
}
