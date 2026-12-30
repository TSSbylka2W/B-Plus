use super::Rules;
use super::domain::{Bound, Interval};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    BinaryOp, Expr, ExprKind, FunctionItem, ItemKind, LetKeyword, Literal, StmtKind, TypeExpr,
    UnaryOp,
};
use bpc_resolver::{DefId, DefKind};

fn const_integer(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            crate::literal::parse_integer(text).and_then(|value| i128::try_from(value).ok())
        }
        ExprKind::Paren(inner) => const_integer(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => const_integer(operand).and_then(i128::checked_neg),
        ExprKind::Unary {
            op: UnaryOp::BitNot,
            operand,
        } => const_integer(operand).map(|value| !value),
        ExprKind::Binary { op, left, right } => {
            let left = const_integer(left)?;
            let right = const_integer(right)?;
            match op {
                BinaryOp::Add => left.checked_add(right),
                BinaryOp::Subtract => left.checked_sub(right),
                BinaryOp::Multiply => left.checked_mul(right),
                BinaryOp::Divide if right != 0 => left.checked_div(right),
                BinaryOp::Remainder if right != 0 => left.checked_rem(right),
                BinaryOp::ShiftLeft => u32::try_from(right)
                    .ok()
                    .and_then(|shift| left.checked_shl(shift)),
                BinaryOp::ShiftRight => u32::try_from(right)
                    .ok()
                    .and_then(|shift| left.checked_shr(shift)),
                BinaryOp::BitAnd => Some(left & right),
                BinaryOp::BitOr => Some(left | right),
                BinaryOp::BitXor => Some(left ^ right),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn type_range(ty: &TypeExpr) -> Option<Interval> {
    let TypeExpr::Range { lo, hi, .. } = ty else {
        return None;
    };
    let (Some(lo), Some(hi)) = (lo.as_const(), hi.as_const()) else {
        return None;
    };
    Some(Interval {
        lo: Bound::Const(lo),
        hi: Bound::Const(hi.saturating_sub(1)),
    })
}

pub(super) fn within(actual: &Interval, declared: &Interval) -> bool {
    let (Some(declared_lo), Some(declared_hi)) = (declared.const_lo(), declared.const_hi()) else {
        return false;
    };
    let (Some(actual_lo), Some(actual_hi)) = (actual.const_lo(), actual.const_hi()) else {
        return false;
    };
    actual_lo >= declared_lo && actual_hi <= declared_hi
}

pub(super) fn range_label(range: &Interval) -> String {
    let lo = range.const_lo().unwrap_or(i128::MIN);
    let hi_exclusive = range
        .const_hi()
        .map_or_else(|| "max".to_owned(), |hi| hi.saturating_add(1).to_string());
    format!("{lo}..{hi_exclusive}")
}

impl Rules<'_> {
    pub(super) fn register_global_ranges(&mut self) {
        let items = self.program.items();
        for item in items {
            let ItemKind::Global(statement) = &item.kind else {
                continue;
            };
            let StmtKind::Let(let_stmt) = &statement.kind else {
                continue;
            };
            let literal_range = if let_stmt.keyword == LetKeyword::Const {
                let_stmt
                    .init
                    .as_ref()
                    .and_then(const_integer)
                    .map(Interval::constant)
            } else {
                None
            };
            let range = literal_range.or_else(|| let_stmt.ty.as_ref().and_then(type_range));
            let Some(range) = range else {
                continue;
            };
            let id = self
                .index
                .local_at(statement.span, &let_stmt.name)
                .or_else(|| self.index.local_at(item.span, &let_stmt.name))
                .or_else(|| {
                    self.resolution.defs().iter().find_map(|def| {
                        (matches!(def.kind(), DefKind::Global | DefKind::Const)
                            && def.name() == let_stmt.name)
                            .then_some(def.id())
                    })
                });
            if let Some(id) = id {
                self.global_ranges.insert(id, range);
            }
        }
    }

    pub(super) fn register_range(&mut self, id: DefId, ty: &TypeExpr) -> Option<Interval> {
        let range = type_range(ty)?;
        self.declared_ranges.insert(id, range.clone());
        Some(range)
    }

    pub(super) fn check_range_value(
        &mut self,
        actual: Option<&Interval>,
        declared: &Interval,
        span: ByteSpan,
        subject: &str,
    ) -> bool {
        if actual.is_some_and(|interval| within(interval, declared)) {
            return true;
        }
        self.report(
            "E0445",
            format!(
                "{subject} may fall outside the declared static range `{}`",
                range_label(declared)
            ),
            span,
            "prove the value lies inside the static range or change the type annotation",
        );
        false
    }

    pub(super) fn is_total_function(&self, id: DefId) -> bool {
        self.program.items().iter().any(|item| {
            let ItemKind::Function(function) = &item.kind else {
                return false;
            };
            self.index.function_ids.get(&function.name).copied() == Some(id)
                && function
                    .attributes
                    .iter()
                    .any(|attribute| attribute.name == "total")
        })
    }

    pub(super) fn check_total_callee(&mut self, id: DefId, span: ByteSpan) {
        if !self.total || self.is_total_function(id) {
            return;
        }
        let name = self.def_name(id);
        self.report(
            "E0447",
            format!("total function calls `{name}` which is not marked total"),
            span,
            "mark the callee with #[total] or keep the total computation self-contained",
        );
    }

    pub(super) fn function_ranges(
        &self,
        id: DefId,
    ) -> Option<(Vec<Option<Interval>>, Option<Interval>)> {
        for item in self.program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            if self.index.function_ids.get(&function.name).copied() != Some(id) {
                continue;
            }
            return Some(signature_ranges(function));
        }
        None
    }
}

fn signature_ranges(function: &FunctionItem) -> (Vec<Option<Interval>>, Option<Interval>) {
    let params = function
        .params
        .iter()
        .map(|param| type_range(&param.ty))
        .collect();
    let ret = type_range(&function.return_type);
    (params, ret)
}
