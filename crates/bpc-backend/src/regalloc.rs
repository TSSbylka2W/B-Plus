use crate::x64::Reg;
use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};

const POOL: [Reg; 5] = [Reg::Rbx, Reg::R12, Reg::R13, Reg::R14, Reg::R15];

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

pub fn allocate(function: &MirFunction) -> Allocation {
    let count = function.vregs.len();
    let mut starts = vec![usize::MAX; count];
    let mut ends = vec![usize::MAX; count];
    let mut used = vec![false; count];
    let mut block_start = Vec::with_capacity(function.blocks.len());
    let mut block_end = Vec::with_capacity(function.blocks.len());
    let mut position = 0_usize;
    for block in &function.blocks {
        let start = position;
        for instr in &block.instrs {
            record_instr(instr, position, &mut starts, &mut ends, &mut used);
            position = position.saturating_add(1);
        }
        if let Some(terminator) = &block.terminator {
            record_terminator(terminator, position, &mut starts, &mut ends, &mut used);
            position = position.saturating_add(1);
        }
        block_start.push(start);
        block_end.push(position);
    }
    if position == 0 {
        return Allocation {
            regs: vec![None; count],
            saved: Vec::new(),
        };
    }
    let loops = collect_loops(function, &block_start, &block_end);
    for (start, end) in &loops {
        for index in 0..count {
            if starts[index] != usize::MAX
                && used[index]
                && starts[index] <= *end
                && ends[index] >= *start
                && ends[index] < *end
            {
                ends[index] = *end;
            }
        }
    }
    let mut intervals = Vec::new();
    for index in 0..count {
        if used[index] && starts[index] != usize::MAX && ends[index] != usize::MAX {
            intervals.push(Interval {
                start: starts[index],
                end: ends[index],
                index,
            });
        }
    }
    intervals.sort_by_key(|interval| (interval.start, interval.index));
    let mut regs = vec![None; count];
    let mut active: Vec<Active> = Vec::new();
    let mut free: Vec<Reg> = POOL.iter().rev().copied().collect();
    for interval in intervals {
        active.retain(|entry| {
            if entry.interval.end < interval.start {
                free.push(entry.reg);
                false
            } else {
                true
            }
        });
        let chosen = free.pop().or_else(|| {
            let (index, _) = active
                .iter()
                .enumerate()
                .max_by_key(|(_, entry)| entry.interval.end)?;
            if active[index].interval.end > interval.end {
                let evicted = active.remove(index);
                regs[evicted.interval.index] = None;
                Some(evicted.reg)
            } else {
                None
            }
        });
        if let Some(reg) = chosen {
            active.push(Active { interval, reg });
            if let Some(slot) = regs.get_mut(interval.index) {
                *slot = Some(reg);
            }
        }
    }
    let saved: Vec<Reg> = POOL
        .iter()
        .copied()
        .filter(|reg| regs.contains(&Some(*reg)))
        .collect();
    Allocation { regs, saved }
}

fn collect_loops(
    function: &MirFunction,
    block_start: &[usize],
    block_end: &[usize],
) -> Vec<(usize, usize)> {
    let mut loops = Vec::new();
    for (index, block) in function.blocks.iter().enumerate() {
        let Some(terminator) = &block.terminator else {
            continue;
        };
        let targets: Vec<_> = match terminator {
            MirTerminator::Goto(target) => vec![*target],
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            _ => Vec::new(),
        };
        for target in targets {
            if target.index() <= index
                && let (Some(start), Some(end)) = (
                    block_start.get(target.index()).copied(),
                    block_end.get(index).copied(),
                )
            {
                loops.push((start, end));
            }
        }
    }
    loops
}

fn touch(
    vreg: MirVReg,
    position: usize,
    starts: &mut [usize],
    ends: &mut [usize],
    used: &mut [bool],
) {
    let index = vreg.index();
    if let Some(start) = starts.get_mut(index)
        && *start == usize::MAX
    {
        *start = position;
    }
    if let Some(end) = ends.get_mut(index) {
        *end = position;
    }
    if let Some(flag) = used.get_mut(index) {
        *flag = true;
    }
}

fn record_def(
    dest: MirVReg,
    position: usize,
    starts: &mut [usize],
    ends: &mut [usize],
    used: &mut [bool],
) {
    let index = dest.index();
    if let Some(start) = starts.get_mut(index)
        && *start == usize::MAX
    {
        *start = position;
    }
    if let Some(end) = ends.get_mut(index) {
        *end = position;
    }
    if let Some(flag) = used.get_mut(index) {
        *flag = true;
    }
}

fn record_instr(
    instr: &MirInstr,
    position: usize,
    starts: &mut [usize],
    ends: &mut [usize],
    used: &mut [bool],
) {
    macro_rules! def {
        ($dest:expr) => {
            record_def($dest, position, starts, ends, used)
        };
    }
    macro_rules! use_reg {
        ($value:expr) => {
            touch($value, position, starts, ends, used)
        };
    }
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::Opaque { dest, .. } => def!(*dest),
        MirInstr::Copy { dest, source } => {
            use_reg!(*source);
            def!(*dest);
        }
        MirInstr::Binary {
            dest, left, right, ..
        } => {
            use_reg!(*left);
            use_reg!(*right);
            def!(*dest);
        }
        MirInstr::Unary { dest, operand, .. } | MirInstr::Cast { dest, operand, .. } => {
            use_reg!(*operand);
            def!(*dest);
        }
        MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } => {
            use_reg!(*callee);
            for arg in args {
                use_reg!(*arg);
            }
            if let Some(value) = sret {
                use_reg!(*value);
            }
            if let Some(value) = dest {
                def!(*value);
            }
        }
        MirInstr::Offset { dest, base, .. } => {
            use_reg!(*base);
            def!(*dest);
        }
        MirInstr::Index {
            dest, base, index, ..
        } => {
            use_reg!(*base);
            use_reg!(*index);
            def!(*dest);
        }
        MirInstr::Load { dest, address, .. } | MirInstr::LoadBe { dest, address, .. } => {
            use_reg!(*address);
            def!(*dest);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            use_reg!(*address);
            use_reg!(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            use_reg!(*dest);
            use_reg!(*source);
        }
        MirInstr::Zero { address, .. } => use_reg!(*address),
        MirInstr::BoundsCheck { index, length } => {
            use_reg!(*index);
            use_reg!(*length);
        }
    }
}

fn record_terminator(
    terminator: &MirTerminator,
    position: usize,
    starts: &mut [usize],
    ends: &mut [usize],
    used: &mut [bool],
) {
    match terminator {
        MirTerminator::Branch { condition, .. } => {
            touch(*condition, position, starts, ends, used);
        }
        MirTerminator::Return(Some(value)) => {
            touch(*value, position, starts, ends, used);
        }
        _ => {}
    }
}
