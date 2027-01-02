use bpc_mir::MirProgram;
use std::path::{Path, PathBuf};
use std::process::Command;

const BOUNDARY: [i64; 10] = [
    -1,
    0,
    1,
    7,
    63,
    255,
    65535,
    1_000_003,
    2_147_483_647,
    4_294_967_295,
];

fn splitmix(seed: u64) -> u64 {
    let mut value = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn pick(seed: &mut u64, limit: usize) -> usize {
    *seed = splitmix(*seed);
    usize::try_from(*seed % limit as u64).unwrap_or(0)
}

fn pick_boundary(seed: &mut u64) -> i64 {
    BOUNDARY[pick(seed, BOUNDARY.len())]
}

fn small(seed: &mut u64, low: i64, high: i64) -> i64 {
    let span = usize::try_from(high - low + 1).unwrap_or(1);
    low + i64::try_from(pick(seed, span)).unwrap_or(0)
}

pub fn generate(seed: u64) -> String {
    let mut state = seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0xA5A5_5A5A_1234_5678;
    let a0 = pick_boundary(&mut state);
    let b0 = pick_boundary(&mut state);
    let c0 = pick_boundary(&mut state);
    let mut values = Vec::new();
    for index in 0..8 {
        if index % 2 == 0 {
            values.push(pick_boundary(&mut state));
        } else {
            values.push(small(&mut state, -1000, 1000));
        }
    }
    let m1 = small(&mut state, 3, 37);
    let m2 = small(&mut state, 3, 29);
    let m3 = small(&mut state, 5, 31);
    let m4 = small(&mut state, 3, 19);
    let d1 = small(&mut state, 3, 17);
    let d2 = small(&mut state, 3, 13);
    let d3 = small(&mut state, 3, 11);
    let shift = small(&mut state, 1, 15);
    let loops = small(&mut state, 1, 7);
    let g0 = small(&mut state, 1, 1000);
    let g1 = small(&mut state, 1, 1000);
    let init = values
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "fn mix_step(a: i64, b: i64, i: i64) -> i64 {{\n\
         \x20   let p: i64 = ((a * {m1} + b) & 4294967295) / {d1}\n\
         \x20   let q: i64 = ((a ^ (i * {m2})) & 65535) % {d2}\n\
         \x20   let r: i64 = (p << {shift}) ^ (q >> 1)\n\
         \x20   return (r + a * {m3} + b) / {d3}\n\
         }}\n\
         #[gpu]\n\
         fn gpu_probe(src: *i64, dst: *i64, n: i64) {{\n\
         \x20   var i: i64 = 0\n\
         \x20   var acc: i64 = {g0}\n\
         \x20   while i < n {{\n\
         \x20       acc = ((acc + src[i]) * {m4}) ^ {g1}\n\
         \x20       dst[i] = acc\n\
         \x20       i = i + 1\n\
         \x20   }}\n\
         }}\n\
         fn main() {{\n\
         \x20   var arr: [8]i64 = [{init}]\n\
         \x20   var total: i64 = {c0}\n\
         \x20   var i: i64 = 0\n\
         \x20   while i < {loops} {{\n\
         \x20       let idx: i64 = i % 8\n\
         \x20       arr[idx] = (arr[idx] + mix_step({a0}, {b0}, i)) & 4294967295\n\
         \x20       total = (total ^ arr[idx]) + mix_step(total & 65535, arr[idx] & 65535, i)\n\
         \x20       total = total & 4294967295\n\
         \x20       i = i + 1\n\
         \x20   }}\n\
         \x20   print_i64(total)\n\
         \x20   print_i64(arr[0])\n\
         \x20   print_i64(arr[7])\n\
         }}\n"
    )
}

pub fn work_dir(worker: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-court-{}-{worker}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn lower(source: &str, file: &str) -> Result<MirProgram, String> {
    let parsed =
        bpc_parser::load_program(source, file).map_err(|error| format!("parse: {error:?}"))?;
    let resolution = bpc_resolver::resolve_program(&parsed, file)
        .map_err(|error| format!("resolve: {:?}", error.diagnostics()))?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, file)
        .map_err(|error| format!("typecheck: {:?}", error.diagnostics()))?;
    let analysis = bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, file)
        .map_err(|error| format!("strict: {:?}", error.diagnostics()))?;
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| format!("hir: {:?}", error.diagnostics()))?;
    let bir = bpc_bir::lower_program(&hir, file)
        .map_err(|error| format!("bir: {:?}", error.diagnostics()))?;
    let mut mir = bpc_mir::lower_program(&hir, &bir, file)
        .map_err(|error| format!("mir: {:?}", error.diagnostics()))?;
    bpc_mir::optimize_program(&mut mir);
    bpc_mir::verify_program(&mir, file)
        .map_err(|error| format!("verify: {:?}", error.diagnostics()))?;
    Ok(mir)
}

