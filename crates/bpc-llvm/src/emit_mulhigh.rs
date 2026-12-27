use crate::emit_fn::FnEmitter;
use crate::support::I64;
use bpc_mir::MirVReg;

impl FnEmitter<'_> {
    pub fn emit_mul_high(&mut self, dest: MirVReg, left: MirVReg, right: MirVReg) {
        let lhs = self.load_i64(left);
        let rhs = self.load_i64(right);
        let wide_left = self.fresh();
        self.push(format!("  {wide_left} = zext i64 {lhs} to i128"));
        let wide_right = self.fresh();
        self.push(format!("  {wide_right} = zext i64 {rhs} to i128"));
        let product = self.fresh();
        self.push(format!(
            "  {product} = mul nuw i128 {wide_left}, {wide_right}"
        ));
        let high = self.fresh();
        self.push(format!("  {high} = lshr i128 {product}, 64"));
        let result = self.fresh();
        self.push(format!("  {result} = trunc i128 {high} to i64"));
        self.store_reg_typed(dest, result, I64);
    }
}
