use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};

pub struct Scan {
    pub starts: Vec<usize>,
    pub ends: Vec<usize>,
    pub used: Vec<bool>,
    pub calls: Vec<usize>,
    pub block_start: Vec<usize>,
    pub block_end: Vec<usize>,
}

pub fn scan(function: &MirFunction) -> Scan {
    let count = function.vregs.len();
    let mut scan = Scan {
        starts: vec![usize::MAX; count],
        ends: vec![usize::MAX; count],
        used: vec![false; count],
        calls: Vec::new(),
        block_start: Vec::with_capacity(function.blocks.len()),
        block_end: Vec::with_capacity(function.blocks.len()),
    };
    let mut position = 0_usize;
    for block in &function.blocks {
        let start = position;
        for instr in &block.instrs {
            if matches!(instr, MirInstr::Call { .. } | MirInstr::ReadEvent { .. }) {
                scan.calls.push(position);
            }
            record_instr(
                instr,
                position,
                &mut scan.starts,
                &mut scan.ends,
                &mut scan.used,
            );
            position = position.saturating_add(1);
        }
        if let Some(terminator) = &block.terminator {
            record_terminator(
                terminator,
                position,
                &mut scan.starts,
                &mut scan.ends,
                &mut scan.used,
            );
            position = position.saturating_add(1);
        }
        scan.block_start.push(start);
        scan.block_end.push(position);
    }
    for parameter in function.params.iter().copied().chain(function.sret) {
        if let Some(start) = scan.starts.get_mut(parameter.index())
            && *start != usize::MAX
        {
            *start = 0;
        }
    }
    scan
}

pub fn extend_loops(function: &MirFunction, scan: &mut Scan) {
    let count = scan.starts.len();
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
            if target.index() > index {
                continue;
            }
            let (Some(start), Some(end)) = (
                scan.block_start.get(target.index()).copied(),
                scan.block_end.get(index).copied(),
            ) else {
                continue;
            };
            for reg in 0..count {
                if scan.starts[reg] != usize::MAX
                    && scan.used[reg]
                    && scan.starts[reg] <= end
                    && scan.ends[reg] >= start
                    && scan.ends[reg] < end
                {
                    scan.ends[reg] = end;
                }
            }
        }
    }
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
