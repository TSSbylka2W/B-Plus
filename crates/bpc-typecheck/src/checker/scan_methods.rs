use super::Checker;
use crate::ty::{IntKind, Ty};
use crate::vector_element::VectorElement;
use bpc_parser::ast::{Expr, ExprKind};

fn scanner_bytes(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Array {
            length: Some(length),
            element,
        } if **element == Ty::Int(IntKind::U8) && (*length == 16 || *length == 32) => Some(*length),
        Ty::Vector {
            element: VectorElement::Int(IntKind::U8),
            lanes,
        } if *lanes == 16 || *lanes == 32 => Some(u64::from(*lanes)),
        _ => None,
    }
}

impl Checker<'_> {
    pub(crate) fn try_infer_scan_method(&mut self, callee: &Expr, args: &[Expr]) -> Option<Ty> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return None;
        };
        let scan = name == "scan_eq";
        let shuffle = name == "shuffle_lut";
        if !scan && !shuffle {
            return None;
        }
        let object_ty = self.check_expr(object, None);
        let bytes = scanner_bytes(&object_ty)?;
        let result = if scan {
            Ty::Int(IntKind::U32)
        } else {
            object_ty.clone()
        };
        if args.len() != 1 {
            let found = args.len();
            self.error(
                "E0305",
                format!("`{name}` expects 1 argument(s), found {found}"),
                callee.span,
                "pass exactly one argument",
            );
            for arg in args {
                self.check_expr(arg, None);
            }
            return Some(result);
        }
        let arg_ty = self.check_expr(&args[0], None);
        if scan {
            if !arg_ty.is_integer() {
                let name = self.ty_name(&arg_ty);
                self.error(
                    "E0306",
                    format!("`scan_eq` expects an integer byte, found `{name}`"),
                    args[0].span,
                    "pass an integer argument",
                );
            }
        } else if scanner_bytes(&arg_ty) != Some(bytes) {
            let name = self.ty_name(&arg_ty);
            self.error(
                "E0306",
                format!("`shuffle_lut` expects a {bytes}-byte table, found `{name}`"),
                args[0].span,
                "pass a table of the same byte width",
            );
        }
        self.types.insert(callee.span, object_ty);
        Some(result)
    }
}
