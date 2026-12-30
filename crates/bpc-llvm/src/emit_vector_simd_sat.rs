use crate::emit_fn::FnEmitter;
use crate::emit_vector_simd::{VectorShape, sat_intrinsic};
use crate::error::LlvmError;
use bpc_mir::VectorSimdKind;
use bpc_typecheck::IntKind;

impl FnEmitter<'_> {
    pub fn emit_sat_value(
        &mut self,
        shape: VectorShape,
        kind: VectorSimdKind,
        first: &str,
        second: &str,
    ) -> Result<String, LlvmError> {
        let Some(int_kind) = shape.element.int_kind() else {
            return Err(LlvmError::new("saturating simd needs integer lanes"));
        };
        let vector = shape.vector();
        if int_kind == IntKind::U8
            && let Some((intrinsic, declaration)) = sat_intrinsic(shape.lanes, kind)
        {
            self.module.require_intrinsic(intrinsic, declaration);
            let value = self.fresh();
            self.push(format!(
                "  {value} = call {vector} @{intrinsic}({vector} {first}, {vector} {second})"
            ));
            return Ok(value);
        }
        let op = if kind == VectorSimdKind::SaturatingAdd {
            "add"
        } else {
            "sub"
        };
        let raw = self.fresh();
        self.push(format!("  {raw} = {op} {vector} {first}, {second}"));
        if int_kind.is_signed() {
            Ok(self.signed_sat(shape, kind, first, second, &raw))
        } else {
            Ok(self.unsigned_sat(shape, kind, first, second, &raw))
        }
    }

    fn unsigned_sat(
        &mut self,
        shape: VectorShape,
        kind: VectorSimdKind,
        first: &str,
        second: &str,
        raw: &str,
    ) -> String {
        let vector = shape.vector();
        let cond_ty = format!("<{} x i1>", shape.lanes);
        if kind == VectorSimdKind::SaturatingAdd {
            let overflow = self.fresh();
            self.push(format!("  {overflow} = icmp ult {vector} {raw}, {first}"));
            let max = self.splat_vector(shape.lanes, shape.lane, "-1");
            let value = self.fresh();
            self.push(format!(
                "  {value} = select {cond_ty} {overflow}, {vector} {max}, {vector} {raw}"
            ));
            return value;
        }
        let borrow = self.fresh();
        self.push(format!("  {borrow} = icmp ult {vector} {first}, {second}"));
        let zero = self.splat_vector(shape.lanes, shape.lane, "0");
        let value = self.fresh();
        self.push(format!(
            "  {value} = select {cond_ty} {borrow}, {vector} {zero}, {vector} {raw}"
        ));
        value
    }

    fn signed_sat(
        &mut self,
        shape: VectorShape,
        kind: VectorSimdKind,
        first: &str,
        second: &str,
        raw: &str,
    ) -> String {
        let vector = shape.vector();
        let cond_ty = format!("<{} x i1>", shape.lanes);
        let zero = self.splat_vector(shape.lanes, shape.lane, "0");
        let all_ones = self.splat_vector(shape.lanes, shape.lane, "-1");
        let smax = self.fresh();
        self.push(format!("  {smax} = lshr {vector} {all_ones}, 1"));
        let smin = self.fresh();
        self.push(format!("  {smin} = xor {vector} {smax}, {all_ones}"));
        let a_pos = self.fresh();
        let b_pos = self.fresh();
        let a_neg = self.fresh();
        let b_neg = self.fresh();
        let raw_neg = self.fresh();
        let raw_pos = self.fresh();
        self.push(format!("  {a_pos} = icmp sgt {vector} {first}, {zero}"));
        self.push(format!("  {b_pos} = icmp sgt {vector} {second}, {zero}"));
        self.push(format!("  {a_neg} = icmp slt {vector} {first}, {zero}"));
        self.push(format!("  {b_neg} = icmp slt {vector} {second}, {zero}"));
        self.push(format!("  {raw_neg} = icmp slt {vector} {raw}, {zero}"));
        self.push(format!("  {raw_pos} = icmp sgt {vector} {raw}, {zero}"));
        let (pos_pair, neg_pair) = if kind == VectorSimdKind::SaturatingAdd {
            ((&a_pos, &b_pos), (&a_neg, &b_neg))
        } else {
            ((&a_pos, &b_neg), (&a_neg, &b_pos))
        };
        let over_pos = self.fresh();
        let over_neg = self.fresh();
        let over_pos_raw = self.fresh();
        let over_neg_raw = self.fresh();
        let overflow = self.fresh();
        self.push(format!(
            "  {over_pos} = and {cond_ty} {}, {}",
            pos_pair.0, pos_pair.1
        ));
        self.push(format!(
            "  {over_pos_raw} = and {cond_ty} {over_pos}, {raw_neg}"
        ));
        self.push(format!(
            "  {over_neg} = and {cond_ty} {}, {}",
            neg_pair.0, neg_pair.1
        ));
        self.push(format!(
            "  {over_neg_raw} = and {cond_ty} {over_neg}, {raw_pos}"
        ));
        self.push(format!(
            "  {overflow} = or {cond_ty} {over_pos_raw}, {over_neg_raw}"
        ));
        let limit = self.fresh();
        self.push(format!(
            "  {limit} = select {cond_ty} {a_pos}, {vector} {smax}, {vector} {smin}"
        ));
        let value = self.fresh();
        self.push(format!(
            "  {value} = select {cond_ty} {overflow}, {vector} {limit}, {vector} {raw}"
        ));
        value
    }
}
