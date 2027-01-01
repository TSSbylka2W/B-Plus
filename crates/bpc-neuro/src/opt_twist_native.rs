use bpc_mir::MirProgram;
use std::collections::HashMap;
use std::path::PathBuf;

const WARMUP_RUNS: u32 = 3;
const SCALE: i128 = 1000;

struct BaselineEntry {
    key: String,
    value: Result<u64, String>,
}

pub struct NativeCache {
    baseline: HashMap<String, BaselineEntry>,
    measured: HashMap<String, Result<u64, String>>,
    pub compiles: usize,
}

impl NativeCache {
    pub fn new() -> Self {
        Self {
            baseline: HashMap::new(),
            measured: HashMap::new(),
            compiles: 0,
        }
    }

    pub fn baseline(&mut self, sample: &str, program: &MirProgram) -> Result<u64, String> {
        if let Some(entry) = self.baseline.get(sample) {
            return entry.value.clone();
        }
        self.compiles = self.compiles.saturating_add(1);
        let value = measure(program, &format!("{sample}_base"));
        let key = fingerprint(program);
        self.baseline.insert(
            sample.to_owned(),
            BaselineEntry {
                key,
                value: value.clone(),
            },
        );
        value
    }

    pub fn candidate(&mut self, sample: &str, program: &MirProgram) -> (Result<u64, String>, bool) {
        let key = fingerprint(program);
        if let Some(entry) = self.baseline.get(sample)
            && entry.key == key
        {
            return (entry.value.clone(), true);
        }
        let map_key = format!("{sample}|{key}");
        if let Some(value) = self.measured.get(&map_key) {
            return (value.clone(), true);
        }
        self.compiles = self.compiles.saturating_add(1);
        let tag = format!("{sample}_{}", self.compiles);
        let value = measure(program, &tag);
        self.measured.insert(map_key, value.clone());
        (value, false)
    }
}

pub fn fingerprint(program: &MirProgram) -> String {
    format!("{program:?}")
}

pub fn speedup_permille(before: u64, after: u64) -> i64 {
    let before_wide = i128::from(before);
    if before_wide <= 0 {
        return 0;
    }
    let after_wide = i128::from(after);
    let scaled = (before_wide - after_wide).saturating_mul(SCALE) / before_wide;
    i64::try_from(scaled).unwrap_or(if scaled > 0 { i64::MAX } else { i64::MIN })
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|symbol| match symbol {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .take(160)
        .collect()
}

fn temp_dir() -> PathBuf {
    match std::env::var("TEMP") {
        Ok(value) if !value.trim().is_empty() => PathBuf::from(value).join("bpc_opt_twist"),
        _ => PathBuf::from("R:\\tmp").join("bpc_opt_twist"),
    }
}

fn parse_tsc(stdout: &str) -> Result<u64, String> {
    stdout
        .lines()
        .rev()
        .find_map(|line| line.trim().parse::<u64>().ok())
        .ok_or_else(|| format!("no_tsc stdout={}", sanitize(stdout)))
}

fn measure(program: &MirProgram, tag: &str) -> Result<u64, String> {
    let bytes = bpc_backend::compile_pe_bench(program, None, WARMUP_RUNS)
        .map_err(|error| format!("compile: {error}"))?;
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).map_err(|error| format!("temp_dir: {error}"))?;
    let path = dir.join(format!("opt_{tag}.exe"));
    std::fs::write(&path, &bytes).map_err(|error| format!("write: {error}"))?;
    let output = std::process::Command::new(&path).output();
    let _ = std::fs::remove_file(&path);
    let output = output.map_err(|error| format!("spawn: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(format!(
            "bench_exit status={} stdout={}",
            output.status,
            sanitize(&stdout)
        ));
    }
    parse_tsc(&stdout)
}
