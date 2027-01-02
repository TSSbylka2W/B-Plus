use crate::error::LlvmError;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn clang_program() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("BPC_CLANG").map(PathBuf::from)
        && probe(&configured)
    {
        return Some(configured);
    }
    let on_path = PathBuf::from(if cfg!(windows) { "clang.exe" } else { "clang" });
    if probe(&on_path) {
        return Some(on_path);
    }
    candidates().into_iter().find(|path| probe(path))
}

fn candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        return vec![
            PathBuf::from(r"C:\tools\llvm-mingw\bin\clang.exe"),
            PathBuf::from(r"C:\Program Files\LLVM\bin\clang.exe"),
            PathBuf::from(r"C:\Program Files (x86)\LLVM\bin\clang.exe"),
        ];
    }
    vec![
        PathBuf::from("/usr/bin/clang"),
        PathBuf::from("/usr/local/bin/clang"),
    ]
}

fn probe(program: &Path) -> bool {
    let version_ok = matches!(
        Command::new(program).arg("--version").output(),
        Ok(output) if output.status.success()
    );
    version_ok && target_compatible(program)
}

fn target_compatible(program: &Path) -> bool {
    if !cfg!(windows) {
        return true;
    }
    let Ok(output) = Command::new(program).arg("-dumpmachine").output() else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let triple = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    triple.contains("mingw") || triple.contains("windows-gnu")
}

pub fn clang_available() -> bool {
    clang_program().is_some()
}

fn library_names() -> &'static [&'static str] {
    &["libbpc_rt.a", "bpc_rt.lib", "libbpc_rt.lib"]
}

fn directory_has_library(directory: &Path) -> Option<PathBuf> {
    library_names()
        .iter()
        .map(|name| directory.join(name))
        .find(|candidate| candidate.is_file())
}

fn profile_order(release: bool) -> [&'static str; 2] {
    if release {
        ["release", "debug"]
    } else {
        ["debug", "release"]
    }
}

fn search_ancestors(start: &Path, release: bool) -> Option<PathBuf> {
    let profiles = profile_order(release);
    let mut current = Some(start);
    while let Some(directory) = current {
        for profile in profiles {
            if let Some(found) = directory_has_library(&directory.join("target").join(profile)) {
                return Some(found);
            }
            if let Some(found) = directory_has_library(&directory.join(profile)) {
                return Some(found);
            }
        }
        current = directory.parent();
    }
    let mut current = Some(start);
    while let Some(directory) = current {
        if directory
            .file_name()
            .is_some_and(|name| name == profiles[0])
            && let Some(found) = directory_has_library(directory)
        {
            return Some(found);
        }
        current = directory.parent();
    }
    None
}

pub fn runtime_library(output: &Path, release: bool) -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("BPC_RT_LIB").map(PathBuf::from) {
        if configured.is_file() {
            return Some(configured);
        }
        if let Some(found) = directory_has_library(&configured) {
            return Some(found);
        }
    }
    if let Some(parent) = output.parent()
        && let Some(found) = search_ancestors(parent, release)
    {
        return Some(found);
    }
    if let Ok(current) = std::env::current_exe()
        && let Some(parent) = current.parent()
        && let Some(found) = search_ancestors(parent, release)
    {
        return Some(found);
    }
    if let Ok(current) = std::env::current_dir()
        && let Some(found) = search_ancestors(&current, release)
    {
        return Some(found);
    }
    search_ancestors(Path::new(env!("CARGO_MANIFEST_DIR")), release)
}

fn linker_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["ld.lld.exe", "lld-link.exe"]
    } else {
        &["ld.lld"]
    }
}

fn directory_has_tool(directory: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| directory.join(name).is_file())
}

fn lld_available(clang: &Path) -> bool {
    let names = linker_names();
    if clang
        .parent()
        .is_some_and(|directory| directory_has_tool(directory, names))
    {
        return true;
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|directory| directory_has_tool(&directory, names))
}

