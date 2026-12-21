use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr};
use crate::opt_conv_fft::reduce_conv_fft;
use crate::opt_dual_numbers::reduce_dual_products;
use crate::opt_experimental_support::{binary, constant, int_function, reg};
use crate::opt_tropical::reduce_tropical;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

fn widths(params: usize) -> Vec<Option<(i64, i64)>> {
    vec![None; params]
}

fn call_function(instrs: Vec<MirInstr>, vregs: usize, ret: MirVReg) -> crate::ir::MirFunction {
    int_function(2, widths(2), vregs, instrs, ret)
}

fn func_addr(dest: usize, id: usize) -> MirInstr {
    MirInstr::FuncAddr {
        dest: reg(dest),
        function: FunctionId::new(id),
    }
}

fn call(dest: usize, callee: usize, args: Vec<usize>) -> MirInstr {
    MirInstr::Call {
        dest: Some(reg(dest)),
        callee: reg(callee),
        args: args.into_iter().map(reg).collect(),
        sret: None,
    }
}

fn builtins(id: usize, function: BuiltinFunction) -> HashMap<FunctionId, BuiltinFunction> {
    HashMap::from([(FunctionId::new(id), function)])
}

#[test]
fn tropical_idempotent_min_becomes_copy() {
    let mut function = call_function(vec![func_addr(2, 0), call(3, 2, vec![0, 0])], 4, reg(3));
    let map = builtins(0, BuiltinFunction::MinI64);
    reduce_tropical(&mut function, &map);
    assert!(matches!(
        function.blocks[0].instrs[1],
        MirInstr::Copy { dest, source } if dest == reg(3) && source == reg(0)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn tropical_constant_fold_and_absorption() {
    let mut function = call_function(
        vec![
            func_addr(2, 0),
            func_addr(3, 1),
            constant(4, 7),
            constant(5, 3),
            call(6, 2, vec![4, 5]),
            call(7, 3, vec![0, 0]),
            call(8, 3, vec![0, 6]),
        ],
        9,
        reg(8),
    );
    let mut map = builtins(0, BuiltinFunction::MinI64);
    map.insert(FunctionId::new(1), BuiltinFunction::MaxI64);
    reduce_tropical(&mut function, &map);
    let instrs = &function.blocks[0].instrs;
    assert!(matches!(
        instrs[4],
        MirInstr::Const {
            dest,
            value: MirConst::Int(3)
        } if dest == reg(6)
    ));
    assert!(matches!(
        instrs[5],
        MirInstr::Copy { dest, source } if dest == reg(7) && source == reg(0)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn tropical_deduplicates_repeated_calls() {
    let mut function = call_function(
        vec![
            func_addr(2, 0),
            call(3, 2, vec![0, 1]),
            call(4, 2, vec![1, 0]),
        ],
        5,
        reg(4),
    );
    let map = builtins(0, BuiltinFunction::MaxI64);
    reduce_tropical(&mut function, &map);
    let instrs = &function.blocks[0].instrs;
    assert!(matches!(
        instrs[2],
        MirInstr::Copy { dest, source } if dest == reg(4) && source == reg(3)
    ));
    assert!(crate::verify::verify_one(&function));
}

fn conv_function() -> crate::ir::MirFunction {
    let mut instrs = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            instrs.push(binary(8 + i * 4 + j, BinaryOp::Multiply, i, 4 + j));
        }
    }
    for d in 0..4 {
        let p0 = 8 + d;
        let p1 = 8 + 4 + (d + 3) % 4;
        let p2 = 8 + 2 * 4 + (d + 2) % 4;
        let p3 = 8 + 3 * 4 + (d + 1) % 4;
        instrs.push(binary(24 + d * 2, BinaryOp::Add, p0, p1));
        instrs.push(binary(25 + d * 2, BinaryOp::Add, p2, p3));
        instrs.push(binary(32 + d, BinaryOp::Add, 24 + d * 2, 25 + d * 2));
    }
    instrs.push(binary(36, BinaryOp::Add, 32, 33));
    instrs.push(binary(37, BinaryOp::Add, 36, 34));
    instrs.push(binary(38, BinaryOp::Add, 37, 35));
    int_function(8, vec![Some((-100, 100)); 8], 39, instrs, reg(38))
}

fn multiply_count(function: &crate::ir::MirFunction) -> usize {
    function.blocks[0]
        .instrs
        .iter()
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: BinaryOp::Multiply,
                    ..
                }
            )
        })
        .count()
}

