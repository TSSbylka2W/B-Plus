use bpc_mir::MirProgram;
use std::collections::HashMap;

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

fn bench_program(program: &MirProgram) -> MirProgram {
    let mut prepared = program.clone();
    for function in &mut prepared.functions {
        if function.name != "main" {
            continue;
        }
        function.blocks.truncate(1);
        if let Some(block) = function.blocks.first_mut() {
            block.instrs.clear();
            block.terminator = Some(bpc_mir::MirTerminator::Return(None));
        }
    }
    prepared
}

fn measure(program: &MirProgram, _tag: &str) -> Result<u64, String> {
    let prepared = bench_program(program);
    bpc_backend::bench_median_tsc(&prepared, None, WARMUP_RUNS)
        .map_err(|error| format!("jit: {error}"))
}
