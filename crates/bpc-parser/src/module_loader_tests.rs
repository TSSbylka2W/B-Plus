use crate::ast::{ExprKind, ItemKind, Program, StmtKind};
use crate::load_program;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let serial = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("bpc-import-{}-{name}-{serial}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_file(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(&path, content).expect("write fixture");
}

fn function_names(program: &Program) -> Vec<String> {
    program
        .items()
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) => Some(function.name.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn loads_nested_relative_imports_and_skips_cycles() {
    let dir = temp_dir("nested");
    write_file(
        &dir,
        "sub/math.bplus",
        "import \"../lib.bplus\"\nfn double(x: i64) -> i64 { return x + x }\n",
    );
    write_file(
        &dir,
        "lib.bplus",
        "import \"sub/math.bplus\"\nfn add(a: i64, b: i64) -> i64 { return double(a) + b }\n",
    );
    let root_source = "import \"lib.bplus\"\nimport \"sub/math.bplus\"\nimport \"lib.bplus\"\nfn main() { print_i64(add(1, 2)) }\n";
    let root_path = dir.join("main.bplus");
    let program = load_program(root_source, &root_path.to_string_lossy()).expect("load program");
    assert_eq!(function_names(&program), vec!["double", "add", "main"]);
    assert!(
        !program
            .items()
            .iter()
            .any(|item| matches!(item.kind, ItemKind::Import(_)))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shifts_imported_item_spans_into_disjoint_ranges() {
    let dir = temp_dir("spans");
    let imported = "struct P { x: i64, y: i64 }\nfn make() -> P { return P { x: 1, y: 2 }; }\n";
    write_file(&dir, "lib.bplus", imported);
    let root_source = "import \"lib.bplus\"\nfn main() { let p: P = make(); print_i64(p.x); }\n";
    let root_path = dir.join("main.bplus");
    let program = load_program(root_source, &root_path.to_string_lossy()).expect("load program");
    let root_len = u32::try_from(root_source.len()).expect("root length");
    let spans: Vec<_> = program.items().iter().map(|item| item.span).collect();
    assert_eq!(spans.len(), 3);
    assert!(spans[0].start() >= root_len);
    assert!(spans[1].start() > spans[0].end());
    assert!(spans[2].end() <= root_len);
    let unique: BTreeSet<_> = spans
        .iter()
        .map(|span| (span.start(), span.end()))
        .collect();
    assert_eq!(unique.len(), spans.len());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_import_reports_e0104_with_location() {
    let dir = temp_dir("missing");
    let root_source = "import \"missing.bplus\"\nfn main() {}\n";
    let root_path = dir.join("main.bplus");
    let root_text = root_path.to_string_lossy().into_owned();
    let diagnostics = load_program(root_source, &root_text).expect_err("import must fail");
    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.id(), "E0104");
    assert_eq!(
        diagnostic.message(),
        "cannot resolve import 'missing.bplus'"
    );
    assert_eq!(diagnostic.file(), Some(root_text.as_str()));
    assert!(diagnostic.span().is_some());
    assert!(diagnostic.help().is_some());
    let _ = fs::remove_dir_all(&dir);
}

fn function_debug(program: &Program, name: &str) -> String {
    let function = program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name == name => Some(function),
            _ => None,
        })
        .expect("function present");
    format!("{:?}", function.body)
}

#[test]
fn desugars_try_in_result_and_option_functions() {
    let source = "fn add(a: i64, b: i64) -> Result<i64, i64> { return Result::<i64, i64>.Ok(a + b) }\n\
fn compute(a: i64, b: i64) -> Result<i64, i64> {\n\
    let x: i64 = add(a, b)?\n\
    let y: i64 = add(x, b)?\n\
    return Result::<i64, i64>.Ok(y)\n\
}\n\
fn maybe(x: i64) -> Option<i64> {\n\
    if x < 0 { return Option::<i64>.None }\n\
    return Option::<i64>.Some(x)\n\
}\n\
fn opt(x: i64) -> Option<i64> {\n\
    let a: i64 = maybe(x)?\n\
    return Option::<i64>.Some(a)\n\
}\n\
fn wrap<T>(x: T) -> Option<T> {\n\
    let y: T = Option::<T>.Some(x)?\n\
    return Option::<T>.Some(y)\n\
}\n\
fn caller(x: i64) -> Option<i64> {\n\
    return wrap::<i64>(x)\n\
}\n";
    let program = load_program(source, "try_test.bplus").expect("load program");
    let compute = function_debug(&program, "compute");
    assert!(!compute.contains("Try("));
    assert!(compute.contains("Result__i64_i64"));
    assert!(compute.contains("__bpc_try_ok_"));
    assert!(compute.contains("__bpc_try_err_"));
    assert!(compute.contains("Err"));
    let opt = function_debug(&program, "opt");
    assert!(!opt.contains("Try("));
    assert!(opt.contains("Option__i64"));
    assert!(opt.contains("Some"));
    assert!(opt.contains("None"));
    let wrap = function_debug(&program, "wrap__i64");
    assert!(!wrap.contains("Try("));
    assert!(wrap.contains("Option__i64"));
    assert!(wrap.contains("__bpc_try_ok_"));
}

#[test]
fn leaves_try_in_non_result_option_function() {
    let source = "fn main() {\n    let x: i64 = 1?\n    print_i64(x)\n}\n";
    let program = load_program(source, "try_plain.bplus").expect("load program");
    assert!(function_debug(&program, "main").contains("Try("));
}

#[test]
fn try_early_return_releases_allocated_memory() {
    let source = "fn fail(flag: bool) -> Result<i64, i64> {\n\
        if flag { return Result::<i64, i64>.Err(5) }\n\
        return Result::<i64, i64>.Ok(1)\n\
    }\n\
    fn work(flag: bool) -> Result<i64, i64> {\n\
        let p: i64 = mem_alloc(8)\n\
        let v: i64 = fail(flag)?\n\
        return Result::<i64, i64>.Ok(v)\n\
    }\n";
    let program = load_program(source, "try_raii.bplus").expect("load program");
    let work = program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name == "work" => Some(function),
            _ => None,
        })
        .expect("work function");
    let Some(statement) = work.body.statements.get(1) else {
        panic!("missing try result binding");
    };
    let StmtKind::Let(binding) = &statement.kind else {
        panic!("expected let binding");
    };
    let Some(init) = &binding.init else {
        panic!("missing binding initializer");
    };
    let ExprKind::Match { arms, .. } = &init.kind else {
        panic!("expected desugared match");
    };
    let Some(err_arm) = arms.get(1) else {
        panic!("missing error arm");
    };
    let ExprKind::Block(body) = &err_arm.body.kind else {
        panic!("expected cleanup block in error arm");
    };
    let debug = format!("{body:?}");
    assert!(debug.contains("mem_free"), "cleanup not inserted: {debug}");
    assert!(debug.contains("Return"), "error return missing: {debug}");
}