fn normalize(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

pub fn vm_output(program: &MirProgram) -> Result<String, String> {
    bpc_vm::run_program(program)
        .map(|output| normalize(&output.stdout))
        .map_err(|error| format!("vm: {error}"))
}

#[cfg(unix)]
fn busy(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(26)
}

#[cfg(not(unix))]
fn busy(_error: &std::io::Error) -> bool {
    false
}

fn spawn_court(path: &Path) -> std::io::Result<std::process::Output> {
    let mut attempts = 0_u32;
    loop {
        match Command::new(path).output() {
            Ok(output) => return Ok(output),
            Err(error) if busy(&error) && attempts < 64 => {
                attempts = attempts.saturating_add(1);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) => return Err(error),
        }
    }
}

fn run_image(path: &Path) -> Result<String, String> {
    let output =
        spawn_court(path).map_err(|error| format!("execute {}: {error}", path.display()))?;
    let _ = std::fs::remove_file(path);
    if !output.status.success() {
        return Err(format!(
            "native exit {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(normalize(&output.stdout))
}

pub fn native_output(program: &MirProgram, dir: &Path, tag: u64) -> Result<String, String> {
    let exe = dir.join(format!("case_{tag}{}", std::env::consts::EXE_SUFFIX));
    let image = if cfg!(windows) {
        bpc_backend::compile_pe(program)
    } else {
        bpc_backend::compile_elf(program)
    }
    .map_err(|error| format!("native compile: {error}"))?;
    std::fs::write(&exe, image).map_err(|error| format!("write exe: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&exe)
            .map_err(|error| format!("stat exe: {error}"))?
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&exe, permissions)
            .map_err(|error| format!("chmod exe: {error}"))?;
    }
    run_image(&exe)
}

pub fn llvm_output(program: &MirProgram, dir: &Path, tag: u64) -> Result<Option<String>, String> {
    if !bpc_llvm::clang_available() {
        return Ok(None);
    }
    let ir = bpc_llvm::emit(program).map_err(|error| format!("llvm emit: {error}"))?;
    if !ir.contains("define ") {
        return Err("llvm ir has no define".to_owned());
    }
    let exe = dir.join(format!("llvm_{tag}{}", std::env::consts::EXE_SUFFIX));
    bpc_llvm::compile_ir(&ir, &exe).map_err(|error| format!("llvm compile: {error}"))?;
    run_image(&exe).map(Some)
}

pub fn gpu_check(program: &MirProgram) -> Result<(), String> {
    let options = bpc_backend::ptx::PtxOptions::default();
    let text =
        bpc_backend::ptx::generate(program, &options).map_err(|error| format!("ptx: {error}"))?;
    if !text.contains(".visible .entry gpu_probe(") {
        return Err("ptx missing gpu_probe entry".to_owned());
    }
    let options = bpc_backend::spirv::SpirvOptions::default();
    let bytes = bpc_backend::spirv::generate_bytes(program, &options)
        .map_err(|error| format!("spirv: {error}"))?;
    if bytes.len() < 20 {
        return Err("spirv image too small".to_owned());
    }
    bpc_backend::spirv::validate_bytes(&bytes).map_err(|error| format!("spirv validate: {error}"))
}

fn mismatch(source: &str, dir: &Path, tag: u64) -> bool {
    let Ok(program) = lower(source, "shrink.bplus") else {
        return false;
    };
    let Ok(vm) = vm_output(&program) else {
        return false;
    };
    native_output(&program, dir, tag).is_ok_and(|native| native != vm)
}

pub fn shrink_source(source: &str, predicate: &impl Fn(&str) -> bool) -> String {
    let mut current = source.to_owned();
    loop {
        let lines: Vec<&str> = current.lines().collect();
        let mut reduced = None;
        for index in 0..lines.len() {
            if lines[index].trim().is_empty() {
                continue;
            }
            let mut candidate = lines.clone();
            candidate.remove(index);
            let joined = candidate.join("\n");
            if predicate(&joined) {
                reduced = Some(joined);
                break;
            }
        }
        match reduced {
            Some(next) => current = next,
            None => return current,
        }
    }
}

fn describe(case: u64, mismatch: &str, shrunk: &str) -> String {
    format!("case {case}: {mismatch}\nshrunk:\n{shrunk}")
}

pub fn run_case(seed: u64, dir: &Path) -> Result<(), String> {
    let source = generate(seed);
    let program = lower(&source, "court.bplus").map_err(|error| describe(seed, &error, &source))?;
    let vm = vm_output(&program).map_err(|error| describe(seed, &error, &source))?;
    if vm.is_empty() {
        return Err(describe(seed, "empty vm output", &source));
    }
    let native =
        native_output(&program, dir, seed).map_err(|error| describe(seed, &error, &source))?;
    if native != vm {
        let shrunk = shrink_source(&source, &|candidate| mismatch(candidate, dir, seed));
        return Err(describe(
            seed,
            &format!("VM/native mismatch: vm={vm:?} native={native:?}"),
            &shrunk,
        ));
    }
    if let Some(llvm) =
        llvm_output(&program, dir, seed).map_err(|error| describe(seed, &error, &source))?
        && llvm != vm
    {
        let shrunk = shrink_source(&source, &|candidate| mismatch(candidate, dir, seed));
        return Err(describe(
            seed,
            &format!("VM/LLVM mismatch: vm={vm:?} llvm={llvm:?}"),
            &shrunk,
        ));
    }
    gpu_check(&program).map_err(|error| describe(seed, &error, &source))
}
