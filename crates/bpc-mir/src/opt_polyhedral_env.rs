use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_polyhedral_affine::Affine;
use bpc_hir::GlobalId;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::HashMap;

const MAX_PASSES: usize = 8;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Root {
    Slot(MirSlotId),
    Global(GlobalId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Address {
    pub root: Root,
    pub offset: Affine,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Access {
    pub root: Root,
    pub offset: Affine,
    pub width: i128,
    pub write: bool,
}

#[derive(Default)]
pub struct AffineEnv {
    affine: HashMap<MirVReg, Affine>,
    addresses: HashMap<MirVReg, Address>,
}

enum Local {
    Value(Affine),
    Address(Address),
}

impl AffineEnv {
    pub fn build(function: &MirFunction, indices: &HashMap<MirVReg, u32>) -> Self {
        let mut env = Self::default();
        for (reg, level) in indices {
            env.affine.insert(*reg, Affine::index(*level));
        }
        let counts = definition_counts(function);
        for &param in &function.params {
            if counts.get(param.index()).copied() == Some(0) {
                env.affine.insert(param, Affine::invariant(param));
            }
        }
        for _ in 0..MAX_PASSES {
            let mut changed = false;
            for block in &function.blocks {
                for instr in &block.instrs {
                    if apply(instr, &mut env, &counts, indices) {
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        env
    }

    pub fn value(&self, reg: MirVReg) -> Option<&Affine> {
        self.affine.get(&reg)
    }

    pub fn address(&self, reg: MirVReg) -> Option<&Address> {
        self.addresses.get(&reg)
    }
}

fn definition_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr)
                && let Some(slot) = counts.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

fn apply(
    instr: &MirInstr,
    env: &mut AffineEnv,
    counts: &[u32],
    indices: &HashMap<MirVReg, u32>,
) -> bool {
    let Some(dest) = defined_vreg(instr) else {
        return false;
    };
    if indices.contains_key(&dest) {
        return false;
    }
    if counts.get(dest.index()).copied() != Some(1) {
        return false;
    }
    let local = evaluate(instr, env);
    store(env, dest, local)
}

fn evaluate(instr: &MirInstr, env: &AffineEnv) -> Option<Local> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(Local::Value(Affine::constant(i128::from(
            i64::from_ne_bytes(bits.to_ne_bytes()),
        )))),
        MirInstr::Copy { source, .. } => copy_local(env, *source),
        MirInstr::Binary {
            op, left, right, ..
        } => binary_local(*op, env, *left, *right),
        MirInstr::Unary {
            op: UnaryOp::Negate,
            operand,
            ..
        } => Some(Local::Value(env.value(*operand)?.scale(-1)?)),
        MirInstr::SlotAddr { slot, .. } => Some(Local::Address(Address {
            root: Root::Slot(*slot),
            offset: Affine::constant(0),
        })),
        MirInstr::GlobalAddr { global, .. } => Some(Local::Address(Address {
            root: Root::Global(*global),
            offset: Affine::constant(0),
        })),
        MirInstr::Offset { base, bytes, .. } => {
            let address = env.address(*base)?;
            let offset = address.offset.add(&Affine::constant(i128::from(*bytes)))?;
            Some(Local::Address(Address {
                root: address.root,
                offset,
            }))
        }
        MirInstr::Index {
            base, index, scale, ..
        } => {
            let address = env.address(*base)?;
            let value = env.value(*index)?;
            let scaled = value.scale(i128::from(*scale))?;
            let offset = address.offset.add(&scaled)?;
            Some(Local::Address(Address {
                root: address.root,
                offset,
            }))
        }
        _ => None,
    }
}

fn copy_local(env: &AffineEnv, source: MirVReg) -> Option<Local> {
    if let Some(value) = env.value(source) {
        return Some(Local::Value(value.clone()));
    }
    env.address(source)
        .map(|address| Local::Address(address.clone()))
}

fn binary_local(op: BinaryOp, env: &AffineEnv, left: MirVReg, right: MirVReg) -> Option<Local> {
    let left_value = env.value(left)?;
    let right_value = env.value(right);
    let result = match op {
        BinaryOp::Add => left_value.add(right_value?)?,
        BinaryOp::Subtract => left_value.subtract(right_value?)?,
        BinaryOp::Multiply => multiply(left_value, right_value?)?,
        _ => return None,
    };
    Some(Local::Value(result))
}

fn multiply(left: &Affine, right: &Affine) -> Option<Affine> {
    if let Some(factor) = left.as_constant() {
        return right.scale(factor);
    }
    if let Some(factor) = right.as_constant() {
        return left.scale(factor);
    }
    None
}

fn store(env: &mut AffineEnv, dest: MirVReg, local: Option<Local>) -> bool {
    match local {
        Some(Local::Value(value)) => {
            let changed = env.value(dest) != Some(&value) || env.addresses.contains_key(&dest);
            env.addresses.remove(&dest);
            env.affine.insert(dest, value);
            changed
        }
        Some(Local::Address(address)) => {
            let changed = env.address(dest) != Some(&address) || env.affine.contains_key(&dest);
            env.affine.remove(&dest);
            env.addresses.insert(dest, address);
            changed
        }
        None => env.affine.remove(&dest).is_some() || env.addresses.remove(&dest).is_some(),
    }
}
