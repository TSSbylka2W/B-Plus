use super::Checker;
use crate::ty::{IntKind, Ty};
use crate::vector_element::VectorElement;
use bpc_parser::ast::{Expr, ExprKind};
use bpc_resolver::DefKind;

fn scalar_of(element: VectorElement) -> Ty {
    match element {
        VectorElement::Int(kind) => Ty::Int(kind),
        VectorElement::F32 => Ty::F32,
        VectorElement::F64 => Ty::F64,
    }
}

fn vector_element(ty: &Ty) -> Option<(VectorElement, u8)> {
    match ty {
        Ty::Vector { element, lanes } => Some((*element, *lanes)),
        _ => None,
    }
}

impl Checker<'_> {
    pub(super) fn declare_simd_builtins(&mut self) {
        let any = Ty::Any;
        self.bind_fn("simd_max", vec![any.clone(), any.clone()], any.clone());
        self.bind_fn("simd_cmpeq", vec![any.clone(), any.clone()], any.clone());
        self.bind_fn("simd_movemask", vec![any.clone()], any.clone());
        self.bind_fn("simd_reduce_max", vec![any], Ty::Any);
    }

    pub(crate) fn try_infer_simd_builtin(&mut self, callee: &Expr, args: &[Expr]) -> Option<Ty> {
        let ExprKind::Identifier(name) = &callee.kind else {
            return None;
        };
        if !matches!(
            name.as_str(),
            "simd_max" | "simd_cmpeq" | "simd_movemask" | "simd_reduce_max"
        ) {
            return None;
        }
        let def = self.resolution.lookup_from_root(name)?;
        if !self
            .resolution
            .def(def)
            .is_some_and(|def| def.kind() == DefKind::BuiltinFunction)
        {
            return None;
        }
        let _ = self.check_expr(callee, None);
        let expected = if matches!(name.as_str(), "simd_max" | "simd_cmpeq") {
            2
        } else {
            1
        };
        let result = self.infer_simd_args(name, args, expected);
        self.types
            .insert(callee.span, self.lookup_ty(name).unwrap_or(Ty::Any));
        Some(result)
    }

    fn infer_simd_args(&mut self, name: &str, args: &[Expr], expected: usize) -> Ty {
        if args.len() != expected {
            self.error(
                "E0305",
                format!(
                    "function expects {expected} argument(s), found {}",
                    args.len()
                ),
                Self::call_args_span(args),
                "pass the exact number of arguments required by the SIMD operation",
            );
            for arg in args {
                let _ = self.check_expr(arg, None);
            }
            return Ty::Any;
        }
        match name {
            "simd_max" | "simd_cmpeq" => self.infer_simd_pair(name, args),
            "simd_movemask" => {
                let ty = self.check_expr(&args[0], None);
                if vector_element(&ty).is_none() {
                    self.simd_error("simd_movemask", "a vector argument", &ty, args[0].span);
                    return Ty::Int(IntKind::I64);
                }
                Ty::Int(IntKind::I64)
            }
            "simd_reduce_max" => {
                let ty = self.check_expr(&args[0], None);
                let Some((element, _)) = vector_element(&ty) else {
                    self.simd_error("simd_reduce_max", "a vector argument", &ty, args[0].span);
                    return Ty::Any;
                };
                scalar_of(element)
            }
            _ => Ty::Any,
        }
    }

    fn infer_simd_pair(&mut self, name: &str, args: &[Expr]) -> Ty {
        let left = self.check_expr(&args[0], None);
        if vector_element(&left).is_none() {
            self.simd_error(name, "a vector argument", &left, args[0].span);
            for arg in args.iter().skip(1) {
                let _ = self.check_expr(arg, None);
            }
            return Ty::Any;
        }
        let right = self.check_expr_with(
            &args[1],
            Some(&left),
            "E0306",
            "both SIMD operands must have the same vector type",
        );
        if vector_element(&right).is_none() {
            self.simd_error(name, "matching vector arguments", &right, args[1].span);
        }
        left
    }

    fn call_args_span(args: &[Expr]) -> bpc_diagnostics::ByteSpan {
        args.first().map_or_else(Self::empty_span, |arg| arg.span)
    }

    fn empty_span() -> bpc_diagnostics::ByteSpan {
        bpc_diagnostics::ByteSpan::saturating_new(0, 0)
    }

    fn simd_error(
        &mut self,
        name: &str,
        expected: &str,
        actual: &Ty,
        span: bpc_diagnostics::ByteSpan,
    ) {
        let actual = self.ty_name(actual);
        self.error(
            "E0306",
            format!("`{name}` expects {expected}, found `{actual}`"),
            span,
            "pass a vector of the matching element and lane shape",
        );
    }
}