fn release_flags(command: &mut Command, ir: &str, use_lld: bool) {
    command
        .arg("-fno-unwind-tables")
        .arg("-fno-asynchronous-unwind-tables")
        .arg("-fno-ident")
        .arg("-ffunction-sections")
        .arg("-fdata-sections");
    if cfg!(target_arch = "x86_64") {
        command.arg("-mno-stack-arg-probe");
    }
    if cfg!(windows) {
        command
            .arg("-nostdlib")
            .arg("-Wl,--entry=_start")
            .arg("-Wl,-s")
            .arg("-Wl,--gc-sections")
            .arg("-Wl,--file-alignment,512")
            .arg("-Wl,--no-insert-timestamp")
            .arg("-Xlinker")
            .arg("--stack=65536,8192");
        if use_lld {
            command.arg("-Wl,--icf=all");
        }
        if ir.contains("___chkstk_ms") || ir.contains("__chkstk_ms") {
            command.arg("-mstack-arg-probe");
        }
    } else {
        command.arg("-Wl,-s").arg("-Wl,--gc-sections");
        if use_lld {
            command.arg("-Wl,--icf=all");
        }
    }
}

fn ir_temp_path() -> PathBuf {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    std::env::temp_dir().join(format!(
        "bpc_llvm_{}_{sequence}_{nanos}.ll",
        std::process::id()
    ))
}

pub fn compile_ir(ir: &str, output: &Path) -> Result<(), LlvmError> {
    compile_ir_mode(ir, output, false)
}

pub fn compile_ir_release(ir: &str, output: &Path) -> Result<(), LlvmError> {
    compile_ir_mode(ir, output, true)
}

fn compile_ir_mode(ir: &str, output: &Path, release: bool) -> Result<(), LlvmError> {
    let clang = clang_program().ok_or_else(|| {
        LlvmError::new(
            "LLVM backend requires `clang`, but it was not found on PATH or in standard locations; set BPC_CLANG",
        )
    })?;
    let temporary = ir_temp_path();
    std::fs::write(&temporary, ir)
        .map_err(|error| LlvmError::new(format!("cannot write temporary LLVM IR: {error}")))?;
    let runtime = runtime_library(output, release).ok_or_else(|| {
        LlvmError::new(
            "LLVM backend requires the `bpc_rt` static library; build `bpc-sys` or set BPC_RT_LIB",
        )
    })?;
    let use_lld = lld_available(&clang);
    let mut command = Command::new(&clang);
    command
        .arg("-O3")
        .arg("-march=native")
        .arg("-mtune=native")
        .arg("-ffast-math")
        .arg("-fno-math-errno")
        .arg("-fomit-frame-pointer")
        .arg("-mprefer-vector-width=256");
    if use_lld {
        command.arg("-fuse-ld=lld").arg("-flto=thin");
    }
    if cfg!(target_arch = "x86_64") {
        command
            .arg("-mllvm")
            .arg("-x86-cmov-converter-threshold=20");
    }
    if release {
        release_flags(&mut command, ir, use_lld);
    }
    command
        .arg("-x")
        .arg("ir")
        .arg(&temporary)
        .arg("-x")
        .arg("none")
        .arg(&runtime)
        .arg("-o")
        .arg(output);
    if cfg!(windows) && release {
        command
            .arg("-lsynchronization")
            .arg("-lkernel32")
            .arg("-lws2_32")
            .arg("-lbcrypt");
    } else if cfg!(windows) {
        command
            .arg("-static")
            .arg("-lsynchronization")
            .arg("-lws2_32")
            .arg("-luserenv")
            .arg("-lbcrypt")
            .arg("-lntdll")
            .arg("-ladvapi32");
    } else {
        command.arg("-pthread").arg("-ldl");
    }
    let result = command.output();
    let _ = std::fs::remove_file(&temporary);
    let outcome = result.map_err(|error| LlvmError::new(format!("cannot run `clang`: {error}")))?;
    if !outcome.status.success() {
        let stderr = String::from_utf8_lossy(&outcome.stderr);
        return Err(LlvmError::new(format!(
            "clang failed to compile LLVM IR: {}",
            stderr.trim()
        )));
    }
    Ok(())
}
