use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn lower_source(source: &str, file: &str) -> bpc_mir::MirProgram {
    let parsed = match load_program(source, file) {
        Ok(program) => program,
        Err(diagnostics) => panic!("parse failed: {diagnostics:?}"),
    };
    let resolution = match resolve_program(&parsed, file) {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&parsed, &resolution, file) {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    let hir = match bpc_hir::lower_program(&parsed, &resolution, &checked, file) {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    };
    let bir = match bpc_bir::lower_program(&hir, file) {
        Ok(bir) => bir,
        Err(error) => panic!("bir failed: {:?}", error.diagnostics()),
    };
    let mir = match bpc_mir::lower_program(&hir, &bir, file) {
        Ok(mir) => mir,
        Err(error) => panic!("mir failed: {:?}", error.diagnostics()),
    };
    if let Err(error) = bpc_mir::verify_program(&mir, file) {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    mir
}

fn run(source: &str) -> String {
    let mir = lower_source(source, "test.bplus");
    match crate::run_program(&mir) {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(error) => panic!("vm failed: {error}"),
    }
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn run_with_input(source: &str, input: &[u8]) -> String {
    let mir = lower_source(source, "test.bplus");
    match crate::run_program_with_input(&mir, input) {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(error) => panic!("vm failed: {error}"),
    }
}

#[test]
fn evaluates_raw_pointers() {
    let source = "struct Pair {\n a: i64,\n b: i64,\n}\nfn store(p: *i64, v: i64) {\n *p = v\n}\nfn bump(p: *Pair) {\n p.a += 1\n}\nfn main() {\n var x: i64 = 5\n let p: *i64 = (&mut x) as *i64\n store(p, 12)\n print_i64(x)\n let n: *i64 = null\n print_bool(p != null)\n print_bool(n == null)\n print_bool((p as i64) != 0)\n print_i64(sizeof(p))\n var pair = Pair { a: 1, b: 2 }\n let pp: *Pair = (&mut pair) as *Pair\n bump(pp)\n print_i64(pair.a)\n print_i64((*pp).b)\n let bad: *i32 = 7 as *i32\n print_bool(bad == null)\n}\n";
    assert_eq!(run(source), "12\ntrue\ntrue\ntrue\n8\n2\n2\nfalse\n");
}

#[test]
fn evaluates_read_i64_from_input() {
    let source = "fn main() {\n print_i64(read_i64())\n print_i64(read_i64())\n print_i64(read_i64())\n print_i64(read_i64())\n print_i64(read_i64())\n print_i64(read_i64())\n}\n";
    let output = run_with_input(source, b"1234\n-56\n12abc\n\nxyz\n789");
    assert_eq!(output, "1234\n-56\n12\n0\n0\n789\n");
}

#[test]
fn evaluates_stdin_events() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plan/stdin_events.bplus");
    let Ok(source) = std::fs::read_to_string(path) else {
        return;
    };
    let output = run_with_input(&source, b"open\nclose\nopen\n");
    assert_eq!(
        output,
        "idle\nopening\nopened\nclosing\nidle\nopening\nopened\n"
    );
}

#[test]
fn evaluates_arithmetic_and_calls() {
    let output = run(
        "fn add(a: i64, b: i64) -> i64 { return a + b }\nfn main() { print_i64(add(2, 3)) print_i64(7 / 2) print_i64(7 % 2) }",
    );
    assert_eq!(output, "5\n3\n1\n");
}

#[test]
fn reports_out_of_bounds_index() {
    let mir = lower_source(
        "fn main() { var xs: [3]i64 = [1, 2, 3] let i: i64 = 3 print_i64(xs[i]) }",
        "test.bplus",
    );
    let error = match crate::run_program(&mir) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("index out of bounds"), "{error}");
}

#[test]
fn reports_out_of_bounds_slice_index() {
    let mir = lower_source(
        "fn main() {\n var xs: [3]i64 = [1, 2, 3]\n var s: []i64 = xs\n let i: i64 = 3\n print_i64(s[i])\n}",
        "test.bplus",
    );
    let error = match crate::run_program(&mir) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("index out of bounds"), "{error}");
}

#[test]
fn evaluates_slices_and_len() {
    let output = run(
        "fn first(s: []i64) -> i64 { return s[0] }\nfn main() {\n var xs: [3]i64 = [4, 5, 6]\n var s: []i64 = xs\n s[1] = 9\n print_i64(len(xs))\n print_i64(len(s))\n print_i64(first(s))\n print_i64(xs[1])\n}",
    );
    assert_eq!(output, "3\n3\n4\n9\n");
}

#[test]
fn evaluates_loops_and_branches() {
    let output = run(
        "fn main() {\n var total: i64 = 0\n for i in 0..5 { if i == 3 { continue } total += i }\n var j: i64 = 0\n while j < 3 { total += j j += 1 }\n print_i64(total)\n}",
    );
    assert_eq!(output, "10\n");
}

