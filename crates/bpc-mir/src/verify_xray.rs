use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_galois_sparse::solve;
use crate::opt_lattice::Fact;
use crate::opt_lattice_sparse::{Scratch, transfer_instr};
use crate::verify_system::{Axis, AxisFinding, AxisReport};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

pub fn verify_program(program: &MirProgram) -> AxisReport {
    let mut report = AxisReport::new(
        Axis::Xray,
        0,
        "Interval x KnownBits abstract interpretation",
    );
    for function in &program.functions {
        verify_function(function, &mut report);
    }
    if report.checked == 0 {
        report.summary.push_str("; no supported function bodies");
    }
    report
}

fn verify_function(function: &MirFunction, report: &mut AxisReport) {
    let Some(solution) = solve(function) else {
        return;
    };
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut scratch = Scratch::new(function.vregs.len());
    for (block_index, block) in function.blocks.iter().enumerate() {
        let Some(live) = solution.live.live_list.get(block_index) else {
            continue;
        };
        let Some(state) = solution.states.get(block_index).and_then(Option::as_ref) else {
            continue;
        };
        scratch.load(live, state);
        for instr in &block.instrs {
            report.checked = report.checked.saturating_add(1);
            inspect_instr(function, block_index, instr, &scratch, &types, report);
            transfer_instr(instr, &mut scratch, &types);
        }
    }
}

fn inspect_instr(
    function: &MirFunction,
    block: usize,
    instr: &MirInstr,
    scratch: &Scratch,
    types: &[Ty],
    report: &mut AxisReport,
) {
    match instr {
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let left_fact = scratch.get(*left);
            let right_fact = scratch.get(*right);
            let left_ty = value_type(types, *left);
            inspect_binary(
                function, block, *op, left_fact, right_fact, &left_ty, report,
            );
            let _ = dest;
        }
        MirInstr::Unary { op, operand, .. } => {
            inspect_unary(function, block, *op, scratch.get(*operand), report);
        }
        MirInstr::Cast {
            operand, target, ..
        } => {
            let source_ty = value_type(types, *operand);
            inspect_cast(
                function,
                block,
                scratch.get(*operand),
                &source_ty,
                target,
                report,
            );
        }
        _ => {}
    }
}

fn value_type(types: &[Ty], reg: MirVReg) -> Ty {
    types.get(reg.index()).cloned().unwrap_or(Ty::Any)
}

fn inspect_binary(
    function: &MirFunction,
    block: usize,
    op: BinaryOp,
    left: Fact,
    right: Fact,
    left_ty: &Ty,
    report: &mut AxisReport,
) {
    match op {
        BinaryOp::Divide | BinaryOp::Remainder => {
            inspect_division(function, block, left, right, report);
        }
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
            inspect_shift(function, block, op, left, right, report);
        }
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply if is_i64_width(left_ty) => {
            inspect_arithmetic(function, block, op, left, right, report);
        }
        _ => {}
    }
}

fn is_i64_width(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64))
}

fn inspect_division(
    function: &MirFunction,
    block: usize,
    left: Fact,
    right: Fact,
    report: &mut AxisReport,
) {
    if right.range.lo == 0 && right.range.hi == 0 {
        report.push(AxisFinding::new(
            "V1-DIV-ZERO",
            &function.name,
            Some(block),
            "divisor is provably zero",
        ));
    }
    if left.exact() == Some(i64::MIN.cast_unsigned()) && right.exact() == Some(u64::MAX) {
        report.push(AxisFinding::new(
            "V1-DIV-OVERFLOW",
            &function.name,
            Some(block),
            "i64::MIN / -1 overflows x64 idiv and wraps in the VM",
        ));
    }
}

fn inspect_shift(
    function: &MirFunction,
    block: usize,
    op: BinaryOp,
    left: Fact,
    right: Fact,
    report: &mut AxisReport,
) {
    let Some(amount) = right.exact() else {
        return;
    };
    if amount >= 64 {
        report.push(AxisFinding::new(
            "V1-SHIFT-RANGE",
            &function.name,
            Some(block),
            format!("shift amount {amount} is outside 0..63"),
        ));
        return;
    }
    if op != BinaryOp::ShiftLeft || amount == 0 {
        return;
    }
    let lost_mask = !0_u64 << (64 - amount);
    if left.bits.ones & lost_mask != 0 {
        report.push(AxisFinding::new(
            "V1-SHIFT-HIGH-LOSS",
            &function.name,
            Some(block),
            format!("left shift by {amount} drops provably set high bits"),
        ));
    }
}

fn inspect_arithmetic(
    function: &MirFunction,
    block: usize,
    op: BinaryOp,
    left: Fact,
    right: Fact,
    report: &mut AxisReport,
) {
    let overflows = match op {
        BinaryOp::Add => {
            i128::from(left.range.lo) + i128::from(right.range.lo) > i128::from(i64::MAX)
                || i128::from(left.range.hi) + i128::from(right.range.hi) < i128::from(i64::MIN)
        }
        BinaryOp::Subtract => {
            i128::from(left.range.lo) - i128::from(right.range.hi) > i128::from(i64::MAX)
                || i128::from(left.range.hi) - i128::from(right.range.lo) < i128::from(i64::MIN)
        }
        BinaryOp::Multiply => multiply_overflows(left.range, right.range),
        _ => false,
    };
    if overflows {
        report.push(AxisFinding::new(
            "V1-WRAP",
            &function.name,
            Some(block),
            format!("{op:?} provably wraps modulo 2^64"),
        ));
    }
}

fn multiply_overflows(left: crate::opt_range::Range, right: crate::opt_range::Range) -> bool {
    let corners = [
        i128::from(left.lo) * i128::from(right.lo),
        i128::from(left.lo) * i128::from(right.hi),
        i128::from(left.hi) * i128::from(right.lo),
        i128::from(left.hi) * i128::from(right.hi),
    ];
    let upper = i128::from(i64::MAX);
    let lower = i128::from(i64::MIN);
    corners.iter().all(|value| *value > upper) || corners.iter().all(|value| *value < lower)
}

fn inspect_unary(
    function: &MirFunction,
    block: usize,
    op: UnaryOp,
    operand: Fact,
    report: &mut AxisReport,
) {
    if op != UnaryOp::Negate {
        return;
    }
    if operand.range.lo == i64::MIN && operand.range.hi == i64::MIN {
        report.push(AxisFinding::new(
            "V1-NEG-OVERFLOW",
            &function.name,
            Some(block),
            "negation of i64::MIN wraps",
        ));
    }
}

fn inspect_cast(
    function: &MirFunction,
    block: usize,
    operand: Fact,
    source: &Ty,
    target: &Ty,
    report: &mut AxisReport,
) {
    let Ty::Int(kind) = target else {
        return;
    };
    if kind.bits() >= 64 || !source.is_integer() {
        return;
    }
    if cast_loses_information(operand, *kind) {
        report.push(AxisFinding::new(
            "V1-CAST-LOSS",
            &function.name,
            Some(block),
            format!(
                "narrowing cast to `{}` discards provable high bits",
                kind.name()
            ),
        ));
    }
}

fn cast_loses_information(operand: Fact, target: IntKind) -> bool {
    let bits = target.bits();
    let mask = (1_u64 << bits) - 1;
    if operand.bits.ones & !mask != 0 {
        return true;
    }
    if target.is_signed() {
        let limit = 1_i64 << (bits - 1);
        operand.range.lo < -limit || operand.range.hi >= limit
    } else {
        operand.range.lo < 0 || operand.range.hi > i64::try_from(mask).unwrap_or(i64::MAX)
    }
}
