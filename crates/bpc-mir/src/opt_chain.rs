use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_range::{Range, get, transfer_instr};
use std::collections::HashMap;

pub fn simplify_address_chains(function: &mut MirFunction) {
    let states = crate::opt_bce::range_states(function);
    for (block_index, block) in function.blocks.iter_mut().enumerate() {
        let mut state = states.get(block_index).cloned().flatten();
        let mut offsets: HashMap<MirVReg, (MirVReg, i64)> = HashMap::new();
        let mut zero: HashMap<MirVReg, bool> = HashMap::new();
        let mut kept = Vec::with_capacity(block.instrs.len());
        for mut instr in block.instrs.drain(..) {
            match &mut instr {
                MirInstr::Copy { dest, source } => {
                    if let Some(value) = offsets.get(source).copied() {
                        offsets.insert(*dest, value);
                    } else {
                        offsets.remove(dest);
                    }
                    let is_zero = zero.get(source).copied().unwrap_or(false);
                    zero.insert(*dest, is_zero);
                }
                MirInstr::Offset { dest, base, bytes } => {
                    if *bytes == 0 {
                        let dest = *dest;
                        let base = *base;
                        instr = MirInstr::Copy { dest, source: base };
                        if let Some(value) = offsets.get(&base).copied() {
                            offsets.insert(dest, value);
                        } else {
                            offsets.remove(&dest);
                        }
                        let is_zero = zero.get(&base).copied().unwrap_or(false);
                        zero.insert(dest, is_zero);
                    } else {
                        let (origin, previous) = offsets.get(base).copied().unwrap_or((*base, 0));
                        if let Some(total) = previous.checked_add(*bytes) {
                            if total == 0 {
                                let dest = *dest;
                                instr = MirInstr::Copy {
                                    dest,
                                    source: origin,
                                };
                                offsets.remove(&dest);
                                zero.insert(dest, false);
                            } else {
                                *base = origin;
                                *bytes = total;
                                offsets.insert(*dest, (origin, total));
                                zero.insert(*dest, false);
                            }
                        } else {
                            offsets.remove(dest);
                            zero.insert(*dest, false);
                        }
                    }
                }
                MirInstr::Index {
                    dest,
                    base,
                    index,
                    scale,
                } => {
                    let index_zero = *scale == 0
                        || zero.get(index).copied().unwrap_or(false)
                        || state
                            .as_ref()
                            .is_some_and(|state| is_zero(get(state, *index)));
                    if index_zero {
                        let dest = *dest;
                        let base = *base;
                        instr = MirInstr::Copy { dest, source: base };
                        offsets.remove(&dest);
                        zero.insert(dest, false);
                    } else {
                        offsets.remove(dest);
                        zero.insert(*dest, false);
                    }
                }
                other => {
                    if let Some(dest) = crate::opt::defined_vreg(other) {
                        offsets.remove(&dest);
                        zero.insert(dest, false);
                    }
                }
            }
            if let Some(state) = state.as_mut() {
                transfer_instr(&instr, state);
            }
            kept.push(instr);
        }
        block.instrs = kept;
    }
}

fn is_zero(range: Range) -> bool {
    range.lo == 0 && range.hi == 0
}
