use crate::formatter::format_source;
use std::path::{Path, PathBuf};

fn format(source: &str) -> String {
    match format_source(source, "test.bplus") {
        Ok(text) => text,
        Err(diagnostics) => panic!("format failed: {diagnostics:?}"),
    }
}

#[test]
fn formats_spacing_braces_and_comments() {
    let source = "fn add(a:i64,b:i64)->i64{return a+b;}// sum\nfn main(){var x=1;x+=add(2,3);print_i64(x)}\n";
    let formatted = format(source);
    let expected = concat!(
        "fn add(a: i64, b: i64) -> i64 {\n",
        "    return a + b;\n",
        "}\n",
        "// sum\n",
        "fn main() {\n",
        "    var x = 1;\n",
        "    x += add(2, 3);\n",
        "    print_i64(x)\n",
        "}\n",
    );
    assert_eq!(formatted, expected);
    assert_eq!(format(&formatted), formatted);
    assert!(bpc_parser::parse_program(&formatted, "test.bplus").is_ok());
}

#[test]
fn formats_empty_blocks_and_else_chains() {
    let source = "fn empty(){}\nfn main(){if 1<2{print_i64(1)}else{print_i64(2)}}\n";
    let formatted = format(source);
    let expected = concat!(
        "fn empty() {}\n",
        "fn main() {\n",
        "    if 1 < 2 {\n",
        "        print_i64(1)\n",
        "    } else {\n",
        "        print_i64(2)\n",
        "    }\n",
        "}\n",
    );
    assert_eq!(formatted, expected);
    assert!(bpc_parser::parse_program(&formatted, "test.bplus").is_ok());
}

#[test]
fn formats_for_headers_on_one_line() {
    let source = "fn main(){for i=0;i<4;i+=1{print_i64(i)}}\n";
    let formatted = format(source);
    let expected = concat!(
        "fn main() {\n",
        "    for i = 0; i < 4; i += 1 {\n",
        "        print_i64(i)\n",
        "    }\n",
        "}\n",
    );
    assert_eq!(formatted, expected);
}

#[test]
fn formats_slice_array_types_and_casts() {
    let source = "fn sum(values:[]i64)->i64{return values[0] as i64}\nfn main(){var xs:[5]i64=[1,2,3,4,5];print_i64(sum(xs))}\n";
    let formatted = format(source);
    let expected = concat!(
        "fn sum(values: []i64) -> i64 {\n",
        "    return values[0] as i64\n",
        "}\n",
        "fn main() {\n",
        "    var xs: [5]i64 = [1, 2, 3, 4, 5];\n",
        "    print_i64(sum(xs))\n",
        "}\n",
    );
    assert_eq!(formatted, expected);
    assert_eq!(format(&formatted), formatted);
    assert!(bpc_parser::parse_program(&formatted, "test.bplus").is_ok());
}

#[test]
fn formats_every_example_file_and_stays_idempotent() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut pending: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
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
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        checked += 1;
        let file = path.to_string_lossy().into_owned();
        let formatted = match format_source(&source, &file) {
            Ok(text) => text,
            Err(diagnostics) => {
                failures.push(format!("{} format: {diagnostics:?}", path.display()));
                continue;
            }
        };
        if let Err(error) = bpc_parser::parse_program(&formatted, &file) {
            failures.push(format!(
                "{} reformat parse: {:?}\n{formatted}",
                path.display(),
                error.diagnostics()
            ));
            continue;
        }
        if format_source(&formatted, &file).as_deref() != Ok(formatted.as_str()) {
            failures.push(format!("{} is not idempotent", path.display()));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "formatter failures: {failures:#?}");
}
