use super::super::super::checker::Checker;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, NamedArguments};

#[derive(Clone, Debug)]
pub enum NamedCallPlan {
    Positional,
    Ordered(Vec<usize>),
    Invalid,
}

impl Checker<'_> {
    pub(crate) fn plan_named_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        call_span: ByteSpan,
        names: &NamedArguments,
    ) -> NamedCallPlan {
        let ExprKind::Identifier(callee_name) = &callee.kind else {
            self.reject_named_target(call_span);
            return NamedCallPlan::Invalid;
        };
        let parameters = self.named_parameters(callee_name);
        let Some(parameters) = parameters else {
            self.reject_named_target(call_span);
            return NamedCallPlan::Invalid;
        };
        if names.len() != args.len() {
            self.report_named_mismatch(call_span);
            return NamedCallPlan::Invalid;
        }
        if names.iter().any(Option::is_none) {
            self.error(
                "E0305",
                format!("cannot mix positional and named arguments in call to `{callee_name}`"),
                call_span,
                "name every argument or pass every argument positionally",
            );
            return NamedCallPlan::Invalid;
        }
        self.resolve_named_order(callee_name, &parameters, args, names, call_span)
    }

    fn named_parameters(&self, callee_name: &str) -> Option<Vec<String>> {
        if let Some(parameters) = self.function_params.get(callee_name) {
            return Some(parameters.clone());
        }
        let base = callee_name
            .find("::<")
            .and_then(|index| callee_name.get(..index))
            .unwrap_or(callee_name);
        if let Some(parameters) = self.function_params.get(base) {
            return Some(parameters.clone());
        }
        bpc_resolver::builtin_parameters(base)
            .map(|parameters| parameters.iter().map(|name| (*name).to_owned()).collect())
    }

    fn reject_named_target(&mut self, call_span: ByteSpan) {
        self.error(
            "E0305",
            "named arguments require a direct call to a named function".to_owned(),
            call_span,
            "call a declared function by name or pass positional arguments",
        );
    }

    fn report_named_mismatch(&mut self, call_span: ByteSpan) {
        self.error(
            "E0305",
            "named argument list does not match the call arguments".to_owned(),
            call_span,
            "pass one value for each declared parameter",
        );
    }

    fn resolve_named_order(
        &mut self,
        callee_name: &str,
        parameters: &[String],
        args: &[Expr],
        names: &NamedArguments,
        call_span: ByteSpan,
    ) -> NamedCallPlan {
        let mut assigned: Vec<Option<usize>> = vec![None; parameters.len()];
        let mut ordered: Vec<usize> = vec![0; parameters.len()];
        let mut valid = true;
        for (argument_index, name) in names.iter().enumerate() {
            let Some(name) = name else {
                continue;
            };
            let argument_span = args
                .get(argument_index)
                .map_or(call_span, |argument| argument.span);
            let Some(parameter_index) = parameters.iter().position(|param| param == name) else {
                let expected = parameters.join(", ");
                self.error(
                    "E0305",
                    format!("unknown named argument `{name}` for function `{callee_name}`"),
                    argument_span,
                    &format!("available parameters: {expected}"),
                );
                valid = false;
                continue;
            };
            if assigned[parameter_index].is_some() {
                self.error(
                    "E0305",
                    format!("duplicate named argument `{name}` for function `{callee_name}`"),
                    argument_span,
                    "pass each parameter exactly once",
                );
                valid = false;
                continue;
            }
            assigned[parameter_index] = Some(argument_index);
            ordered[parameter_index] = argument_index;
        }
        for (parameter_index, parameter) in parameters.iter().enumerate() {
            if assigned[parameter_index].is_none() {
                self.error(
                    "E0305",
                    format!("missing named argument `{parameter}` for function `{callee_name}`"),
                    call_span,
                    &format!("pass `{parameter}: value` in the call"),
                );
                valid = false;
            }
        }
        if valid {
            NamedCallPlan::Ordered(ordered)
        } else {
            NamedCallPlan::Invalid
        }
    }
}
