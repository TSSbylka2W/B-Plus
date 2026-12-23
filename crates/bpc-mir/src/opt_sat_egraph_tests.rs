use crate::ir::MirInstr;
use crate::opt_egraph::reduce_egraph;
use crate::opt_experimental_support::{binary, constant, int_function, reg, unary_not};
use crate::opt_sat::{SatExpr, synthesize_cegis};
use crate::opt_superopt::reduce_superopt;
use bpc_parser::ast::BinaryOp;

fn widths(params: usize) -> Vec<Option<(i64, i64)>> {
    vec![None; params]
}

#[test]
fn sat_synthesizes_xor_from_partial_truth_table() {
    let target = 0b0000_0110_u32;
    let expr = synthesize_cegis(target, 2, 3).expect("xor exists");
    assert_eq!(expr.signature(2), target);
    assert!(matches!(expr, SatExpr::Binary(BinaryOp::BitXor, _, _)));
    let constant_true = synthesize_cegis(0b0000_1111, 2, 0).expect("constant");
    assert_eq!(constant_true.signature(2), 0b0000_1111);
    assert!(synthesize_cegis(target, 6, 3).is_none());
}

#[test]
fn sat_synthesizes_four_variable_conjunction_of_disjunctions() {
    let a = SatExpr::Var(0);
    let b = SatExpr::Var(1);
    let c = SatExpr::Var(2);
    let d = SatExpr::Var(3);
    let target = SatExpr::Binary(
        BinaryOp::BitOr,
        Box::new(SatExpr::Binary(BinaryOp::BitAnd, Box::new(a), Box::new(b))),
        Box::new(SatExpr::Binary(BinaryOp::BitAnd, Box::new(c), Box::new(d))),
    )
    .signature(4);
    let expr = synthesize_cegis(target, 4, 3).expect("four-variable target exists");
    assert_eq!(expr.signature(4), target);
    assert!(matches!(
        expr,
        SatExpr::Binary(BinaryOp::BitOr | BinaryOp::BitAnd, _, _)
    ));
}

#[test]
fn superopt_replaces_unsimplified_xor_cone() {
    let mut function = int_function(
        2,
        widths(2),
        6,
        vec![
            binary(2, BinaryOp::BitOr, 0, 1),
            binary(3, BinaryOp::BitAnd, 0, 1),
            unary_not(4, 3),
            binary(5, BinaryOp::BitAnd, 2, 4),
        ],
        reg(5),
    );
    reduce_superopt(&mut function);
    let instrs = &function.blocks[0].instrs;
    assert_eq!(instrs.len(), 1);
    assert!(matches!(
        instrs[0],
        MirInstr::Binary {
            dest,
            op: BinaryOp::BitXor,
            left,
            right,
        } if dest == reg(5)
            && ((left == reg(0) && right == reg(1))
                || (left == reg(1) && right == reg(0)))
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn superopt_keeps_irreducible_bitwise_cone() {
    let mut function = int_function(
        3,
        widths(3),
        5,
        vec![
            binary(3, BinaryOp::BitAnd, 0, 1),
            binary(4, BinaryOp::BitXor, 3, 2),
        ],
        reg(4),
    );
    let before = function.blocks[0].instrs.clone();
    reduce_superopt(&mut function);
    assert_eq!(function.blocks[0].instrs, before);
}

#[test]
fn egraph_folds_constant_identities_in_slice() {
    let mut function = int_function(
        1,
        widths(1),
        5,
        vec![
            constant(2, 0),
            binary(3, BinaryOp::Add, 0, 2),
            binary(4, BinaryOp::Multiply, 3, 2),
        ],
        reg(4),
    );
    reduce_egraph(&mut function);
    let instrs = &function.blocks[0].instrs;
    assert_eq!(instrs.len(), 1);
    assert!(matches!(
        instrs[0],
        MirInstr::Const { dest, .. } if dest == reg(4)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn egraph_collapses_redundant_chain_to_copy() {
    let mut function = int_function(
        1,
        widths(1),
        5,
        vec![
            constant(2, 0),
            binary(3, BinaryOp::Add, 0, 2),
            binary(4, BinaryOp::Subtract, 3, 2),
        ],
        reg(4),
    );
    reduce_egraph(&mut function);
    let instrs = &function.blocks[0].instrs;
    assert_eq!(instrs.len(), 1);
    assert!(matches!(
        instrs[0],
        MirInstr::Copy { dest, source } if dest == reg(4) && source == reg(0)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn egraph_leaves_non_simplifiable_slice_intact() {
    let mut function = int_function(
        2,
        widths(2),
        4,
        vec![
            binary(2, BinaryOp::Add, 0, 1),
            binary(3, BinaryOp::BitXor, 2, 1),
        ],
        reg(3),
    );
    let before = function.blocks[0].instrs.clone();
    reduce_egraph(&mut function);
    assert_eq!(function.blocks[0].instrs, before);
}
