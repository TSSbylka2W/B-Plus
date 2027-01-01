use bpc_hir::GlobalId;
use bpc_mir::{MirConst, MirInstr, MirProgram, MirVReg};
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

fn i64_ty() -> Ty {
    Ty::Int(IntKind::I64)
}

pub fn collect(program: &MirProgram) -> HashMap<GlobalId, u64> {
    let immutable: Vec<GlobalId> = program
        .globals
        .iter()
        .filter(|global| !global.mutable)
        .map(|global| global.id)
        .collect();
    let mut found: HashMap<GlobalId, Option<u64>> = HashMap::new();
    for function in &program.functions {
        for block in &function.blocks {
            let mut consts: HashMap<MirVReg, u64> = HashMap::new();
            let mut addresses: HashMap<MirVReg, GlobalId> = HashMap::new();
            for instr in &block.instrs {
                match instr {
                    MirInstr::Const {
                        dest,
                        value: MirConst::Int(bits),
                    } => {
                        consts.insert(*dest, *bits);
                    }
                    MirInstr::Copy { dest, source } => {
                        if let Some(bits) = consts.get(source) {
                            consts.insert(*dest, *bits);
                        }
                    }
                    MirInstr::GlobalAddr { dest, global } => {
                        addresses.insert(*dest, *global);
                    }
                    MirInstr::Store { address, value, ty } => {
                        let Some(global) = addresses.get(address) else {
                            continue;
                        };
                        if !immutable.contains(global) {
                            continue;
                        }
                        let candidate = if *ty == i64_ty() {
                            consts.get(value).copied()
                        } else {
                            None
                        };
                        found
                            .entry(*global)
                            .and_modify(|entry| *entry = None)
                            .or_insert(candidate);
                    }
                    _ => {}
                }
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(global, value)| value.map(|bits| (global, bits)))
        .collect()
}

pub fn fold_body(instrs: &[MirInstr], consts: &HashMap<GlobalId, u64>) -> Option<Vec<MirInstr>> {
    let mut addresses: HashMap<MirVReg, GlobalId> = HashMap::new();
    let mut out = Vec::with_capacity(instrs.len());
    for instr in instrs {
        match instr {
            MirInstr::GlobalAddr { dest, global } if consts.contains_key(global) => {
                addresses.insert(*dest, *global);
            }
            MirInstr::Load { dest, address, ty } if addresses.contains_key(address) => {
                if *ty != i64_ty() {
                    return None;
                }
                let global = addresses.get(address)?;
                let bits = *consts.get(global)?;
                out.push(MirInstr::Const {
                    dest: *dest,
                    value: MirConst::Int(bits),
                });
            }
            MirInstr::GlobalAddr { .. } => return None,
            other => out.push(other.clone()),
        }
    }
    Some(out)
}
