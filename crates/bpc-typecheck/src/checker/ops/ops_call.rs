use super::super::Checker;
use super::named::NamedCallPlan;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, NamedArguments};
use bpc_resolver::DefKind;

type ParameterBounds = Option<(u64, Option<u64>)>;

impl Checker<'_> {
    pub(crate) fn infer_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        call_span: ByteSpan,
        named: Option<&NamedArguments>,
    ) -> Ty {
        if named.is_none() {
            if let Some(ty) = self.try_infer_simd_builtin(callee, args) {
                return ty;
            }
            if let Some(ty) = self.try_infer_scan_method(callee, args) {
                return ty;
            }
            if let Some(ty) = self.try_infer_abort_method(callee, args) {
                return ty;
            }
            if let Some(ty) = self.try_infer_enum_variant(callee, args) {
                return ty;
            }
        }
        let plan = named.map_or(NamedCallPlan::Positional, |mapping| {
            self.plan_named_call(callee, args, call_span, mapping)
        });
        let bounded_name = match &callee.kind {
            ExprKind::Identifier(name) if self.bounded_functions.contains_key(name) => {
                Some(name.clone())
            }
            _ => None,
        };
        let previous_direct = self.bounded_callee_direct;
        self.bounded_callee_direct = bounded_name.is_some();
        let callee_ty = self.check_expr(callee, None);
        self.bounded_callee_direct = previous_direct;
        let bounds = bounded_name.and_then(|name| self.bounded_functions.get(&name).cloned());
        if let NamedCallPlan::Ordered(order) = &plan
            && matches!(callee_ty, Ty::Fn { .. } | Ty::Any)
        {
            self.named_call_order.insert(call_span, order.clone());
        }
        match callee_ty {
            Ty::Fn { params, ret } => {
                self.check_function_arguments(callee, args, &params, bounds.as_deref(), &plan);
                *ret
            }
            Ty::Any => {
                for arg in args {
                    self.check_expr(arg, None);
                }
                Ty::Any
            }
            other => {
                let name = self.ty_name(&other);
                self.error(
                    "E0304",
                    format!("value of type `{name}` is not callable"),
                    callee.span,
                    "call a function or a function value",
                );
                for arg in args {
                    self.check_expr(arg, None);
                }
                Ty::Any
            }
        }
    }

    fn check_function_arguments(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        params: &[Ty],
        bounds: Option<&[ParameterBounds]>,
        plan: &NamedCallPlan,
    ) {
        if matches!(plan, NamedCallPlan::Invalid) {
            for arg in args {
                self.check_expr(arg, None);
            }
            return;
        }
        if matches!(plan, NamedCallPlan::Positional) {
            if args.len() != params.len() {
                let expected = params.len();
                let found = args.len();
                self.error(
                    "E0305",
                    format!("function expects {expected} argument(s), found {found}"),
                    callee.span,
                    "pass the exact number of arguments declared by the function",
                );
            }
            if self.is_len_builtin(callee) {
                self.check_len_arguments(args);
                return;
            }
        }
        for (parameter_index, parameter) in params.iter().enumerate() {
            let argument_index = match plan {
                NamedCallPlan::Ordered(order) => order.get(parameter_index).copied(),
                _ => Some(parameter_index),
            };
            let Some(argument_index) = argument_index else {
                continue;
            };
            let Some(argument) = args.get(argument_index) else {
                continue;
            };
            let checked = self.check_expr_with(
                argument,
                Some(parameter),
                "E0306",
                "argument type must match the parameter type",
            );
            if matches!(parameter, Ty::Array { length: None, .. })
                && matches!(checked, Ty::Array { length: None, .. })
            {
                let mut origins = self.expr_origins(argument.span);
                origins.extend(self.place_paths(argument));
                self.register_slice_argument(&origins, argument.span);
            }
            if let Some((min, max)) = bounds
                .and_then(|bounds| bounds.get(parameter_index))
                .copied()
                .flatten()
            {
                self.check_bounded_argument(argument, min, max);
            }
        }
        if matches!(plan, NamedCallPlan::Positional) {
            for argument in args.iter().skip(params.len()) {
                self.check_expr(argument, None);
            }
        }
    }

    fn check_len_arguments(&mut self, args: &[Expr]) {
        for arg in args {
            let arg_ty = self.check_expr(arg, None);
            let valid = matches!(arg_ty, Ty::Array { .. } | Ty::Any);
            if !valid {
                let name = self.ty_name(&arg_ty);
                self.error(
                    "E0306",
                    format!("`len` expects an array or slice, found `{name}`"),
                    arg.span,
                    "pass an array or a slice to `len`",
                );
            }
        }
    }

    fn check_bounded_argument(&mut self, arg: &Expr, min: u64, max: Option<u64>) {
        let actual = self.types.get(&arg.span).cloned();
        let length = match actual {
            Some(Ty::Array {
                length: Some(length),
                ..
            }) => Some(length),
            _ => None,
        };
        let valid =
            length.is_some_and(|length| length >= min && max.is_none_or(|max| length <= max));
        if !valid {
            let upper = max.map_or_else(String::new, |value| format!("..{value}"));
            self.error(
                "E0323",
                format!(
                    "bounded slice `Bytes<{min}{upper}>` needs a statically known length in range"
                ),
                arg.span,
                "pass an array whose length fits the declared minimum and maximum",
            );
        }
    }

    fn try_infer_enum_variant(&mut self, callee: &Expr, args: &[Expr]) -> Option<Ty> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return None;
        };
        let ExprKind::Identifier(base) = &object.kind else {
            return None;
        };
        let def_id = self.resolution.lookup_from_root(base)?;
        if !self
            .resolution
            .def(def_id)
            .is_some_and(|def| def.kind() == DefKind::EnumType)
        {
            return None;
        }
        let enum_ty = Ty::Named(def_id);
        self.types.insert(object.span, enum_ty.clone());
        self.types.insert(callee.span, enum_ty.clone());
        if let Some(fields) = self.enum_variant_fields(def_id, name) {
            if args.len() != fields.len() {
                self.error(
                    "E0305",
                    format!(
                        "variant `{name}` expects {} argument(s), found {}",
                        fields.len(),
                        args.len()
                    ),
                    callee.span,
                    "pass the exact number of payload values declared by the variant",
                );
            }
            for (index, arg) in args.iter().enumerate() {
                if let Some(field_ty) = fields.get(index) {
                    self.check_expr_with(
                        arg,
                        Some(field_ty),
                        "E0306",
                        "payload type must match the variant field type",
                    );
                } else {
                    self.check_expr(arg, None);
                }
            }
        } else {
            for arg in args {
                self.check_expr(arg, None);
            }
        }
        Some(enum_ty)
    }

    fn is_len_builtin(&self, callee: &Expr) -> bool {
        let ExprKind::Identifier(name) = &callee.kind else {
            return false;
        };
        if name != "len" {
            return false;
        }
        let Some(def) = self.resolution.lookup_from_root(name) else {
            return false;
        };
        self.resolution
            .def(def)
            .is_some_and(|def| def.kind() == DefKind::BuiltinFunction)
    }
}
