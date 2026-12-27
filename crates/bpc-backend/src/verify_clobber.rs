use crate::abi::{Abi, SYSV, WIN64};
use crate::regalloc;
use crate::x64::Reg;
use bpc_mir::{MirFunction, MirInstr, MirProgram};
use bpc_parser::ast::BinaryOp;

pub const MASK_WORDS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClobberMask {
    words: [u64; MASK_WORDS],
}

impl ClobberMask {
    pub const fn empty() -> Self {
        Self {
            words: [0; MASK_WORDS],
        }
    }

    pub fn from_registers(registers: &[Reg]) -> Self {
        let mut mask = Self::empty();
        for register in registers {
            mask.insert(*register);
        }
        mask
    }

    pub fn insert(&mut self, reg: Reg) {
        let bit = reg.code();
        if let Some(word) = self.words.get_mut(bit / 64) {
            *word |= 1_u64 << (bit % 64);
        }
    }

    pub const fn contains(self, reg: Reg) -> bool {
        let bit = reg.code();
        (self.words[bit / 64] >> (bit % 64)) & 1 != 0
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let mut words = [0_u64; MASK_WORDS];
        for (slot, (left, right)) in words.iter_mut().zip(self.words.iter().zip(other.words)) {
            *slot = left | right;
        }
        Self { words }
    }

    pub const fn words(self) -> [u64; MASK_WORDS] {
        self.words
    }
}

const CALLER_CLOBBERED: [Reg; 9] = [
    Reg::Rax,
    Reg::Rcx,
    Reg::Rdx,
    Reg::Rsi,
    Reg::Rdi,
    Reg::R8,
    Reg::R9,
    Reg::R10,
    Reg::R11,
];

const DIVIDE_CLOBBERED: [Reg; 5] = [Reg::Rax, Reg::Rcx, Reg::Rdx, Reg::R10, Reg::R11];

const SHIFT_CLOBBERED: [Reg; 1] = [Reg::Rcx];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClobberAbi {
    Win64,
    SysV,
}

impl ClobberAbi {
    pub const fn host() -> Self {
        if cfg!(windows) {
            Self::Win64
        } else {
            Self::SysV
        }
    }

    const fn abi(self) -> Abi {
        match self {
            Self::Win64 => WIN64,
            Self::SysV => SYSV,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Win64 => "win64",
            Self::SysV => "sysv",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClobberFinding {
    pub code: &'static str,
    pub function: String,
    pub block: usize,
    pub position: usize,
    pub register: &'static str,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClobberReport {
    pub abi: ClobberAbi,
    pub checked: usize,
    pub findings: Vec<ClobberFinding>,
}

impl ClobberReport {
    pub const fn new(abi: ClobberAbi) -> Self {
        Self {
            abi,
            checked: 0,
            findings: Vec::new(),
        }
    }

    pub fn passed(&self) -> bool {
        self.findings.is_empty()
    }

    fn merge(&mut self, other: Self) {
        self.checked = self.checked.saturating_add(other.checked);
        self.findings.extend(other.findings);
    }
}

pub fn verify_program_clobbers(program: &MirProgram, abi: ClobberAbi) -> ClobberReport {
    let mut report = ClobberReport::new(abi);
    for function in &program.functions {
        report.merge(verify_function_clobbers(function, abi));
    }
    report
}

pub fn verify_function_clobbers(function: &MirFunction, abi: ClobberAbi) -> ClobberReport {
    let allocation = regalloc::allocate(function, abi.abi().shadow);
    verify_clobbers_with_allocation(function, &allocation.regs, abi)
}

#[derive(Clone, Copy)]
struct LiveInterval {
    start: usize,
    end: usize,
    index: usize,
}

fn live_intervals(function: &MirFunction) -> Vec<LiveInterval> {
    let count = function.vregs.len();
    let mut scan = crate::regalloc_scan::scan(function);
    crate::regalloc_loops::extend_loops(function, &mut scan);
    let mut intervals = Vec::new();
    for index in 0..count {
        let (Some(&start), Some(&end)) = (scan.starts.get(index), scan.ends.get(index)) else {
            continue;
        };
        if scan.used.get(index).copied().unwrap_or(false)
            && start != usize::MAX
            && end != usize::MAX
        {
            intervals.push(LiveInterval { start, end, index });
        }
    }
    intervals
}

pub fn verify_clobbers_with_allocation(
    function: &MirFunction,
    allocation: &[Option<Reg>],
    abi: ClobberAbi,
) -> ClobberReport {
    let intervals = live_intervals(function);
    let mut report = ClobberReport::new(abi);
    let mut position = 0_usize;
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            if let Some((source, mask)) = clobber_mask(instr) {
                report.checked = report.checked.saturating_add(1);
                record_hazards(
                    function,
                    &mut report,
                    Hazard {
                        block: block_index,
                        position,
                        source,
                        mask,
                        allocation,
                        intervals: &intervals,
                    },
                );
            }
            position = position.saturating_add(1);
        }
        if block.terminator.is_some() {
            position = position.saturating_add(1);
        }
    }
    report
}

#[derive(Clone, Copy)]
struct Hazard<'a> {
    block: usize,
    position: usize,
    source: &'static str,
    mask: ClobberMask,
    allocation: &'a [Option<Reg>],
    intervals: &'a [LiveInterval],
}

fn record_hazards(function: &MirFunction, report: &mut ClobberReport, hazard: Hazard<'_>) {
    for interval in hazard.intervals {
        if interval.start > hazard.position || interval.end <= hazard.position {
            continue;
        }
        let Some(register) = hazard.allocation.get(interval.index).copied().flatten() else {
            continue;
        };
        if !hazard.mask.contains(register) {
            continue;
        }
        let name = register_name(register);
        report.findings.push(ClobberFinding {
            code: "V2-CLOBBER",
            function: function.name.clone(),
            block: hazard.block,
            position: hazard.position,
            register: name,
            detail: format!(
                "vreg {} is live across {source} which clobbers {name}",
                interval.index,
                source = hazard.source
            ),
        });
    }
}

fn clobber_mask(instr: &MirInstr) -> Option<(&'static str, ClobberMask)> {
    match instr {
        MirInstr::Binary {
            op: BinaryOp::Divide | BinaryOp::Remainder,
            ..
        } => Some(("division", ClobberMask::from_registers(&DIVIDE_CLOBBERED))),
        MirInstr::Binary {
            op: BinaryOp::ShiftLeft | BinaryOp::ShiftRight,
            ..
        } => Some((
            "variable shift",
            ClobberMask::from_registers(&SHIFT_CLOBBERED),
        )),
        MirInstr::Call { .. } => Some(("call", ClobberMask::from_registers(&CALLER_CLOBBERED))),
        MirInstr::ReadEvent { .. } => {
            Some(("event read", ClobberMask::from_registers(&CALLER_CLOBBERED)))
        }
        _ => None,
    }
}

pub const fn register_name(reg: Reg) -> &'static str {
    match reg {
        Reg::Rax => "rax",
        Reg::Rcx => "rcx",
        Reg::Rdx => "rdx",
        Reg::Rbx => "rbx",
        Reg::Rsp => "rsp",
        Reg::Rbp => "rbp",
        Reg::Rsi => "rsi",
        Reg::Rdi => "rdi",
        Reg::R8 => "r8",
        Reg::R9 => "r9",
        Reg::R10 => "r10",
        Reg::R11 => "r11",
        Reg::R12 => "r12",
        Reg::R13 => "r13",
        Reg::R14 => "r14",
        Reg::R15 => "r15",
    }
}