#[test]
fn manual_secret_wipe_suppresses_raii_cleanup() {
    let source = "fn main() {\n\
        let p: i64 = mem_alloc(8)\n\
        if p == 0 { return }\n\
        mem_free_secret(p, 8)\n\
    }";
    let program = load_program(source, "test.bplus").expect("load program");
    let main = program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name == "main" => Some(function),
            _ => None,
        })
        .expect("main function");
    assert_eq!(main.body.statements.len(), 3);
}

#[test]
fn monomorphized_instances_get_disjoint_spans() {
    let source = "struct Pair { a: i64, b: i64 }\n\
        fn first<T>(x: T) -> T { return x }\n\
        fn main() {\n\
            let p: Pair = first::<Pair>(Pair { a: 1, b: 2 });\n\
            print_i64(first::<i64>(p.a));\n\
        }\n";
    let program = load_program(source, "test.bplus").expect("load program");
    let root_len = u32::try_from(source.len()).expect("source length");
    let mut generated = 0_usize;
    let mut spans = BTreeSet::new();
    for item in program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        if function.name == "first__Pair" || function.name == "first__i64" {
            generated += 1;
            assert!(spans.insert(item.span.start()));
            assert!(function.body.span.start() >= root_len);
        }
    }
    assert_eq!(generated, 2);
}

#[test]
fn const_generics_monomorphize_array_lengths() {
    let source = "struct Buf<const N: i64> { data: [N]i64 }\n\
        fn count<const N: i64>() -> i64 { return N }\n\
        fn main() {\n\
            let b: Buf<3> = Buf::<3> { data: [1, 2, 3] };\n\
            print_i64(count::<5>() + b.data[0]);\n\
        }\n";
    let program = load_program(source, "test.bplus").expect("load program");
    let mut found_buf = false;
    let mut found_count = false;
    for item in program.items() {
        match &item.kind {
            ItemKind::Struct(item_struct) if item_struct.name == "Buf__3" => {
                assert_eq!(item_struct.const_params.len(), 0);
                assert_eq!(item_struct.fields[0].ty.render(), "[3]i64");
                found_buf = true;
            }
            ItemKind::Function(function) if function.name == "count__5" => {
                assert_eq!(function.const_params.len(), 0);
                let debug = format!("{:?}", function.body);
                assert!(debug.contains("Int(\"5\")"), "expected literal 5: {debug}");
                found_count = true;
            }
            _ => {}
        }
    }
    assert!(found_buf && found_count);
}
