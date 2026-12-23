use super::Rules;
use super::domain::Interval;
use super::expr::Value;
use super::float_domain::FloatInterval;
use super::float_parse::cast_to_int;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn float_of(&self, value: &Value, ty: &Ty) -> FloatInterval {
        value.float_interval.clone().unwrap_or_else(|| {
            if ty.is_float() {
                FloatInterval::from_type(ty)
            } else {
                FloatInterval::unknown()
            }
        })
    }

    pub(super) fn check_float_value(
        &mut self,
        span: bpc_diagnostics::ByteSpan,
        interval: &FloatInterval,
        subject: &str,
    ) {
        if self.total && interval.may_be_nonfinite() {
            self.report(
                "E0469",
                format!("{subject} may produce NaN or infinity in a total function"),
                span,
                "guard or bound the operands so the floating-point result is finite",
            );
        } else if interval.definitely_nonfinite() {
            self.report(
                "E0468",
                format!("{subject} produces NaN or infinity"),
                span,
                "use finite operands and avoid zero divisors or overflow",
            );
        }
    }

    pub(super) fn check_float_divisor(
        &mut self,
        span: bpc_diagnostics::ByteSpan,
        right: Option<&FloatInterval>,
        symbol: &str,
    ) {
        let may_zero = right.is_none_or(FloatInterval::contains_zero);
        let definitely_zero = right.is_some_and(FloatInterval::definitely_zero);
        if self.total && may_zero {
            self.report(
                "E0449",
                format!("divisor of `{symbol}` may be zero in a total function"),
                span,
                "use a range or guard that excludes zero before dividing",
            );
        } else if definitely_zero {
            self.report(
                "E0412",
                format!("divisor of `{symbol}` is zero"),
                span,
                "guard the divisor so it is provably non-zero before dividing",
            );
        }
    }

    pub(super) fn float_binary_result(
        &mut self,
        span: bpc_diagnostics::ByteSpan,
        op: BinaryOp,
        left: &FloatInterval,
        right: &FloatInterval,
    ) -> FloatInterval {
        if op == BinaryOp::Divide {
            self.check_float_divisor(span, Some(right), "/");
        }
        let result = match op {
            BinaryOp::Add => left.add(right),
            BinaryOp::Subtract => left.subtract(right),
            BinaryOp::Multiply => left.multiply(right),
            BinaryOp::Divide => left.divide(right),
            _ => FloatInterval::unknown(),
        };
        self.check_float_value(span, &result, "floating-point arithmetic");
        result
    }

    pub(super) fn float_compound_result(
        &mut self,
        span: bpc_diagnostics::ByteSpan,
        op: bpc_parser::ast::AssignOp,
        left: &FloatInterval,
        right: &FloatInterval,
    ) -> FloatInterval {
        let binary = match op {
            bpc_parser::ast::AssignOp::AddAssign => BinaryOp::Add,
            bpc_parser::ast::AssignOp::SubtractAssign => BinaryOp::Subtract,
            bpc_parser::ast::AssignOp::MultiplyAssign => BinaryOp::Multiply,
            bpc_parser::ast::AssignOp::DivideAssign => BinaryOp::Divide,
            _ => return left.clone(),
        };
        self.float_binary_result(span, binary, left, right)
    }

    pub(super) fn float_cast(
        &mut self,
        span: bpc_diagnostics::ByteSpan,
        source: &FloatInterval,
        target: &Ty,
        subject: &str,
    ) -> (Option<Interval>, Option<FloatInterval>) {
        if target.is_float() {
            let narrowed = source.clone().narrow_for_type(target);
            self.check_float_value(span, &narrowed, subject);
            return (None, Some(narrowed));
        }
        if let Ty::Int(kind) = target {
            let (interval, definite_bad, may_bad) = cast_to_int(source, *kind);
            if definite_bad {
                self.report(
                    "E0468",
                    format!("{subject} produces NaN, infinity, or an out-of-range integer"),
                    span,
                    "guard the value so it is finite and fits the target integer type",
                );
            } else if self.total && may_bad {
                self.report(
                    "E0469",
                    format!("{subject} may produce NaN, infinity, or an out-of-range integer in a total function"),
                    span,
                    "use a finite static range that fits the target integer type",
                );
            }
            return (interval, None);
        }
        (None, None)
    }
}
