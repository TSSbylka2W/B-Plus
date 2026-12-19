use super::{
    Binding, ClosureValue, Context, Env, Expr, ExprKind, FunctionItem, Item, ItemKind, Param, Stmt,
};
use std::collections::BTreeMap;

type SpecialArgs = (Vec<Param>, Vec<Expr>, Vec<(String, ClosureValue)>, Env);

impl Context<'_> {
    pub(super) fn specialize_call(
        &mut self,
        target_name: &str,
        args: &mut Vec<Expr>,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
        callee: &mut Expr,
    ) -> bool {
        let closures = self.collect_closure_args(args, env, prelude);
        if !closures.iter().any(Option::is_some) {
            return false;
        }
        let Some(target) = self.functions.get(target_name).cloned() else {
            return false;
        };
        if !target.type_params.is_empty() || !target.const_params.is_empty() {
            let span = callee.span;
            let message =
                format!("cannot pass a capturing closure to generic function `{target_name}`");
            self.error(span, message);
            return true;
        }
        let callee_span = callee.span;
        let spec_name = self.next_special_name();
        let (spec_params, call_args, closure_bindings, mut spec_env) =
            self.build_special_args(&target, &closures, args, env, prelude);
        for (name, value) in closure_bindings {
            if let Some(scope) = spec_env.first_mut() {
                scope.insert(name, Binding::Closure(value));
            }
        }
        let mut spec = target;
        spec.name.clone_from(&spec_name);
        spec.params = spec_params;
        self.walk_scope(&mut spec.body, &mut spec_env);
        let item_span = self.spans.span();
        self.generated.push(Item {
            kind: ItemKind::Function(spec),
            span: item_span,
        });
        *args = call_args;
        *callee = Expr::new(ExprKind::Identifier(spec_name), callee_span);
        true
    }

    fn collect_closure_args(
        &mut self,
        args: &[Expr],
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) -> Vec<Option<ClosureValue>> {
        let mut closures: Vec<Option<ClosureValue>> = Vec::with_capacity(args.len());
        for arg in args {
            let value = if let ExprKind::Identifier(name) = &arg.kind {
                if let Some(Binding::Closure(value)) = super::lookup(env, name) {
                    Some(value)
                } else if self.closures.contains_key(name) {
                    self.capture_literal(name, env, prelude, true)
                } else {
                    None
                }
            } else {
                None
            };
            closures.push(value);
        }
        closures
    }

    fn build_special_args(
        &mut self,
        target: &FunctionItem,
        closures: &[Option<ClosureValue>],
        args: &mut [Expr],
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) -> SpecialArgs {
        let mut spec_env = vec![BTreeMap::new()];
        let mut spec_params = Vec::new();
        let mut call_args = Vec::new();
        let mut closure_bindings = Vec::new();
        for (index, arg) in args.iter_mut().enumerate() {
            let closure = closures.get(index).cloned().flatten();
            if let Some(value) = closure {
                let original_param = target.params.get(index).cloned();
                let types = self
                    .capture_params
                    .get(&value.function)
                    .map_or_else(Vec::new, |items| {
                        items.iter().map(|param| param.ty.clone()).collect()
                    });
                let mut cap_names = Vec::new();
                for (capture_index, capture) in value.captures.iter().enumerate() {
                    let ty = types
                        .get(capture_index)
                        .cloned()
                        .unwrap_or_else(|| self.infer_type(capture, env));
                    let name = self.next_cap_name();
                    spec_params.push(Param {
                        name: name.clone(),
                        ty: ty.clone(),
                    });
                    if let Some(scope) = spec_env.first_mut() {
                        scope.insert(name.clone(), Binding::Value(ty));
                    }
                    let ident = self.spans.ident(&name);
                    cap_names.push(ident);
                    call_args.push(capture.clone());
                }
                if let Some(param) = original_param {
                    closure_bindings.push((
                        param.name,
                        ClosureValue {
                            function: value.function,
                            captures: cap_names,
                        },
                    ));
                }
            } else {
                self.walk_expr(arg, env, prelude);
                call_args.push(arg.clone());
                if let Some(param) = target.params.get(index) {
                    spec_params.push(param.clone());
                    if let Some(scope) = spec_env.first_mut() {
                        scope.insert(param.name.clone(), Binding::Value(param.ty.clone()));
                    }
                }
            }
        }
        (spec_params, call_args, closure_bindings, spec_env)
    }
}
