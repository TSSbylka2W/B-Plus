use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_range::{Range, get, transfer_instr};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub fn fold_proven_branches(function: &mut MirFunction) {
    let states = crate::opt_bce::range_states(function);
    for (block_index, block) in function.blocks.iter_mut().enumerate() {
        let Some(mut state) = states.get(block_index).cloned().flatten() else {
            continue;
        };
        let mut known: HashMap<MirVReg, Option<bool>> = HashMap::new();
        for instr in &block.instrs {
            match instr {
                MirInstr::Binary {
                    dest,
                    op,
                    left,
                    right,
                } if is_compare(*op) => {
                    let value = truth(*op, get(&state, *left), get(&state, *right), left == right);
                    known.insert(*dest, value);
                }
                MirInstr::Copy { dest, source } => {
                    let value = known.get(source).copied().flatten();
                    known.insert(*dest, value);
                }
                _ => {
                    if let Some(dest) = crate::opt::defined_vreg(instr) {
                        known.remove(&dest);
                    }
                }
            }
            transfer_instr(instr, &mut state);
        }
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.clone()
        else {
            continue;
        };
        let outcome = known
            .get(&condition)
            .copied()
            .flatten()
            .or_else(|| truth_from_range(get(&state, condition)));
        let Some(taken) = outcome else {
            continue;
        };
        let target = if taken { then_block } else { else_block };
        block.terminator = Some(MirTerminator::Goto(target));
    }
}

fn is_compare(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}

fn truth_from_range(range: Range) -> Option<bool> {
    if range.lo == 0 && range.hi == 0 {
        Some(false)
    } else if range.lo > 0 || range.hi < 0 {
        Some(true)
    } else {
        None
    }
}

fn truth(op: BinaryOp, left: Range, right: Range, same: bool) -> Option<bool> {
    if same {
        return match op {
            BinaryOp::Equal | BinaryOp::LessEqual | BinaryOp::GreaterEqual => Some(true),
            BinaryOp::NotEqual | BinaryOp::Less | BinaryOp::Greater => Some(false),
            _ => None,
        };
    }
    match op {
        BinaryOp::Less => {
            if left.hi < right.lo {
                Some(true)
            } else if left.lo >= right.hi {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::LessEqual => {
            if left.hi <= right.lo {
                Some(true)
            } else if left.lo > right.hi {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::Greater => {
            if left.lo > right.hi {
                Some(true)
            } else if left.hi <= right.lo {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::GreaterEqual => {
            if left.lo >= right.hi {
                Some(true)
            } else if left.hi < right.lo {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::Equal => {
            if left.lo == left.hi && right.lo == right.hi && left.lo == right.lo {
                Some(true)
            } else if left.hi < right.lo || right.hi < left.lo {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::NotEqual => {
            if left.hi < right.lo || right.hi < left.lo {
                Some(true)
            } else if left.lo == left.hi && right.lo == right.hi && left.lo == right.lo {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}