fn eval(function: &crate::ir::MirFunction, params: &[i64]) -> i64 {
    let mut values = vec![0_i64; function.vregs.len()];
    values[..params.len()].copy_from_slice(params);
    for instr in &function.blocks[0].instrs {
        match instr {
            MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } => values[dest.index()] = bits.cast_signed(),
            MirInstr::Copy { dest, source } => {
                values[dest.index()] = values[source.index()];
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                let left = values[left.index()];
                let right = values[right.index()];
                values[dest.index()] = match op {
                    BinaryOp::Add => left.wrapping_add(right),
                    BinaryOp::Subtract => left.wrapping_sub(right),
                    BinaryOp::Multiply => left.wrapping_mul(right),
                    BinaryOp::ShiftRight => {
                        u32::try_from(right).map_or(left, |amount| left.wrapping_shr(amount))
                    }
                    _ => panic!("unexpected op"),
                };
            }
            _ => panic!("unexpected instr"),
        }
    }
    match function.blocks[0].terminator {
        Some(crate::ir::MirTerminator::Return(Some(ret))) => values[ret.index()],
        _ => panic!("unexpected terminator"),
    }
}

#[test]
fn conv_fft_rewrites_four_outputs_with_five_multiplies() {
    let inputs = [
        1, 2, 3, 4, 5, 6, 7, 8, 2, 0, 1, 3, 4, 5, 0, 2, -7, 9, 11, -13, 17, -19, 23, -29,
    ];
    let mut original = conv_function();
    reduce_conv_fft(&mut original);
    assert_eq!(multiply_count(&original), 5);
    assert!(crate::verify::verify_one(&original));
    assert_eq!(eval(&original, &[1, 2, 3, 4, 5, 6, 7, 8]), 260);
    assert_eq!(eval(&original, &[2, 0, 1, 3, 4, 5, 0, 2]), 66);
    let mut original_unbounded = conv_function();
    original_unbounded.param_ranges = vec![None; 8];
    let expected: Vec<i64> = inputs
        .chunks(8)
        .map(|chunk| eval(&original_unbounded, chunk))
        .collect();
    for (chunk, want) in inputs.chunks(8).zip(expected) {
        assert_eq!(eval(&original, chunk), want, "input {chunk:?}");
    }
    assert_eq!(
        eval(&original, &[100, -100, 100, -100, 100, -100, 100, -100]),
        eval(
            &original_unbounded,
            &[100, -100, 100, -100, 100, -100, 100, -100]
        )
    );
    let mut again = original.clone();
    reduce_conv_fft(&mut again);
    assert_eq!(again.blocks[0].instrs, original.blocks[0].instrs);
}

#[test]
fn conv_fft_requires_bounded_inputs() {
    let mut function = conv_function();
    function.param_ranges = vec![None; 8];
    let before = function.blocks[0].instrs.clone();
    reduce_conv_fft(&mut function);
    assert_eq!(function.blocks[0].instrs, before);
    assert_eq!(multiply_count(&function), 16);
}

#[test]
fn dual_zero_product_collapses_to_copy() {
    let mut function = int_function(
        3,
        widths(3),
        7,
        vec![
            constant(3, 0),
            binary(4, BinaryOp::Multiply, 0, 3),
            binary(5, BinaryOp::Multiply, 1, 2),
            binary(6, BinaryOp::Add, 4, 5),
        ],
        reg(6),
    );
    reduce_dual_products(&mut function);
    let instrs = &function.blocks[0].instrs;
    assert_eq!(instrs.len(), 3);
    assert!(matches!(
        instrs[2],
        MirInstr::Copy { dest, source } if dest == reg(6) && source == reg(5)
    ));
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn dual_reuses_earlier_equal_product() {
    let mut function = int_function(
        4,
        widths(4),
        8,
        vec![
            binary(4, BinaryOp::Multiply, 0, 1),
            binary(5, BinaryOp::Multiply, 0, 1),
            binary(6, BinaryOp::Multiply, 2, 3),
            binary(7, BinaryOp::Add, 5, 6),
        ],
        reg(7),
    );
    reduce_dual_products(&mut function);
    let instrs = &function.blocks[0].instrs;
    assert_eq!(instrs.len(), 3);
    assert!(matches!(
        instrs[2],
        MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left,
            right,
        } if dest == reg(7) && left == reg(4) && right == reg(6)
    ));
    assert!(crate::verify::verify_one(&function));
}
