use crate::ast::{Expr, ExprKind, MatchArm, Pattern};
use crate::try_desugar::{TryDesugar, TryTarget};
use bpc_diagnostics::ByteSpan;

pub fn lower_try(
    inner: Expr,
    span: ByteSpan,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> Expr {
    let arms = match target {
        TryTarget::Result => result_arms(enum_name, pass),
        TryTarget::Option => option_arms(enum_name, pass),
    };
    Expr::new(
        ExprKind::Match {
            scrutinee: Box::new(inner),
            arms,
        },
        span,
    )
}

fn result_arms(enum_name: &str, pass: &mut TryDesugar) -> Vec<MatchArm> {
    let ok_binding = pass.next_binding("ok");
    let err_binding = pass.next_binding("err");
    let ok_pattern = Pattern::Variant {
        path: vec![enum_name.to_owned(), "Ok".to_owned()],
        fields: vec![Pattern::Identifier(ok_binding.clone())],
    };
    let err_pattern = Pattern::Variant {
        path: vec![enum_name.to_owned(), "Err".to_owned()],
        fields: vec![Pattern::Identifier(err_binding.clone())],
    };
    let ok_span = pass.fresh_span();
    let ok_body = Expr::new(ExprKind::Identifier(ok_binding), ok_span);
    let err_value = variant_call(enum_name, "Err", err_binding, pass);
    let ret_span = pass.fresh_span();
    let err_body = Expr::new(ExprKind::Return(Some(Box::new(err_value))), ret_span);
    let ok_arm_span = pass.fresh_span();
    let err_arm_span = pass.fresh_span();
    vec![
        MatchArm {
            pattern: ok_pattern,
            guard: None,
            body: ok_body,
            span: ok_arm_span,
        },
        MatchArm {
            pattern: err_pattern,
            guard: None,
            body: err_body,
            span: err_arm_span,
        },
    ]
}

fn option_arms(enum_name: &str, pass: &mut TryDesugar) -> Vec<MatchArm> {
    let some_binding = pass.next_binding("ok");
    let some_pattern = Pattern::Variant {
        path: vec![enum_name.to_owned(), "Some".to_owned()],
        fields: vec![Pattern::Identifier(some_binding.clone())],
    };
    let none_pattern = Pattern::Path(vec![enum_name.to_owned(), "None".to_owned()]);
    let some_span = pass.fresh_span();
    let some_body = Expr::new(ExprKind::Identifier(some_binding), some_span);
    let none_value = variant_member(enum_name, "None", pass);
    let ret_span = pass.fresh_span();
    let none_body = Expr::new(ExprKind::Return(Some(Box::new(none_value))), ret_span);
    let some_arm_span = pass.fresh_span();
    let none_arm_span = pass.fresh_span();
    vec![
        MatchArm {
            pattern: some_pattern,
            guard: None,
            body: some_body,
            span: some_arm_span,
        },
        MatchArm {
            pattern: none_pattern,
            guard: None,
            body: none_body,
            span: none_arm_span,
        },
    ]
}

fn variant_member(enum_name: &str, variant: &str, pass: &mut TryDesugar) -> Expr {
    let object_span = pass.fresh_span();
    let object = Expr::new(ExprKind::Identifier(enum_name.to_owned()), object_span);
    let span = pass.fresh_span();
    Expr::new(
        ExprKind::Member {
            object: Box::new(object),
            name: variant.to_owned(),
        },
        span,
    )
}

fn variant_call(enum_name: &str, variant: &str, binding: String, pass: &mut TryDesugar) -> Expr {
    let callee = variant_member(enum_name, variant, pass);
    let arg_span = pass.fresh_span();
    let arg = Expr::new(ExprKind::Identifier(binding), arg_span);
    let span = pass.fresh_span();
    Expr::new(
        ExprKind::Call {
            callee: Box::new(callee),
            args: vec![arg],
        },
        span,
    )
}