#[test]
fn evaluates_structs_arrays_and_casts() {
    let output = run(
        "struct Point { x: i64 y: i64 }\nfn make(x: i64) -> Point { var p = Point { y: 2, x: x } p.x = 5 return p }\nfn main() {\n let p = make(1)\n let arr = [1, 2, 3]\n let mut total = arr[1] + 1\n total += p.y\n print_i64(total)\n print_i64(arr[0])\n}",
    );
    assert_eq!(output, "5\n1\n");
}

#[test]
fn evaluates_enums_and_match() {
    let output = run(
        "enum Color { Red, Green, Blue }\nfn score(c: Color) -> i64 { match c { Color.Red => { return 10 } Color.Green => { return 20 } Color.Blue => { return 30 } } }\nfn main() { print_i64(score(Color.Red)) print_i64(score(Color.Blue)) }",
    );
    assert_eq!(output, "10\n30\n");
}

#[test]
fn evaluates_plan_state_machine() {
    let source = "state Locked {\n on open -> Opened\n entry { print(\"locked\") }\n exit { print(\"unlock\") }\n}\nstate Opened {\n on close -> Locked\n entry { print(\"opened\") }\n exit { print(\"closing\") }\n}\nfire open\nfire close\n";
    assert_eq!(run(source), "locked\nunlock\nopened\nclosing\nlocked\n");
}

#[test]
fn evaluates_always_transitions_and_guards() {
    let source = "state Boot {\n var attempts = 0\n entry { print(\"boot\") }\n always [attempts < 2] -> Retry { attempts += 1 print(\"retry\") print_i64(attempts) }\n on go -> Ready\n}\nstate Retry {\n entry { print(\"retry state\") }\n always -> Boot\n}\nstate Ready {\n entry { print(\"ready\") }\n always -> Stable\n}\nstate Stable {\n entry { print(\"stable\") }\n}\nfire go\n";
    let expected =
        "boot\nretry\n1\nretry state\nboot\nretry\n2\nretry state\nboot\nready\nstable\n";
    assert_eq!(run(source), expected);
}

#[test]
fn evaluates_every_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    let mut pending: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    pending.sort();
    let mut checked = 0_usize;
    let mut failures = Vec::new();
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            if let Ok(children) = std::fs::read_dir(&path) {
                pending.extend(children.flatten().map(|entry| entry.path()));
            }
            continue;
        }
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("bplus") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(std::ffi::OsStr::to_str) else {
            continue;
        };
        if matches!(stem, "blur" | "ffi" | "threads" | "callbacks" | "atomics") {
            continue;
        }
        let expected_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/e2e/expected")
            .join(format!("{stem}.txt"));
        let Ok(expected) = std::fs::read_to_string(&expected_path) else {
            continue;
        };
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        checked += 1;
        let file = path.to_string_lossy();
        let mir = lower_source(&source, &file);
        let input_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/e2e/input")
            .join(format!("{stem}.txt"));
        let input = std::fs::read(input_path).unwrap_or_default();
        let result = crate::run_program_with_input(&mir, &input);
        if stem == "bounds_fail" {
            match result {
                Err(error) if error.to_string().contains("index out of bounds") => {}
                Ok(_) => failures.push(format!("{}: expected a bounds failure", path.display())),
                Err(error) => failures.push(format!("{}: {error}", path.display())),
            }
            continue;
        }
        match result {
            Ok(output) => {
                let actual = normalize(&String::from_utf8_lossy(&output.stdout));
                let expected = normalize(&expected);
                if actual.trim() != expected.trim() {
                    failures.push(format!(
                        "{}:\n--- expected ---\n{expected}--- actual ---\n{actual}",
                        path.display()
                    ));
                }
            }
            Err(error) => failures.push(format!("{}: {error}", path.display())),
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "vm failures: {failures:#?}");
}

#[test]
fn evaluates_f32_fields_and_fractional_casts() {
    let source = "struct S { r: f32 }\nfn main() { let s = S { r: 1.5 }; print_i64(s.r as i64) print_i64((1.5 as f32) as i64) print_i64((-1.5) as i64) }\n";
    assert_eq!(run(source), "1\n1\n-1\n");
}

#[test]
fn evaluates_stdlib_builtins() {
    let source = "fn main() {\n print_bool(true)\n print_i64(strlen(\"hello\"))\n print_i64(strcmp(\"abc\", \"abd\"))\n print_i64(abs_i64(-42))\n print_i64(min_i64(7, 3))\n print_i64(max_i64(7, 3))\n}\n";
    assert_eq!(run(source), "true\n5\n-1\n42\n3\n7\n");
}

