use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::support::{DOUBLE, I64};
use bpc_mir::{InstrFacts, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};

fn flags(nuw: bool, nsw: bool) -> String {
    let mut text = String::new();
    if nuw {
        text.push_str(" nuw");
    }
    if nsw {
        text.push_str(" nsw");
    }
    text
}

fn zero_extend_i1(emitter: &mut FnEmitter<'_>, condition: &str) -> String {
    let result = emitter.fresh();
    emitter.push(format!("  {result} = zext i1 {condition} to i64"));
    result
}

impl FnEmitter<'_> {
    pub fn emit_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        facts: InstrFacts,
    ) -> Result<(), LlvmError> {
        let left_type = self.vtype(left);
        let right_type = self.vtype(right);
        if (left_type == DOUBLE || right_type == DOUBLE)
            && self.emit_float_binary(dest, op, left, right)?.is_some()
        {
            return Ok(());
        }
        let lhs = self.load_i64(left);
        let rhs = self.load_i64(right);
        let integer = self.vtype(dest) == I64 && left_type == I64 && right_type == I64;
        let result = match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                let opcode = match op {
                    BinaryOp::Add => "add",
                    BinaryOp::Subtract => "sub",
                    _ => "mul",
                };
                let text = if integer {
                    flags(facts.nuw, facts.nsw)
                } else {
                    String::new()
                };
                let value = self.fresh();
                self.push(format!("  {value} = {opcode}{text} i64 {lhs}, {rhs}"));
                value
            }
            BinaryOp::Divide | BinaryOp::Remainder => self.emit_integer_division(op, &lhs, &rhs),
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                let opcode = match op {
                    BinaryOp::BitAnd => "and",
                    BinaryOp::BitOr => "or",
                    _ => "xor",
                };
                let value = self.fresh();
                self.push(format!("  {value} = {opcode} i64 {lhs}, {rhs}"));
                value
            }
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                let masked = self.fresh();
                self.push(format!("  {masked} = and i64 {rhs}, 63"));
                let opcode = if op == BinaryOp::ShiftLeft {
                    "shl"
                } else {
                    "ashr"
                };
                let text = if op == BinaryOp::ShiftLeft && integer {
                    flags(facts.nuw, facts.nsw)
                } else {
                    String::new()
                };
                let value = self.fresh();
                self.push(format!("  {value} = {opcode}{text} i64 {lhs}, {masked}"));
                value
            }
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual => {
                let predicate = match op {
                    BinaryOp::Equal => "eq",
                    BinaryOp::NotEqual => "ne",
                    BinaryOp::Less => "slt",
                    BinaryOp::LessEqual => "sle",
                    BinaryOp::Greater => "sgt",
                    _ => "sge",
                };
                let compare = self.fresh();
                self.push(format!("  {compare} = icmp {predicate} i64 {lhs}, {rhs}"));
                zero_extend_i1(self, &compare)
            }
            BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
                let left_flag = self.fresh();
                let right_flag = self.fresh();
                self.push(format!("  {left_flag} = icmp ne i64 {lhs}, 0"));
                self.push(format!("  {right_flag} = icmp ne i64 {rhs}, 0"));
                let combined = self.fresh();
                let opcode = if op == BinaryOp::LogicalAnd {
                    "and"
                } else {
                    "or"
                };
                self.push(format!(
                    "  {combined} = {opcode} i1 {left_flag}, {right_flag}"
                ));
                zero_extend_i1(self, &combined)
            }
        };
        self.store_reg_typed(dest, result, I64);
        Ok(())
    }

    fn emit_integer_division(&mut self, op: BinaryOp, lhs: &str, rhs: &str) -> String {
        self.module.require_extern("abort", "declare void @abort()");
        let is_zero = self.fresh();
        let check = self.fresh_label("div_check");
        let zero = self.fresh_label("div_zero");
        let overflow = self.fresh_label("div_overflow");
        let regular = self.fresh_label("div_regular");
        let merge = self.fresh_label("div_merge");
        self.push(format!("  {is_zero} = icmp eq i64 {rhs}, 0"));
        self.push(format!("  br i1 {is_zero}, label %{zero}, label %{check}"));
        self.push(format!("{zero}:"));
        self.push("  call void @abort()".to_owned());
        self.push("  unreachable".to_owned());
        self.push(format!("{check}:"));
        let is_min = self.fresh();
        let is_neg_one = self.fresh();
        let both = self.fresh();
        self.push(format!(
            "  {is_min} = icmp eq i64 {lhs}, -9223372036854775808"
        ));
        self.push(format!("  {is_neg_one} = icmp eq i64 {rhs}, -1"));
        self.push(format!("  {both} = and i1 {is_min}, {is_neg_one}"));
        self.push(format!(
            "  br i1 {both}, label %{overflow}, label %{regular}"
        ));
        self.push(format!("{overflow}:"));
        self.push(format!("  br label %{merge}"));
        self.push(format!("{regular}:"));
        let opcode = if op == BinaryOp::Divide {
            "sdiv"
        } else {
            "srem"
        };
        let value = self.fresh();
        self.push(format!("  {value} = {opcode} i64 {lhs}, {rhs}"));
        self.push(format!("  br label %{merge}"));
        self.push(format!("{merge}:"));
        let fallback = if op == BinaryOp::Divide {
            "-9223372036854775808"
        } else {
            "0"
        };
        let result = self.fresh();
        self.push(format!(
            "  {result} = phi i64 [ {fallback}, %{overflow} ], [ {value}, %{regular} ]"
        ));
        result
    }

    fn emit_float_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
    ) -> Result<Option<()>, LlvmError> {
        let float_result = matches!(
            op,
            BinaryOp::Add
                | BinaryOp::Subtract
                | BinaryOp::Multiply
                | BinaryOp::Divide
                | BinaryOp::Remainder
                | BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        );
        if !float_result {
            return Ok(None);
        }
        if op == BinaryOp::Remainder {
            return Err(LlvmError::new(
                "float remainder is not supported by the LLVM backend",
            ));
        }
        let lhs = self.load_double(left);
        let rhs = self.load_double(right);
        if let Some(predicate) = match op {
            BinaryOp::Equal => Some("oeq"),
            BinaryOp::NotEqual => Some("one"),
            BinaryOp::Less => Some("olt"),
            BinaryOp::LessEqual => Some("ole"),
            BinaryOp::Greater => Some("ogt"),
            BinaryOp::GreaterEqual => Some("oge"),
            _ => None,
        } {
            let compare = self.fresh();
            self.push(format!(
                "  {compare} = fcmp {predicate} double {lhs}, {rhs}"
            ));
            let result = zero_extend_i1(self, &compare);
            self.store_reg_typed(dest, result, I64);
            return Ok(Some(()));
        }
        let opcode = match op {
            BinaryOp::Add => "fadd",
            BinaryOp::Subtract => "fsub",
            BinaryOp::Multiply => "fmul",
            _ => "fdiv",
        };
        let value = self.fresh();
        self.push(format!("  {value} = {opcode} double {lhs}, {rhs}"));
        self.store_reg_typed(dest, value, DOUBLE);
        Ok(Some(()))
    }

    pub fn emit_unary(&mut self, dest: MirVReg, op: UnaryOp, operand: MirVReg) {
        let operand_type = self.vtype(operand);
        if op == UnaryOp::Negate && operand_type == DOUBLE {
            let value = self.load_double(operand);
            let result = self.fresh();
            self.push(format!("  {result} = fneg double {value}"));
            self.store_reg_typed(dest, result, DOUBLE);
            return;
        }
        if matches!(
            op,
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference
        ) {
            let value = self.load_reg(operand);
            self.store_reg_typed(dest, value, operand_type);
            return;
        }
        let value = self.load_i64(operand);
        let result = match op {
            UnaryOp::Negate => {
                let result = self.fresh();
                self.push(format!("  {result} = sub i64 0, {value}"));
                result
            }
            UnaryOp::Not => {
                let zero = self.fresh();
                self.push(format!("  {zero} = icmp eq i64 {value}, 0"));
                zero_extend_i1(self, &zero)
            }
            UnaryOp::BitNot => {
                let result = self.fresh();
                self.push(format!("  {result} = xor i64 {value}, -1"));
                result
            }
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => value,
        };
        self.store_reg_typed(dest, result, I64);
    }
}
