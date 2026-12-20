use crate::emit_fn::FnEmitter;
use bpc_mir::MirVReg;
use bpc_parser::ast::BinaryOp;

struct DivisionInfo {
    rhs_nonzero: bool,
    overflow_free: bool,
    unsigned: bool,
}

impl FnEmitter<'_> {
    pub fn emit_integer_division(
        &mut self,
        block: usize,
        position: usize,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        operands: (&str, &str),
    ) -> String {
        let (lhs, rhs) = operands;
        let info = self.division_info(block, position, left, right);
        let remainder = op == BinaryOp::Remainder;
        let opcode = match (remainder, info.unsigned) {
            (false, false) => "sdiv",
            (false, true) => "udiv",
            (true, false) => "srem",
            (true, true) => "urem",
        };
        if !info.rhs_nonzero {
            self.module.require_extern("abort", "declare void @abort()");
            let is_zero = self.fresh();
            let zero = self.fresh_label("div_zero");
            let check = self.fresh_label("div_check");
            self.push(format!("  {is_zero} = icmp eq i64 {rhs}, 0"));
            self.push(format!("  br i1 {is_zero}, label %{zero}, label %{check}"));
            self.push(format!("{zero}:"));
            self.push("  call void @abort()".to_owned());
            self.push("  unreachable".to_owned());
            self.push(format!("{check}:"));
        }
        if info.overflow_free {
            let value = self.fresh();
            self.push(format!("  {value} = {opcode} i64 {lhs}, {rhs}"));
            return value;
        }
        let is_min = self.fresh();
        let is_neg_one = self.fresh();
        let both = self.fresh();
        let overflow = self.fresh_label("div_overflow");
        let regular = self.fresh_label("div_regular");
        let merge = self.fresh_label("div_merge");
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
        let value = self.fresh();
        self.push(format!("  {value} = {opcode} i64 {lhs}, {rhs}"));
        self.push(format!("  br label %{merge}"));
        self.push(format!("{merge}:"));
        let fallback = if remainder {
            "0"
        } else {
            "-9223372036854775808"
        };
        let result = self.fresh();
        self.push(format!(
            "  {result} = phi i64 [ {fallback}, %{overflow} ], [ {value}, %{regular} ]"
        ));
        result
    }

    fn division_info(
        &self,
        block: usize,
        position: usize,
        left: MirVReg,
        right: MirVReg,
    ) -> DivisionInfo {
        let const_right = self
            .analysis
            .const_int
            .get(right.index())
            .copied()
            .flatten()
            .map(|bits| bits.cast_signed());
        let const_left = self.analysis.const_int.get(left.index()).copied().flatten();
        let right_range = self
            .analysis
            .single_range
            .get(right.index())
            .copied()
            .flatten();
        let left_range = self
            .analysis
            .single_range
            .get(left.index())
            .copied()
            .flatten();
        let rhs_positive =
            const_right.is_some_and(|value| value > 0) || right_range.is_some_and(|r| r.lo > 0);
        let rhs_nonzero = rhs_positive || const_right.is_some_and(|value| value != 0);
        let left_nonneg = self.nonneg(block, position, left);
        let divisor_not_neg_one = rhs_positive || const_right.is_some_and(|value| value != -1);
        let dividend_not_min =
            left_nonneg || const_left.is_some() || left_range.is_some_and(|r| r.lo > i64::MIN);
        DivisionInfo {
            rhs_nonzero,
            overflow_free: divisor_not_neg_one || dividend_not_min,
            unsigned: left_nonneg && rhs_positive,
        }
    }
}
