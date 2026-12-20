use crate::expr::{HirExpr, HirExprKind, HirLiteral};
use crate::ids::FunctionId;
use crate::module::{BuiltinFunction, HirFunction, HirFunctionKind};
use crate::stmt::{HirBlock, HirStmt, HirStmtKind};
use bpc_diagnostics::ByteSpan;
use bpc_typecheck::{IntKind, Ty};

pub(super) fn pin_core(function: &bpc_parser::ast::FunctionItem) -> Option<u64> {
    if let Some(attribute) = function
        .attributes
        .iter()
        .find(|attribute| attribute.name == "pin_core")
        && let Some(core) = attribute
            .arg
            .as_deref()
            .and_then(|arg| arg.replace('_', "").parse::<u64>().ok())
        && core <= 63
    {
        return Some(core);
    }
    function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "hot_path")
        .then_some(0)
}

pub(super) fn prepend_pin(
    functions: &[HirFunction],
    body: &mut HirBlock,
    core: u64,
    span: ByteSpan,
) {
    let Some(pin_id) = pin_builtin(functions) else {
        return;
    };
    let i64_ty = Ty::Int(IntKind::I64);
    let callee = HirExpr::new(HirExprKind::Function(pin_id), Ty::Any, span);
    let arg = HirExpr::new(
        HirExprKind::Literal(HirLiteral::Int {
            value: u128::from(core),
            text: core.to_string(),
        }),
        i64_ty.clone(),
        span,
    );
    let call = HirExpr::new(
        HirExprKind::Call {
            callee: Box::new(callee),
            args: vec![arg],
        },
        i64_ty,
        span,
    );
    body.statements
        .insert(0, HirStmt::new(HirStmtKind::Expr(call), span));
}

fn pin_builtin(functions: &[HirFunction]) -> Option<FunctionId> {
    functions
        .iter()
        .find(|function| {
            matches!(
                function.kind,
                HirFunctionKind::Builtin(BuiltinFunction::PinCurrentThread)
            )
        })
        .map(|function| function.id)
}
