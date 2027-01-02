use crate::neuro_agent::AgentTask;
use crate::oracle_tests::rust_test_module;
use crate::verify_pool_types::VerifyDiagnostic;
use std::collections::HashMap;
use std::fs;
use std::hash::Hasher;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[path = "verify_rust_oracle_io.rs"]
mod io;

static ORACLE_ID: AtomicU64 = AtomicU64::new(1);

fn oracle_cache() -> &'static Mutex<HashMap<u64, Vec<VerifyDiagnostic>>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Vec<VerifyDiagnostic>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prim_token_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start..start + 5)? != &b"prim_"[..] {
        return None;
    }
    let hex = bytes.get(start + 5..start + 21)?;
    if !hex
        .iter()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
    {
        return None;
    }
    if bytes.get(start + 21) != Some(&b'_') {
        return None;
    }
    let mut end = start + 22;
    if !bytes.get(end)?.is_ascii_digit() {
        return None;
    }
    while let Some(byte) = bytes.get(end) {
        if !byte.is_ascii_digit() {
            break;
        }
        end += 1;
    }
    Some(end)
}

fn hash_line(line: &str, hasher: &mut std::collections::hash_map::DefaultHasher) {
    let bytes = line.as_bytes();
    let mut index = 0_usize;
    let mut chunk = 0_usize;
    while index < bytes.len() {
        if let Some(end) = prim_token_end(bytes, index) {
            hasher.write(&bytes[chunk..index]);
            hasher.write(b"\xffprim_fn\xff");
            index = end;
            chunk = end;
            continue;
        }
        index += 1;
    }
    hasher.write(&bytes[chunk..]);
    hasher.write_u8(0);
}

fn cache_key(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for line in text.lines() {
        hash_line(line.trim(), &mut hasher);
    }
    hasher.finish()
}

pub fn verify_rust_precheck(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    let Some(tests) = rust_test_module(task) else {
        return vec![io::error_diagnostic(
            "E-ORACLE-TEST",
            "no explicit test and signature cannot be auto-tested",
            source.len(),
        )];
    };
    if let Some(diag) = crate::verify_rust::check_rust_syntax(source)
        .into_iter()
        .next()
    {
        return vec![diag];
    }
    let combined = format!("{source}\n{tests}\n");
    let key = cache_key(&format!("precheck\n{:?}\n{combined}", task.quality));
    if let Ok(guard) = oracle_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let Some(dir) = io::oracle_dir() else {
        return vec![io::error_diagnostic(
            "E-ORACLE-IO",
            "cannot create rust oracle directory",
            source.len(),
        )];
    };
    let _gate = io::acquire();
    let id = ORACLE_ID.fetch_add(1, Ordering::Relaxed);
    let stem = format!("pre_{}_{id}", std::process::id());
    let rs_path = dir.join(format!("{stem}.rs"));
    if let Err(error) = fs::write(&rs_path, combined.as_bytes()) {
        return vec![io::error_diagnostic(
            "E-ORACLE-IO",
            &format!("cannot write rust precheck source: {error}"),
            source.len(),
        )];
    }
    let diagnostics = io::precheck_rust(source.len(), &stem, &rs_path, &dir);
    let _ = fs::remove_file(&rs_path);
    if let Ok(mut guard) = oracle_cache().lock() {
        guard.insert(key, diagnostics.clone());
    }
    diagnostics
}

pub fn verify_rust_oracle(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    let Some(tests) = rust_test_module(task) else {
        return vec![io::error_diagnostic(
            "E-ORACLE-TEST",
            "no explicit test and signature cannot be auto-tested",
            source.len(),
        )];
    };
    if let Some(diag) = crate::verify_rust::check_rust_syntax(source)
        .into_iter()
        .next()
    {
        return vec![diag];
    }
    let combined = format!("{source}\n{tests}\n");
    let key = cache_key(&format!("{:?}\n{combined}", task.quality));
    if let Ok(guard) = oracle_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let Some(dir) = io::oracle_dir() else {
        return vec![io::error_diagnostic(
            "E-ORACLE-IO",
            "cannot create rust oracle directory",
            source.len(),
        )];
    };
    let _gate = io::acquire();
    if let Ok(guard) = oracle_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let id = ORACLE_ID.fetch_add(1, Ordering::Relaxed);
    let stem = format!("rust_{}_{id}", std::process::id());
    let rs_path = dir.join(format!("{stem}.rs"));
    let exe_path = dir.join(format!("{stem}{}", std::env::consts::EXE_SUFFIX));
    if let Err(error) = fs::write(&rs_path, combined.as_bytes()) {
        return vec![io::error_diagnostic(
            "E-ORACLE-IO",
            &format!("cannot write rust oracle source: {error}"),
            source.len(),
        )];
    }
    let (mut diagnostics, compiled) =
        io::compile_rust(source.len(), &stem, &rs_path, &exe_path, &dir);
    let mut failed = !compiled;
    if !failed && let Some(diag) = io::execute_rust(&exe_path, &rs_path, &dir, &stem, source.len())
    {
        failed = true;
        diagnostics.push(diag);
    }
    if !failed {
        let quality = crate::verify_rust_quality::verify_rust_quality(task, source);
        if !quality.is_empty() {
            failed = true;
            diagnostics.extend(quality);
        }
    }
    if failed {
        io::cleanup_rust_oracle(&rs_path, &exe_path, &dir, &stem);
    }
    if let Ok(mut guard) = oracle_cache().lock() {
        guard.insert(key, diagnostics.clone());
    }
    diagnostics
}
