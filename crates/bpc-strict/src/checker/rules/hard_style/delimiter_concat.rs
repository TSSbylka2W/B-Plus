use super::super::extended::walk;
use super::struct_repeat::fingerprint;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, FunctionItem, Literal, UnaryOp};

const DELIMITERS: [&str; 22] = [
    "|", ":", ",", "\n", "\r\n", "\r", ";", "/", ".", "=", "&", "?", "#", "-", "_", " ", "\t", "@",
    "+", "%", "\\", "~",
];

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

fn callee_name(expr: &Expr) -> Option<&str> {
    match &strip(expr).kind {
        ExprKind::Call { callee, .. } => match &strip(callee).kind {
            ExprKind::Identifier(name) => Some(name.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn string_literal(expr: &Expr) -> Option<&str> {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn int_literal(expr: &Expr) -> Option<i128> {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "").parse::<i128>().ok(),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => int_literal(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

fn byte_value(expr: &Expr) -> Option<u8> {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::String(text) | Literal::ByteString(text)) => {
            let bytes = text.as_bytes();
            (bytes.len() == 1).then(|| bytes[0])
        }
        ExprKind::Literal(Literal::Char(text)) => {
            let bytes = text.as_bytes();
            (bytes.len() == 1).then(|| bytes[0])
        }
        ExprKind::Literal(Literal::Byte(text)) => {
            let bytes = text.as_bytes();
            (bytes.len() == 1).then(|| bytes[0])
        }
        ExprKind::Literal(Literal::Int(_)) => int_literal(expr)
            .filter(|value| (0..=255).contains(value))
            .and_then(|value| u8::try_from(value).ok()),
        _ => None,
    }
}

fn arg_index(expr: &Expr, names: &[&str], fallback: usize) -> usize {
    if let Some(named) = &expr.named_arguments
        && let Some(index) = named
            .iter()
            .position(|name| name.as_deref().is_some_and(|value| names.contains(&value)))
    {
        return index;
    }
    fallback
}

fn is_delimiter(expr: &Expr) -> Option<u8> {
    let text = string_literal(expr)?;
    DELIMITERS
        .contains(&text)
        .then(|| text.as_bytes().first().copied())
        .flatten()
}

struct Validation {
    start: u32,
    input: String,
    byte: u8,
}

fn find_validations(function: &FunctionItem) -> Vec<Validation> {
    let mut validations = Vec::new();
    walk::visit_block(&function.body, &mut |expr| {
        let ExprKind::Binary { op, left, right } = &expr.kind else {
            return;
        };
        let call = match op {
            BinaryOp::Less if int_literal(right) == Some(0) => strip(left),
            BinaryOp::Greater if int_literal(left) == Some(0) => strip(right),
            _ => return,
        };
        if callee_name(call) != Some("str_find_byte") {
            return;
        }
        let ExprKind::Call { args, .. } = &strip(call).kind else {
            return;
        };
        let text_at = arg_index(call, &["text"], 0);
        let byte_at = arg_index(call, &["byte_val"], 1);
        let start_at = arg_index(call, &["start"], 2);
        let Some(text) = args.get(text_at) else {
            return;
        };
        let Some(byte_expr) = args.get(byte_at) else {
            return;
        };
        let Some(byte) = byte_value(byte_expr) else {
            return;
        };
        if args
            .get(start_at)
            .and_then(int_literal)
            .is_some_and(|value| value != 0)
        {
            return;
        }
        validations.push(Validation {
            start: expr.span.start(),
            input: fingerprint(text),
            byte,
        });
    });
    validations
}

fn check_call(
    ctx: &Context<'_>,
    expr: &Expr,
    validations: &[Validation],
    out: &mut Vec<Diagnostic>,
) {
    if callee_name(expr) != Some("str_concat") {
        return;
    }
    let ExprKind::Call { args, .. } = &strip(expr).kind else {
        return;
    };
    if args.len() != 2 {
        return;
    }
    let text_at = arg_index(expr, &["text", "first", "left"], 0);
    let delim_at = usize::from(text_at == 0);
    let (delimiter, input) = if let Some(delimiter) = args.get(delim_at).and_then(is_delimiter)
        && args.get(text_at).is_some()
    {
        (delimiter, &args[text_at])
    } else if let Some(delimiter) = args.get(text_at).and_then(is_delimiter)
        && args.get(delim_at).is_some()
    {
        (delimiter, &args[delim_at])
    } else {
        return;
    };
    let key = fingerprint(input);
    let validated = validations.iter().any(|validation| {
        validation.start < expr.span.start()
            && validation.input == key
            && validation.byte == delimiter
    });
    if !validated {
        push(
            ctx,
            out,
            "E0577",
            format!(
                "`str_concat` joins an input with delimiter literal without validating that the input does not contain it (byte {delimiter})"
            ),
            expr.span,
            "validate the input before concatenating: `if str_find_byte(text: input, byte_val: DELIM, start: 0) < 0 { ... }`, so attacker-controlled data cannot forge fields",
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        let validations = find_validations(function);
        walk::visit_block(&function.body, &mut |expr| {
            check_call(ctx, expr, &validations, out);
        });
    });
}
