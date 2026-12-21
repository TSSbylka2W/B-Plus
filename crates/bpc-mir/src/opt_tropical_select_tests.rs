use crate::ir::{MirConst, MirInstr};
use crate::opt_experimental_support::{binary, constant, int_function, reg};
use crate::opt_tropical::reduce_tropical;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

fn widths(params: usize) -> Vec<Option<(i64, i64)>> {
    vec![None; params]
}

fn select(dest: usize, condition: usize, then_value: usize, else_value: usize) -> MirInstr {
    MirInstr::Select {
        dest: reg(dest),
        condition: reg(condition),
        then_value: reg(then_value),
        else_value: reg(else_value),
    }
}

#[test]
fn tropical_select_min_duplicate_becomes_copy() {
    let mut function = int_function(
        2,
        widths(2),
        5,
        vec![
            binary(2, BinaryOp::Less, 0, 1),
            select(3, 2, 0, 1),
            select(4, 2, 0, 1),
        ],
        reg(4),
    );
    reduce_tropical(&mut function, &HashMap::new());
    let instrs = &function.blocks[0].instrs;
    assert!(matches!(
        instrs[2],
        MirInstr::Copy { dest, source } if dest == reg(4) && source == reg(3)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn tropical_select_distinguishes_swapped_max() {
    let mut function = int_function(
        2,
        widths(2),
        6,
        vec![
            binary(2, BinaryOp::Less, 0, 1),
            select(3, 2, 0, 1),
            binary(4, BinaryOp::Greater, 0, 1),
            select(5, 4, 0, 1),
        ],
        reg(5),
    );
    let map = HashMap::from([(FunctionId::new(0), BuiltinFunction::MinI64)]);
    reduce_tropical(&mut function, &map);
    let instrs = &function.blocks[0].instrs;
    assert!(matches!(
        instrs[1],
        MirInstr::Select { dest, .. } if dest == reg(3)
    ));
    assert!(matches!(
        instrs[3],
        MirInstr::Select { dest, .. } if dest == reg(5)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn tropical_select_constant_pair_folds() {
    let mut function = int_function(
        0,
        widths(0),
        5,
        vec![
            constant(0, 5),
            constant(1, 2),
            binary(2, BinaryOp::Less, 0, 1),
            select(3, 2, 0, 1),
        ],
        reg(3),
    );
    reduce_tropical(&mut function, &HashMap::new());
    let instr = &function.blocks[0].instrs[3];
    assert!(matches!(
        instr,
        MirInstr::Const {
            dest,
            value: MirConst::Int(2)
        } if *dest == reg(3)
    ));
    assert!(crate::verify::verify_one(&function));
}
