use crate::ast::{ItemKind, Program};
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
        "sub/math.b+",
        "import \"../lib.b+\"\nfn double(x: i64) -> i64 { return x + x }\n",
    );
    write_file(
        &dir,
        "lib.b+",
        "import \"sub/math.b+\"\nfn add(a: i64, b: i64) -> i64 { return double(a) + b }\n",
    );
    let root_source = "import \"lib.b+\"\nimport \"sub/math.b+\"\nimport \"lib.b+\"\nfn main() { print_i64(add(1, 2)) }\n";
    let root_path = dir.join("main.b+");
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
    write_file(&dir, "lib.b+", imported);
    let root_source = "import \"lib.b+\"\nfn main() { let p: P = make(); print_i64(p.x); }\n";
    let root_path = dir.join("main.b+");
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
    let root_source = "import \"missing.b+\"\nfn main() {}\n";
    let root_path = dir.join("main.b+");
    let root_text = root_path.to_string_lossy().into_owned();
    let diagnostics = load_program(root_source, &root_text).expect_err("import must fail");
    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.id(), "E0104");
    assert_eq!(diagnostic.message(), "cannot resolve import 'missing.b+'");
    assert_eq!(diagnostic.file(), Some(root_text.as_str()));
    assert!(diagnostic.span().is_some());
    assert!(diagnostic.help().is_some());
    let _ = fs::remove_dir_all(&dir);
}
