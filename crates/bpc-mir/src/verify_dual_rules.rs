use crate::verify_dual::{DualExpr, DualRule};
use bpc_parser::ast::{BinaryOp, UnaryOp};

fn x() -> DualExpr {
    DualExpr::X
}

fn y() -> DualExpr {
    DualExpr::Y
}

fn constant(value: u64) -> DualExpr {
    DualExpr::Const(value)
}

fn binary(op: BinaryOp, left: DualExpr, right: DualExpr) -> DualExpr {
    DualExpr::binary(op, left, right)
}

fn negate(operand: DualExpr) -> DualExpr {
    DualExpr::unary(UnaryOp::Negate, operand)
}

fn bit_not(operand: DualExpr) -> DualExpr {
    DualExpr::unary(UnaryOp::BitNot, operand)
}

fn rule(name: &'static str, left: DualExpr, right: DualExpr) -> DualRule {
    DualRule { name, left, right }
}

fn add(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::Add, left, right)
}

fn subtract(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::Subtract, left, right)
}

fn multiply(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::Multiply, left, right)
}

fn divide(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::Divide, left, right)
}

fn remainder(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::Remainder, left, right)
}

fn bit_and(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::BitAnd, left, right)
}

fn bit_or(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::BitOr, left, right)
}

fn bit_xor(left: DualExpr, right: DualExpr) -> DualExpr {
    binary(BinaryOp::BitXor, left, right)
}

fn shift_left(left: DualExpr, amount: u64) -> DualExpr {
    binary(BinaryOp::ShiftLeft, left, constant(amount))
}

fn shift_right(left: DualExpr, amount: u64) -> DualExpr {
    binary(BinaryOp::ShiftRight, left, constant(amount))
}

fn additive_rules() -> Vec<DualRule> {
    vec![
        rule("add_zero_right", add(x(), constant(0)), x()),
        rule("add_zero_left", add(constant(0), x()), x()),
        rule("subtract_zero", subtract(x(), constant(0)), x()),
        rule("subtract_self", subtract(x(), x()), constant(0)),
        rule("add_sub_cancel_left", subtract(add(x(), y()), x()), y()),
        rule("add_sub_cancel_right", subtract(add(x(), y()), y()), x()),
        rule("sub_add_cancel", add(subtract(x(), y()), y()), x()),
        rule(
            "multiply_zero_right",
            multiply(x(), constant(0)),
            constant(0),
        ),
        rule(
            "multiply_zero_left",
            multiply(constant(0), x()),
            constant(0),
        ),
        rule("multiply_one_right", multiply(x(), constant(1)), x()),
        rule("multiply_one_left", multiply(constant(1), x()), x()),
        rule("double_as_shift", add(x(), x()), shift_left(x(), 1)),
        rule(
            "multiply_two_as_shift",
            multiply(x(), constant(2)),
            shift_left(x(), 1),
        ),
        rule(
            "multiply_four_as_shift",
            multiply(x(), constant(4)),
            shift_left(x(), 2),
        ),
        rule(
            "triple_as_repeated_add",
            multiply(x(), constant(3)),
            add(add(x(), x()), x()),
        ),
        rule("zero_minus_x", subtract(constant(0), x()), negate(x())),
        rule("add_neg_self", add(x(), negate(x())), constant(0)),
    ]
}

fn bitwise_rules() -> Vec<DualRule> {
    vec![
        rule("and_self", bit_and(x(), x()), x()),
        rule("or_self", bit_or(x(), x()), x()),
        rule("xor_self", bit_xor(x(), x()), constant(0)),
        rule("double_bit_not", bit_not(bit_not(x())), x()),
        rule("and_zero", bit_and(x(), constant(0)), constant(0)),
        rule("or_zero", bit_or(x(), constant(0)), x()),
        rule("xor_zero", bit_xor(x(), constant(0)), x()),
        rule("and_all_ones", bit_and(x(), constant(u64::MAX)), x()),
        rule(
            "or_all_ones",
            bit_or(x(), constant(u64::MAX)),
            constant(u64::MAX),
        ),
        rule(
            "xor_all_ones",
            bit_xor(x(), constant(u64::MAX)),
            bit_not(x()),
        ),
        rule("absorption_and_or", bit_and(x(), bit_or(x(), y())), x()),
        rule("absorption_or_and", bit_or(x(), bit_and(x(), y())), x()),
        rule(
            "and_xor_absorb",
            bit_and(x(), bit_xor(x(), y())),
            bit_and(x(), bit_not(y())),
        ),
        rule(
            "xor_associative_cancel",
            bit_xor(bit_xor(x(), y()), y()),
            x(),
        ),
    ]
}

fn division_and_shift_rules() -> Vec<DualRule> {
    vec![
        rule("divide_one", divide(x(), constant(1)), x()),
        rule("remainder_one", remainder(x(), constant(1)), constant(0)),
        rule(
            "signed_divmod_reconstruct",
            x(),
            add(
                multiply(divide(x(), constant(2)), constant(2)),
                remainder(x(), constant(2)),
            ),
        ),
        rule("shift_left_zero", shift_left(x(), 0), x()),
        rule("shift_right_zero", shift_right(x(), 0), x()),
        rule(
            "distribute_scale_add",
            multiply(add(x(), y()), constant(2)),
            add(shift_left(x(), 1), shift_left(y(), 1)),
        ),
        rule(
            "distribute_mul_add",
            add(multiply(x(), y()), multiply(x(), y())),
            multiply(x(), add(y(), y())),
        ),
        rule(
            "factor_common",
            add(multiply(x(), y()), x()),
            multiply(x(), add(y(), constant(1))),
        ),
        rule(
            "expand_product",
            multiply(x(), add(constant(1), y())),
            add(x(), multiply(x(), y())),
        ),
    ]
}

pub fn catalogue() -> Vec<DualRule> {
    let mut rules = additive_rules();
    rules.extend(bitwise_rules());
    rules.extend(division_and_shift_rules());
    rules
}
