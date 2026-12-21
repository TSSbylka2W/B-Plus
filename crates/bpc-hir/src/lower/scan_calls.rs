use super::Lowerer;
use crate::expr::{HirExpr, HirExprKind};
use crate::module::BuiltinFunction;
use bpc_parser::ast::{Expr, ExprKind};
use bpc_typecheck::{IntKind, Ty, VectorElement};

fn is_scanner_width(ty: &Ty) -> bool {
    match ty {
        Ty::Array {
            length: Some(length),
            element,
        } => **element == Ty::Int(IntKind::U8) && (*length == 16 || *length == 32),
        Ty::Vector {
            element: VectorElement::Int(IntKind::U8),
            lanes,
        } => *lanes == 16 || *lanes == 32,
        _ => false,
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_scan_call(&mut self, callee: &Expr, args: &[Expr]) -> Option<HirExprKind> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return None;
        };
        let builtin = match name.as_str() {
            "scan_eq" => BuiltinFunction::ScanEq,
            "shuffle_lut" => BuiltinFunction::ShuffleLut,
            _ => return None,
        };
        if !is_scanner_width(&self.ty_of_expr(object)) {
            return None;
        }
        let def = self.resolution.lookup_from_root(name)?;
        let id = *self.function_ids.get(&def)?;
        if self.functions.get(id.index()).map(|f| &f.kind)
            != Some(&crate::HirFunctionKind::Builtin(builtin))
        {
            return None;
        }
        let callee_ty = self.ty_of_expr(callee);
        let callee_expr = HirExpr::new(HirExprKind::Function(id), callee_ty, callee.span);
        let mut lowered = Vec::with_capacity(args.len() + 1);
        lowered.push(self.lower_expr(object));
        lowered.extend(args.iter().map(|arg| self.lower_expr(arg)));
        Some(HirExprKind::Call {
            callee: Box::new(callee_expr),
            args: lowered,
        })
    }
}
