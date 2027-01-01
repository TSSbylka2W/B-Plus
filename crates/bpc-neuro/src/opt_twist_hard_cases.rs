use crate::opt_twist_synth::SynthTask;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"BHC1";
const MAX_CASES: usize = 64;

#[derive(Clone, Debug)]
pub struct HardCase {
    pub task: SynthTask,
    pub attempts: u32,
}

pub struct HardCases {
    cases: Vec<HardCase>,
}

pub fn hard_cases_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("opt_hard_cases.bin")
}

fn read_u32(data: &[u8], pos: &mut usize) -> Option<u32> {
    let end = pos.checked_add(4)?;
    let slice = data.get(*pos..end)?;
    let raw: [u8; 4] = slice.try_into().ok()?;
    *pos = end;
    Some(u32::from_le_bytes(raw))
}

fn read_i64(data: &[u8], pos: &mut usize) -> Option<i64> {
    let low = read_u32(data, pos)?;
    let high = read_u32(data, pos)?;
    Some(i64::from_le_bytes(
        (u64::from(high) << 32 | u64::from(low)).to_le_bytes(),
    ))
}

fn read_string(data: &[u8], pos: &mut usize) -> Option<String> {
    let len = usize::try_from(read_u32(data, pos)?).ok()?;
    let end = pos.checked_add(len)?;
    let slice = data.get(*pos..end)?;
    *pos = end;
    String::from_utf8(slice.to_vec()).ok()
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_string(out: &mut Vec<u8>, text: &str) {
    let len = u32::try_from(text.len()).unwrap_or(0);
    push_u32(out, len);
    out.extend_from_slice(&text.as_bytes()[..usize::try_from(len).unwrap_or(0)]);
}

fn push_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn encode_case(out: &mut Vec<u8>, case: &HardCase) {
    push_string(out, &case.task.name);
    push_string(out, &case.task.source);
    push_string(out, &case.task.duel_source);
    push_string(out, &case.task.rust_source);
    push_u32(out, u32::try_from(case.task.archetype).unwrap_or(0));
    push_u32(out, u32::try_from(case.task.difficulty).unwrap_or(0));
    push_i64(out, case.task.repeat);
    push_u32(out, case.attempts);
}

fn decode_case(data: &[u8], pos: &mut usize) -> Option<HardCase> {
    let name = read_string(data, pos)?;
    let source = read_string(data, pos)?;
    let duel_source = read_string(data, pos)?;
    let rust_source = read_string(data, pos)?;
    let archetype = usize::try_from(read_u32(data, pos)?).ok()?;
    let difficulty = usize::try_from(read_u32(data, pos)?).ok()?;
    let repeat = read_i64(data, pos)?;
    let attempts = read_u32(data, pos)?;
    Some(HardCase {
        task: SynthTask {
            name,
            source,
            duel_source,
            rust_source,
            archetype,
            difficulty,
            repeat,
        },
        attempts,
    })
}

impl HardCases {
    pub fn seeded() -> Self {
        Self { cases: Vec::new() }
    }

    pub fn load(root: &Path) -> Self {
        let Ok(data) = std::fs::read(hard_cases_path(root)) else {
            return Self::seeded();
        };
        if data.get(0..4) != Some(MAGIC.as_slice()) {
            return Self::seeded();
        }
        let mut pos = 4_usize;
        let Some(count) = read_u32(&data, &mut pos) else {
            return Self::seeded();
        };
        let mut cases = Vec::new();
        for _ in 0..count {
            let Some(case) = decode_case(&data, &mut pos) else {
                break;
            };
            cases.push(case);
        }
        Self { cases }
    }

    pub fn save(&self, root: &Path) {
        let path = hard_cases_path(root);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        push_u32(&mut out, u32::try_from(self.cases.len()).unwrap_or(0));
        for case in &self.cases {
            encode_case(&mut out, case);
        }
        let _ = std::fs::write(path, out);
    }

    pub fn record_loss(&mut self, task: &SynthTask) {
        if let Some(case) = self
            .cases
            .iter_mut()
            .find(|case| case.task.name == task.name && case.task.duel_source == task.duel_source)
        {
            case.attempts = case.attempts.saturating_add(1);
            return;
        }
        if self.cases.len() >= MAX_CASES {
            self.cases.remove(0);
        }
        self.cases.push(HardCase {
            task: task.clone(),
            attempts: 1,
        });
    }

    pub fn record_win(&mut self, name: &str) {
        self.cases.retain(|case| case.task.name != name);
    }

    pub fn cases(&self) -> &[HardCase] {
        &self.cases
    }

    pub fn len(&self) -> usize {
        self.cases.len()
    }
}