#[test]
fn evaluates_file_io_builtins() {
    let path = "bpc_vm_file_io_test.tmp";
    let out = "bpc_vm_file_io_out.tmp";
    let source = format!(
        "fn main() {{\n let p: string = \"{path}\"\n let q: string = \"{out}\"\n file_remove(p)\n file_remove(q)\n print_bool(file_exists(p))\n print_i64(write_file(p, \"hello\"))\n print_i64(append_file(p, \" world\"))\n print_i64(file_size(p))\n let text: string = read_file(p)\n print_i64(strlen(text))\n print(text)\n var buf: [5]u8\n let fd: i64 = file_open(p, 0)\n print_i64(file_read(fd, &mut buf[0], 5))\n print_i64(file_close(fd))\n let w: i64 = file_open(q, 1)\n print_i64(file_write(w, &mut buf[0], 5))\n print_i64(file_close(w))\n print_i64(file_size(q))\n print_i64(file_remove(p))\n print_i64(file_remove(q))\n print_bool(file_exists(p))\n print_i64(strlen(read_file(p)))\n}}\n"
    );
    let output = run(&source);
    assert_eq!(
        output,
        "false\n5\n6\n11\n11\nhello world\n5\n0\n5\n0\n5\n0\n0\nfalse\n0\n"
    );
}

#[test]
fn evaluates_memory_and_string_builtins() {
    let source = "fn main() {\n let base: i64 = mem_alloc(64)\n print_bool(base != 0)\n mem_set(base, 65, 4)\n print_i64(mem_read_u8(base, 0))\n mem_write_u8(base, 10, 66)\n mem_write_i64(base, 16, 123456789)\n let other: i64 = mem_alloc(8)\n mem_copy(other, base, 24)\n print_i64(mem_read_u8(other, 10))\n print_i64(mem_read_i64(other, 16))\n print_i64(mem_free(other))\n let joined: string = str_concat(\"hello\", \" world\")\n print(joined)\n print_i64(strlen(joined))\n print_i64(strcmp(joined, \"hello world\"))\n print(i64_to_string(0))\n print(i64_to_string(-12345))\n print_i64(strcmp(str_concat(i64_to_string(-7), \"!\"), \"-7!\"))\n print_i64(mem_read_u8(base, -1))\n print_i64(mem_copy(other, base, -1))\n print_i64(mem_alloc(0))\n}\n";
    let output = run(source);
    assert_eq!(
        output,
        "true\n65\n66\n123456789\n0\nhello world\n11\n0\n0\n-12345\n0\n-1\n-1\n0\n"
    );
}

#[test]
fn secret_wipe_zeroes_bytes_before_release() {
    let source = "fn main() {\n let p: i64 = mem_alloc(8)\n let s: i64 = mem_set(p, 65, 8)\n let before: i64 = mem_read_u8(p, 0)\n let r: i64 = mem_free_secret(p, 8)\n let after: i64 = mem_read_u8(p, 0)\n let last: i64 = mem_read_u8(p, 7)\n let bad: i64 = mem_free_secret(p, -1)\n print_i64(before)\n print_i64(r)\n print_i64(after)\n print_i64(last)\n print_i64(bad)\n}\n";
    assert_eq!(run(source), "65\n0\n0\n0\n-1\n");
}

#[test]
fn compares_secret_buffers_without_branches() {
    let source = "fn main() {\n let a: i64 = mem_alloc(8)\n let b: i64 = mem_alloc(8)\n mem_set(a, 65, 8)\n mem_set(b, 65, 8)\n mem_mark_secret(a)\n mem_mark_secret(b)\n print_bool(mem_const_eq(a, b, 8))\n mem_write_u8(b, 3, 66)\n print_bool(mem_const_eq(a, b, 8))\n print_bool(mem_const_eq(a, a, 0))\n print_bool(mem_const_eq(a, b, -1))\n mem_free_secret(a, 8)\n mem_free_secret(b, 8)\n}\n";
    assert_eq!(run(source), "true\nfalse\ntrue\nfalse\n");
}

#[test]
fn evaluates_sizeof_and_alignof() {
    let source = "struct Pair {\n a: i64,\n b: i32,\n}\nfn main() {\n var x: i64 = 0\n print_i64(sizeof(i8))\n print_i64(sizeof(Pair))\n print_i64(sizeof([3]i32))\n print_i64(sizeof(x))\n print_i64(sizeof(&x))\n print_i64(alignof(Pair))\n print_i64(sizeof(Pair { a: 1, b: 2 }))\n}\n";
    assert_eq!(run(source), "1\n16\n12\n8\n8\n8\n16\n");
}

#[test]
fn evaluates_big_endian_and_packed_structs() {
    let source = "#[repr(C)]\nstruct Header {\n magic: be_u32,\n tag: be_u16,\n len: u16,\n}\n#[packed]\nstruct Packed {\n flag: u8,\n value: be_u32,\n}\nfn main() {\n let h = Header { magic: 0x01020304, tag: 0x0506, len: 3 }\n print_i64(h.magic as i64)\n print_i64(h.tag as i64)\n print_i64(h.len as i64)\n let p = Packed { flag: 7, value: 0x11223344 }\n print_i64(p.flag as i64)\n print_i64(p.value as i64)\n}\n";
    assert_eq!(run(source), "16909060\n1286\n3\n7\n287454020\n");
}
