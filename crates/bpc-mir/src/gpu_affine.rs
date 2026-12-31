use crate::gpu_call::GpuCalls;
use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use bpc_hir::BuiltinFunction;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const THREAD_X: u32 = 0;
pub const THREAD_Y: u32 = 1;
pub const THREAD_Z: u32 = 2;
pub const GLOBAL_ID: u32 = 3;
const SYMBOL_BASE: u32 = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Affine {
    pub terms: BTreeMap<u32, i64>,
    pub constant: i64,
}

impl Affine {
    pub fn constant(value: i64) -> Self {
        Self {
            terms: BTreeMap::new(),
            constant: value,
        }
    }

    fn symbol(key: u32) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(key, 1);
        Self { terms, constant: 0 }
    }

    fn add(&self, other: &Self) -> Option<Self> {
        let mut terms = self.terms.clone();
        for (key, value) in &other.terms {
            let sum = terms.get(key).copied().unwrap_or(0).checked_add(*value)?;
            if sum == 0 {
                terms.remove(key);
            } else {
                terms.insert(*key, sum);
            }
        }
        Some(Self {
            terms,
            constant: self.constant.checked_add(other.constant)?,
        })
    }

    fn subtract(&self, other: &Self) -> Option<Self> {
        let mut terms = self.terms.clone();
        for (key, value) in &other.terms {
            let difference = terms
                .get(key)
                .copied()
                .unwrap_or(0)
                .checked_sub(*value)?;
            if difference == 0 {
                terms.remove(key);
            } else {
                terms.insert(*key, difference);
            }
        }
        Some(Self {
            terms,
            constant: self.constant.checked_sub(other.constant)?,
        })
    }

    fn scale(&self, factor: i64) -> Option<Self> {
        let mut terms = BTreeMap::new();
        for (key, value) in &self.terms {
            let scaled = value.checked_mul(factor)?;
            if scaled != 0 {
                terms.insert(*key, scaled);
            }
        }
        Some(Self {
            terms,
            constant: self.constant.checked_mul(factor)?,
        })
    }

    fn offset(&self, delta: i64) -> Option<Self> {
        Some(Self {
            terms: self.terms.clone(),
            constant: self.constant.checked_add(delta)?,
        })
    }

    pub fn has_thread(&self) -> bool {
        self.terms.keys().any(|key| *key <= GLOBAL_ID)
    }
}

#[derive(Clone, Default, Eq, PartialEq)]
pub struct State {
    pub values: HashMap<MirVReg, Affine>,
    pub shared: HashSet<MirVReg>,
}

impl State {
    pub fn initial(function: &MirFunction) -> Self {
        let mut state = Self::default();
        for param in &function.params {
            if let Ok(index) = u32::try_from(param.index()) {
                state
                    .values
                    .insert(*param, Affine::symbol(SYMBOL_BASE + index));
            }
        }
        if let Some(sret) = function.sret {
            state.values.insert(sret, Affine::constant(0));
        }
        state
    }
}

pub fn transfer_block(
    function: &MirFunction,
    index: usize,
    input: &State,
    calls: &GpuCalls<'_>,
) -> State {
    let mut state = input.clone();
    let Some(block) = function.blocks.get(index) else {
        return state;
    };
    for instr in &block.instrs {
        transfer_instr(instr, &mut state, calls);
    }
    state
}

pub fn transfer_instr(instr: &MirInstr, state: &mut State, calls: &GpuCalls<'_>) {
    let Some(dest) = crate::opt::defined_vreg(instr) else {
        return;
    };
    let shared = shared_result(instr, state, calls);
    let value = value_result(instr, state, calls);
    if let Some(value) = value {
        state.values.insert(dest, value);
    } else {
        state.values.remove(&dest);
    }
    if shared {
        state.shared.insert(dest);
    } else {
        state.shared.remove(&dest);
    }
}

fn shared_result(instr: &MirInstr, state: &State, calls: &GpuCalls<'_>) -> bool {
    match instr {
        MirInstr::Copy { source, .. } | MirInstr::Cast { operand: source, .. } => {
            state.shared.contains(source)
        }
        MirInstr::Offset { base, .. } | MirInstr::Index { base, .. } => state.shared.contains(base),
        MirInstr::Call { callee, .. } => {
            calls.at(*callee) == Some(BuiltinFunction::GpuSharedBase)
        }
        _ => false,
    }
}

fn value_result(instr: &MirInstr, state: &State, calls: &GpuCalls<'_>) -> Option<Affine> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(Affine::constant((*bits).cast_signed())),
        MirInstr::Copy { source, .. } | MirInstr::Cast { operand: source, .. } => {
            state.values.get(source).cloned()
        }
        MirInstr::Offset { base, bytes, .. } => state.values.get(base)?.offset(*bytes),
        MirInstr::Index {
            base,
            index,
            scale,
            ..
        } => {
            let base = state.values.get(base)?;
            let index = state.values.get(index)?;
            base.add(&index.scale(i64::from(*scale))?)
        }
        MirInstr::Unary {
            op: UnaryOp::Negate,
            operand,
            ..
        } => state.values.get(operand)?.scale(-1),
        MirInstr::Binary {
            op,
            left,
            right,
            ..
        } => binary_value(*op, state.values.get(left)?, state.values.get(right)?),
        MirInstr::Call { callee, .. } => call_value(calls.at(*callee)?),
        MirInstr::SlotAddr { .. } | MirInstr::GlobalAddr { .. } | MirInstr::FuncAddr { .. } => {
            Some(Affine::constant(0))
        }
        MirInstr::Load { dest, address, .. } => {
            let address_value = state.values.get(address)?;
            if address_value.has_thread() {
                None
            } else {
                let index = u32::try_from(dest.index()).ok()?;
                Some(Affine::symbol(SYMBOL_BASE + index))
            }
        }
        _ => None,
    }
}

fn binary_value(op: BinaryOp, left: &Affine, right: &Affine) -> Option<Affine> {
    match op {
        BinaryOp::Add => left.add(right),
        BinaryOp::Subtract => left.subtract(right),
        BinaryOp::Multiply => {
            if right.terms.is_empty() {
                left.scale(right.constant)
            } else if left.terms.is_empty() {
                right.scale(left.constant)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn call_value(kind: BuiltinFunction) -> Option<Affine> {
    match kind {
        BuiltinFunction::GpuThreadX => Some(Affine::symbol(THREAD_X)),
        BuiltinFunction::GpuThreadY => Some(Affine::symbol(THREAD_Y)),
        BuiltinFunction::GpuThreadZ => Some(Affine::symbol(THREAD_Z)),
        BuiltinFunction::GpuGlobalId => Some(Affine::symbol(GLOBAL_ID)),
        BuiltinFunction::GpuSharedBase => Some(Affine::constant(0)),
        BuiltinFunction::GpuBlockX => Some(Affine::symbol(10)),
        BuiltinFunction::GpuBlockY => Some(Affine::symbol(11)),
        BuiltinFunction::GpuBlockZ => Some(Affine::symbol(12)),
        BuiltinFunction::GpuBlockDimX => Some(Affine::symbol(13)),
        BuiltinFunction::GpuBlockDimY => Some(Affine::symbol(14)),
        BuiltinFunction::GpuBlockDimZ => Some(Affine::symbol(15)),
        BuiltinFunction::GpuGridDimX => Some(Affine::symbol(16)),
        BuiltinFunction::GpuGridDimY => Some(Affine::symbol(17)),
        BuiltinFunction::GpuGridDimZ => Some(Affine::symbol(18)),
        _ => None,
    }
}
