use crate::regalloc_scan::Scan;
use crate::x64::Reg;
use bpc_mir::MirFunction;

const CHUNK_WORDS: usize = 4;
const CHUNK_BITS: usize = CHUNK_WORDS * 64;
const REG_COUNT: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClobberViolation {
    pub vreg: usize,
    pub position: usize,
    pub reg: Reg,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClobberReport {
    pub checked: usize,
    pub violations: Vec<ClobberViolation>,
}

impl ClobberReport {
    #[cfg(test)]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }
}

fn set_bit(words: &mut [u64; CHUNK_WORDS], index: usize) {
    if index < CHUNK_BITS
        && let Some(word) = words.get_mut(index / 64)
    {
        *word |= 1_u64 << (index % 64);
    }
}

fn clobber_table(function: &MirFunction, positions: usize) -> Vec<[u64; CHUNK_WORDS]> {
    let chunks = positions.div_ceil(CHUNK_BITS);
    let mut table = vec![[0_u64; CHUNK_WORDS]; REG_COUNT * chunks];
    if chunks == 0 {
        return table;
    }
    let mut position = 0_usize;
    for block in &function.blocks {
        for instr in &block.instrs {
            let mask = instr.clobbered_regs();
            if position < positions {
                let chunk = position / CHUNK_BITS;
                let offset = position % CHUNK_BITS;
                for code in 0..REG_COUNT {
                    let flag = u8::try_from(code).is_ok_and(|value| mask.contains(value));
                    if flag
                        && let Some(slot) = table.get_mut(code * chunks + chunk)
                    {
                        set_bit(slot, offset);
                    }
                }
            }
            position = position.saturating_add(1);
        }
        if block.terminator.is_some() {
            position = position.saturating_add(1);
        }
    }
    table
}

fn interval_words(chunk: usize, start: usize, end: usize) -> [u64; CHUNK_WORDS] {
    let mut words = [0_u64; CHUNK_WORDS];
    let base = chunk.saturating_mul(CHUNK_BITS);
    let low = base.max(start.saturating_add(1));
    let high = base.saturating_add(CHUNK_BITS).min(end);
    for position in low..high {
        set_bit(&mut words, position.saturating_sub(base));
    }
    words
}

fn first_hit(live: &[u64; CHUNK_WORDS], clobber: &[u64; CHUNK_WORDS]) -> Option<usize> {
    for (index, (left, right)) in live.iter().zip(clobber.iter()).enumerate() {
        let hit = left & right;
        if hit != 0 {
            return Some(index * 64 + hit.trailing_zeros() as usize);
        }
    }
    None
}

pub fn check_allocation(
    function: &MirFunction,
    scan: &Scan,
    regs: &[Option<Reg>],
) -> ClobberReport {
    let mut report = ClobberReport::default();
    let positions = scan.block_end.last().copied().unwrap_or(0);
    let chunks = positions.div_ceil(CHUNK_BITS);
    if chunks == 0 {
        return report;
    }
    let table = clobber_table(function, positions);
    for (index, assigned) in regs.iter().enumerate() {
        let Some(reg) = assigned else {
            continue;
        };
        let Some(&start) = scan.starts.get(index) else {
            continue;
        };
        let Some(&end) = scan.ends.get(index) else {
            continue;
        };
        if start == usize::MAX || end == usize::MAX || start.saturating_add(1) >= end {
            continue;
        }
        report.checked = report.checked.saturating_add(1);
        let code = reg.code();
        let first_chunk = start.saturating_add(1) / CHUNK_BITS;
        let last_chunk = end.saturating_sub(1) / CHUNK_BITS;
        let mut found = None;
        for chunk in first_chunk..=last_chunk {
            let Some(clobber) = table.get(code * chunks + chunk) else {
                continue;
            };
            let live = interval_words(chunk, start, end);
            if let Some(offset) = first_hit(&live, clobber) {
                found = Some(chunk.saturating_mul(CHUNK_BITS).saturating_add(offset));
                break;
            }
        }
        if let Some(position) = found {
            report.violations.push(ClobberViolation {
                vreg: index,
                position,
                reg: *reg,
            });
        }
    }
    report
}

pub fn sanitize(function: &MirFunction, scan: &Scan, regs: &mut [Option<Reg>]) -> ClobberReport {
    let report = check_allocation(function, scan, regs);
    for violation in &report.violations {
        if let Some(slot) = regs.get_mut(violation.vreg) {
            *slot = None;
        }
    }
    report
}
