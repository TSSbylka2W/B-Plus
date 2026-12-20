use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use bpc_mir::MirVReg;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

impl FnEmitter<'_> {
    pub fn emit_vector_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let symbol = match op {
            BinaryOp::Add => "add",
            BinaryOp::Subtract => "sub",
            BinaryOp::BitXor => "xor",
            BinaryOp::BitAnd => "and",
            BinaryOp::BitOr => "or",
            _ => return Err(LlvmError::new("unsupported vector operator")),
        };
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(LlvmError::new("vector operation on non-vector type"));
        };
        let lane = match element.name() {
            "i8" | "u8" => "i8",
            "i16" | "u16" => "i16",
            "i32" | "u32" => "i32",
            "i64" | "u64" => "i64",
            _ => return Err(LlvmError::new("unsupported vector element type")),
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
        self.push(format!("  {result} = {symbol} {vector} {first}, {second}"));
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align 16"
        ));
        Ok(())
    }
}
