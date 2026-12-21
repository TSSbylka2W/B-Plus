use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_bce_refine::Compare;
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub(super) fn is_compare(op: BinaryOp) -> bool {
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

pub(super) fn block_compares(function: &MirFunction) -> Vec<HashMap<MirVReg, Compare>> {
    function
        .blocks
        .iter()
        .map(|block| {
            let mut map = HashMap::new();
            for instr in &block.instrs {
                match instr {
                    MirInstr::Binary {
                        dest,
                        op,
                        left,
                        right,
                    } if is_compare(*op) || *op == BinaryOp::LogicalAnd => {
                        map.insert(
                            *dest,
                            Compare {
                                op: *op,
                                left: *left,
                                right: *right,
                            },
                        );
                    }
                    MirInstr::Copy { dest, source } => {
                        if let Some(compare) = map.get(source).copied() {
                            map.insert(*dest, compare);
                        } else {
                            map.remove(dest);
                        }
                    }
                    other => {
                        if let Some(dest) = crate::opt::defined_vreg(other) {
                            map.remove(&dest);
                        }
                    }
                }
            }
            map
        })
        .collect()
}
