use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use bpc_mir::MirVReg;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

pub fn lane_text(ty: &Ty) -> Result<(&'static str, u32, bool), LlvmError> {
    let Some((element, lanes)) = ty.vector_parts() else {
        return Err(LlvmError::new("vector operation on non-vector type"));
    };
    let lane = match element.name() {
        "i8" | "u8" => "i8",
        "i16" | "u16" => "i16",
        "i32" | "u32" => "i32",
        "i64" | "u64" => "i64",
        "f32" => "float",
        "f64" => "double",
        _ => return Err(LlvmError::new("unsupported vector element type")),
    };
    Ok((lane, u32::from(lanes), element.is_float()))
}

fn splat_ones(lane: &str, lanes: u32) -> String {
    let lane_bits = match lane {
        "i8" => 8,
        "i16" => 16,
        "i32" => 32,
        _ => 64,
    };
    let value = (1_u128 << lane_bits) - 1;
    let value = if lane_bits == 64 {
        "-1".to_owned()
    } else {
        format!("{value}")
    };
    let parts: Vec<String> = (0..lanes).map(|_| format!("{lane} {value}")).collect();
    format!("<{}>", parts.join(", "))
}

impl FnEmitter<'_> {
    pub fn emit_vector_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let (lane, lanes, float) = lane_text(ty)?;
        let symbol = match (float, op) {
            (true, BinaryOp::Add) => "fadd",
            (true, BinaryOp::Subtract) => "fsub",
            (true, BinaryOp::Multiply) => "fmul",
            (true, BinaryOp::Divide) => "fdiv",
            (false, BinaryOp::Add) => "add",
            (false, BinaryOp::Subtract) => "sub",
            (false, BinaryOp::BitXor) => "xor",
            (false, BinaryOp::BitAnd) => "and",
            (false, BinaryOp::BitOr) => "or",
            _ => return Err(LlvmError::new("unsupported vector operator")),
        };
        let vector = format!("<{lanes} x {lane}>");
        let dest_ptr = self.load_ptr(dest);
        let left_ptr = self.load_ptr(left);
        let right_ptr = self.load_ptr(right);
        let alias = self.alias_metadata(left);
        let first = self.fresh();
        self.push(format!(
            "  {first} = load {vector}, ptr {left_ptr}, align 16{alias}"
        ));
        let second = self.fresh();
        self.push(format!(
            "  {second} = load {vector}, ptr {right_ptr}, align 16"
        ));
        let result = self.fresh();
        let contract = if float { " contract reassoc" } else { "" };
        self.push(format!(
            "  {result} = {symbol}{contract} {vector} {first}, {second}"
        ));
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align 16"
        ));
        Ok(())
    }

    pub fn emit_vector_unary(
        &mut self,
        dest: MirVReg,
        op: UnaryOp,
        operand: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let (lane, lanes, float) = lane_text(ty)?;
        let vector = format!("<{lanes} x {lane}>");
        let dest_ptr = self.load_ptr(dest);
        let operand_ptr = self.load_ptr(operand);
        let alias = self.alias_metadata(operand);
        let value = self.fresh();
        self.push(format!(
            "  {value} = load {vector}, ptr {operand_ptr}, align 16{alias}"
        ));
        let result = self.fresh();
        match (op, float) {
            (UnaryOp::Negate, true) => {
                self.push(format!("  {result} = fneg {vector} {value}"));
            }
            (UnaryOp::BitNot, false) => {
                let ones = splat_ones(lane, lanes);
                self.push(format!("  {result} = xor {vector} {value}, {ones}"));
            }
            _ => return Err(LlvmError::new("unsupported vector unary operator")),
        }
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align 16"
        ));
        Ok(())
    }

    pub fn emit_vector_compare(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let (lane, lanes, float) = lane_text(ty)?;
        let (compare, predicate) = match (float, op) {
            (true, BinaryOp::Equal | BinaryOp::NotEqual) => ("fcmp", "oeq"),
            (false, BinaryOp::Equal | BinaryOp::NotEqual) => ("icmp", "eq"),
            _ => return Err(LlvmError::new("unsupported vector comparison operator")),
        };
        let vector = format!("<{lanes} x {lane}>");
        let left_ptr = self.load_ptr(left);
        let right_ptr = self.load_ptr(right);
        let alias = self.alias_metadata(left);
        let first = self.fresh();
        self.push(format!(
            "  {first} = load {vector}, ptr {left_ptr}, align 16{alias}"
        ));
        let second = self.fresh();
        self.push(format!(
            "  {second} = load {vector}, ptr {right_ptr}, align 16"
        ));
        let compared = self.fresh();
        self.push(format!(
            "  {compared} = {compare} {predicate} {vector} {first}, {second}"
        ));
        let mask = self.fresh();
        let mask_type = format!("i{lanes}");
        self.push(format!(
            "  {mask} = bitcast <{lanes} x i1> {compared} to {mask_type}"
        ));
        let equal = self.fresh();
        self.push(format!("  {equal} = icmp eq {mask_type} {mask}, -1"));
        let verdict = if op == BinaryOp::NotEqual {
            let inverted = self.fresh();
            self.push(format!("  {inverted} = xor i1 {equal}, true"));
            inverted
        } else {
            equal
        };
        let widened = self.fresh();
        self.push(format!("  {widened} = zext i1 {verdict} to i64"));
        self.store_reg_typed(dest, widened, crate::support::I64);
        Ok(())
    }
}
