use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirProgram};
use crate::opt::defined_vreg;
use crate::opt_string_cfg::{collect_instr_uses, successors, term_uses};
use crate::verify_system::{Axis, AxisFinding, AxisReport};
use std::collections::VecDeque;

pub const MASK_BITS: usize = 256;
const WORDS: usize = MASK_BITS / 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mask256 {
    words: [u64; WORDS],
}

impl Mask256 {
    pub const fn empty() -> Self {
        Self { words: [0; WORDS] }
    }

    pub const fn full() -> Self {
        Self {
            words: [u64::MAX; WORDS],
        }
    }

    pub fn set(&mut self, index: usize) {
        if index < MASK_BITS {
            self.words[index / 64] |= 1_u64 << (index % 64);
        }
    }

    pub fn contains(self, index: usize) -> bool {
        index >= MASK_BITS || (self.words[index / 64] >> (index % 64)) & 1 != 0
    }

    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        let mut words = [0_u64; WORDS];
        for (slot, (left, right)) in words.iter_mut().zip(self.words.iter().zip(other.words)) {
            *slot = left & right;
        }
        Self { words }
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let mut words = [0_u64; WORDS];
        for (slot, (left, right)) in words.iter_mut().zip(self.words.iter().zip(other.words)) {
            *slot = left | right;
        }
        Self { words }
    }

    pub fn count(self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }
}

struct Chunk {
    base: usize,
}

impl Chunk {
    fn new(base: usize) -> Self {
        Self { base }
    }

    fn local(&self, reg: MirVReg) -> Option<usize> {
        let absolute = reg.index();
        let local = absolute.checked_sub(self.base)?;
        (local < MASK_BITS).then_some(local)
    }

    fn initial(&self, function: &MirFunction) -> Vec<Mask256> {
        let mut mask = Mask256::empty();
        for reg in function.params.iter().copied().chain(function.sret) {
            if let Some(local) = self.local(reg) {
                mask.set(local);
            }
        }
        let mut states = vec![Mask256::full(); function.blocks.len()];
        if let Some(entry) = states.get_mut(function.entry.index()) {
            *entry = mask;
        }
        states
    }
}

pub fn verify_program(program: &MirProgram) -> AxisReport {
    let mut report = AxisReport::new(Axis::Taint, 0, "must-defined bitset taint matrix [u64; 4]");
    for function in &program.functions {
        verify_function(function, &mut report);
    }
    report
}

fn verify_function(function: &MirFunction, report: &mut AxisReport) {
    let vars = function.vregs.len();
    let chunks = vars.div_ceil(MASK_BITS);
    for chunk_index in 0..chunks {
        let chunk = Chunk::new(chunk_index * MASK_BITS);
        let states = solve_chunk(function, &chunk);
        inspect_chunk(function, &chunk, &states, report);
    }
}

fn solve_chunk(function: &MirFunction, chunk: &Chunk) -> Vec<Mask256> {
    let blocks = function.blocks.len();
    let succs = successors(function);
    let reachable = reachable_blocks(function, &succs);
    let mut states = chunk.initial(function);
    for (index, state) in states.iter_mut().enumerate() {
        if index != function.entry.index() && !reachable.get(index).copied().unwrap_or(false) {
            *state = Mask256::empty();
        }
    }
    let mut queued = vec![false; blocks];
    let mut work = VecDeque::new();
    let entry = function.entry.index();
    if entry < blocks {
        queued[entry] = true;
        work.push_back(entry);
    }
    while let Some(index) = work.pop_front() {
        if let Some(mark) = queued.get_mut(index) {
            *mark = false;
        }
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        let mut outgoing = states.get(index).copied().unwrap_or_else(Mask256::empty);
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr)
                && let Some(local) = chunk.local(dest)
            {
                outgoing.set(local);
            }
        }
        for &target in succs.get(index).map_or(&[][..], Vec::as_slice) {
            if !reachable.get(target).copied().unwrap_or(false) {
                continue;
            }
            let Some(slot) = states.get_mut(target) else {
                continue;
            };
            let merged = slot.intersect(outgoing);
            if merged != *slot {
                *slot = merged;
                if let Some(mark) = queued.get_mut(target)
                    && !*mark
                {
                    *mark = true;
                    work.push_back(target);
                }
            }
        }
    }
    states
}

fn reachable_blocks(function: &MirFunction, succs: &[Vec<usize>]) -> Vec<bool> {
    let mut reachable = vec![false; function.blocks.len()];
    let mut stack = vec![function.entry.index()];
    while let Some(index) = stack.pop() {
        let Some(slot) = reachable.get_mut(index) else {
            continue;
        };
        if *slot {
            continue;
        }
        *slot = true;
        if let Some(next) = succs.get(index) {
            stack.extend(next.iter().copied());
        }
    }
    reachable
}

fn inspect_chunk(
    function: &MirFunction,
    chunk: &Chunk,
    states: &[Mask256],
    report: &mut AxisReport,
) {
    let succs = successors(function);
    let reachable = reachable_blocks(function, &succs);
    for (block_index, block) in function.blocks.iter().enumerate() {
        if !reachable.get(block_index).copied().unwrap_or(false) {
            continue;
        }
        let mut defined = states
            .get(block_index)
            .copied()
            .unwrap_or_else(Mask256::empty);
        let mut uses = Vec::new();
        for instr in &block.instrs {
            report.checked = report.checked.saturating_add(1);
            uses.clear();
            collect_instr_uses(instr, &mut uses);
            check_uses(function, block_index, &uses, chunk, defined, report);
            if let Some(dest) = defined_vreg(instr)
                && let Some(local) = chunk.local(dest)
            {
                defined.set(local);
            }
        }
        uses.clear();
        uses.extend(term_uses(block.terminator.as_ref()));
        check_uses(function, block_index, &uses, chunk, defined, report);
    }
}

fn check_uses(
    function: &MirFunction,
    block: usize,
    uses: &[MirVReg],
    chunk: &Chunk,
    defined: Mask256,
    report: &mut AxisReport,
) {
    let mut reported = Mask256::empty();
    for &reg in uses {
        let Some(local) = chunk.local(reg) else {
            continue;
        };
        if !defined.contains(local) && !reported.contains(local) {
            reported.set(local);
            report.push(AxisFinding::new(
                "V2-READ-BEFORE-INIT",
                &function.name,
                Some(block),
                format!("vreg {} may be read before initialization", reg.index()),
            ));
        }
    }
}
