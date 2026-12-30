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
        "const FILES_PATH: string = \"{root}/files\"\n\
         const EMPTY_PATH: string = \"{root}/empty\"\n\
         const MISSING_PATH: string = \"{root}/missing\"\n\
         const FILE_PATH: string = \"{root}/files/a.txt\"\n\
         const DEEP_PATH: string = \"{root}/nested/deep\"\n\
         const EXISTING_PATH: string = \"{root}/existing\"\n\
         const BLANK_PATH: string = \"\"\n\
         fn main() {{\n\
         let entries: string = file_list(FILES_PATH)\n\
         print(entries)\n\
         print_i64(strlen(file_list(EMPTY_PATH)))\n\
         print_i64(strlen(file_list(MISSING_PATH)))\n\
         print_i64(strlen(file_list(FILE_PATH)))\n\
         let first_status: i64 = file_make_dir(DEEP_PATH)\n\
         if first_status < 0 {{ print_i64(first_status) }} else {{ print_i64(0) }}\n\
         let second_status: i64 = file_make_dir(DEEP_PATH)\n\
         if second_status < 0 {{ print_i64(second_status) }} else {{ print_i64(0) }}\n\
         let existing_status: i64 = file_make_dir(EXISTING_PATH)\n\
         if existing_status < 0 {{ print_i64(existing_status) }} else {{ print_i64(0) }}\n\
         let blank_status: i64 = file_make_dir(BLANK_PATH)\n\
         if blank_status < 0 {{ print_i64(blank_status) }} else {{ print_i64(0) }}\n\
         let file_status: i64 = file_make_dir(FILE_PATH)\n\
         if file_status < 0 {{ print_i64(file_status) }} else {{ print_i64(0) }}\n\
         }}\n"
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
