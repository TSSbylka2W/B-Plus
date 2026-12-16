use crate::x64::Reg;
use bpc_mir::MirFunction;

const CALLEE: [Reg; 5] = [Reg::Rbx, Reg::R12, Reg::R13, Reg::R14, Reg::R15];
const SCRATCH: [Reg; 2] = [Reg::Rsi, Reg::Rdi];

pub fn align_frame(value: usize) -> Option<usize> {
    if value.is_multiple_of(16) {
        Some(value)
    } else {
        value.checked_add(16 - value % 16)
    }
}

pub struct Allocation {
    pub regs: Vec<Option<Reg>>,
    pub saved: Vec<Reg>,
}

#[derive(Clone, Copy)]
struct Interval {
    start: usize,
    end: usize,
    index: usize,
}

#[derive(Clone, Copy)]
struct Active {
    interval: Interval,
    reg: Reg,
}

pub fn allocate(function: &MirFunction, allow_scratch: bool) -> Allocation {
    let count = function.vregs.len();
    let mut scan = crate::regalloc_scan::scan(function);
    if scan.block_end.last().copied().unwrap_or(0) == 0 {
        return Allocation {
            regs: vec![None; count],
            saved: Vec::new(),
        };
    }
    crate::regalloc_scan::extend_loops(function, &mut scan);
    let mut intervals = Vec::new();
    for index in 0..count {
        if scan.used[index] && scan.starts[index] != usize::MAX && scan.ends[index] != usize::MAX {
            intervals.push(Interval {
                start: scan.starts[index],
                end: scan.ends[index],
                index,
            });
        }
    }
    intervals.sort_by_key(|interval| (interval.start, interval.index));
    let mut regs = vec![None; count];
    let mut active: Vec<Active> = Vec::new();
    let mut free: Vec<Reg> = if allow_scratch {
        vec![
            Reg::R15,
            Reg::R14,
            Reg::R13,
            Reg::R12,
            Reg::Rbx,
            Reg::Rdi,
            Reg::Rsi,
        ]
    } else {
        vec![Reg::R15, Reg::R14, Reg::R13, Reg::R12, Reg::Rbx]
    };
    for interval in intervals {
        active.retain(|entry| {
            if entry.interval.end < interval.start {
                free.push(entry.reg);
                false
            } else {
                true
            }
        });
        let crossing = scan
            .calls
            .iter()
            .any(|call| interval.start < *call && *call < interval.end);
        let mut chosen = take_free(&mut free, crossing, allow_scratch);
        if chosen.is_none() {
            let candidate = active
                .iter()
                .enumerate()
                .filter(|(_, entry)| allowed(entry.reg, crossing, allow_scratch))
                .max_by_key(|(_, entry)| entry.interval.end)
                .map(|(index, _)| index);
            if let Some(index) = candidate
                && active[index].interval.end > interval.end
            {
                let evicted = active.remove(index);
                regs[evicted.interval.index] = None;
                chosen = Some(evicted.reg);
            }
        }
        if let Some(reg) = chosen {
            active.push(Active { interval, reg });
            if let Some(slot) = regs.get_mut(interval.index) {
                *slot = Some(reg);
            }
        }
    }
    let saved: Vec<Reg> = CALLEE
        .iter()
        .chain(SCRATCH.iter())
        .copied()
        .filter(|reg| regs.contains(&Some(*reg)))
        .collect();
    Allocation { regs, saved }
}

fn allowed(reg: Reg, crossing: bool, allow_scratch: bool) -> bool {
    CALLEE.contains(&reg) || (allow_scratch && !crossing && SCRATCH.contains(&reg))
}

fn take_free(free: &mut Vec<Reg>, crossing: bool, allow_scratch: bool) -> Option<Reg> {
    let position = free
        .iter()
        .rposition(|reg| allowed(*reg, crossing, allow_scratch))?;
    Some(free.remove(position))
}
