mod support;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{bpc, check_case, temp_dir};

const EXPECTED: &str = ".hidden\na.txt\nb.txt\n0\n0\n0\n0\n0\n0\n-1\n-1\n";

fn slash_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn directory_case(name: &str) -> (PathBuf, String) {
    let base = temp_dir(name);
    let files = base.join("files");
    let empty = base.join("empty");
    let existing = base.join("existing");
    std::fs::create_dir_all(files.join("sub")).expect("create files dir");
    std::fs::create_dir_all(&empty).expect("create empty dir");
    std::fs::create_dir_all(&existing).expect("create existing dir");
    std::fs::write(files.join("b.txt"), "b").expect("write b");
    std::fs::write(files.join("a.txt"), "a").expect("write a");
    std::fs::write(files.join(".hidden"), "h").expect("write hidden");
    let root = slash_path(&base);
    let source = format!(
        "fn main() {{\n let entries: string = file_list(\"{root}/files\")\n print(entries)\n print_i64(strlen(file_list(\"{root}/empty\")))\n print_i64(strlen(file_list(\"{root}/missing\")))\n print_i64(strlen(file_list(\"{root}/files/a.txt\")))\n let first: i64 = file_make_dir(\"{root}/nested/deep\")\n if first < 0 {{ print_i64(first) }} else {{ print_i64(first) }}\n let second: i64 = file_make_dir(\"{root}/nested/deep\")\n if second < 0 {{ print_i64(second) }} else {{ print_i64(second) }}\n let existing_dir: i64 = file_make_dir(\"{root}/existing\")\n if existing_dir < 0 {{ print_i64(existing_dir) }} else {{ print_i64(existing_dir) }}\n let empty_path: i64 = file_make_dir(\"\")\n if empty_path < 0 {{ print_i64(empty_path) }} else {{ print_i64(empty_path) }}\n let file_path: i64 = file_make_dir(\"{root}/files/a.txt\")\n if file_path < 0 {{ print_i64(file_path) }} else {{ print_i64(file_path) }}\n}}\n"
    );
    (base, source)
}

#[test]
fn file_directory_builtins_agree_across_backends() {
    let (base, source) = directory_case("file-dirs-fixture");
    let output = check_case("file-dirs", &source);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(output, EXPECTED);
}

#[test]
fn native_backend_matches_directory_builtin_output() {
    let (base, source) = directory_case("file-dirs-native");
    let work = temp_dir("file-dirs-native-build");
    let path = work.join("case.bplus");
    std::fs::write(&path, &source).expect("write source");
    let exe = work.join(format!("case{}", std::env::consts::EXE_SUFFIX));
    let build = bpc()
        .arg("build")
        .arg(&path)
        .arg("--backend")
        .arg("native")
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("build native backend");
    assert!(
        build.status.success(),
        "native build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ran = Command::new(&exe).output().expect("run native image");
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&work);
    assert!(
        ran.status.success(),
        "native run failed: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let stdout = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    assert_eq!(stdout, EXPECTED);
}
