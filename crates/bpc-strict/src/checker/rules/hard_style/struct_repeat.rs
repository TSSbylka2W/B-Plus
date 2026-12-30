use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Expr, ExprKind, Literal};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const MIN_FIELDS: usize = 3;
const MIN_REPEATS: usize = 3;

fn literal_key(literal: &Literal) -> String {
    match literal {
        Literal::Int(text)
        | Literal::Float(text)
        | Literal::String(text)
        | Literal::Char(text)
        | Literal::Byte(text)
        | Literal::ByteString(text) => format!("{text:?}"),
        Literal::Bool(value) => value.to_string(),
        Literal::Null => "null".to_owned(),
    }
}

fn key(expr: &Expr, output: &mut String) {
    match &expr.kind {
        ExprKind::Literal(literal) => {
            let _ = write!(output, "L({})", literal_key(literal));
        }
        ExprKind::Identifier(name) => {
            let _ = write!(output, "I({name})");
        }
        ExprKind::Binary { op, left, right } => {
            let _ = write!(output, "B({op:?},");
            key(left, output);
            output.push(',');
            key(right, output);
            output.push(')');
        }
        ExprKind::Unary { op, operand } => {
            let _ = write!(output, "U({op:?},");
            key(operand, output);
            output.push(')');
        }
        ExprKind::Call { callee, args } => {
            output.push_str("C(");
            key(callee, output);
            for arg in args {
                output.push(',');
                key(arg, output);
            }
            output.push(')');
        }
        ExprKind::Member { object, name } => {
            output.push_str("M(");
            key(object, output);
            let _ = write!(output, ",{name})");
        }
        ExprKind::Index { object, index } => {
            output.push_str("X(");
            key(object, output);
            output.push(',');
            key(index, output);
            output.push(')');
        }
        ExprKind::Array(elements) => {
            output.push_str("A(");
            for element in elements {
                key(element, output);
                output.push(',');
            }
            output.push(')');
        }
        ExprKind::ArrayRepeat { element, count } => {
            let _ = write!(output, "R({count},");
            key(element, output);
            output.push(')');
        }
        ExprKind::StructLiteral { name, fields } => {
            let _ = write!(output, "S({name}");
            for field in fields {
                let _ = write!(output, ",{}=", field.name);
                key(&field.value, output);
            }
            output.push(')');
        }
        _ => key_compound(expr, output),
    }
}

fn key_compound(expr: &Expr, output: &mut String) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            output.push_str("F(");
            key(condition, output);
            output.push(',');
            for statement in &then_branch.statements {
                let _ = write!(output, "{statement:?};");
            }
            if let Some(branch) = else_branch {
                output.push(',');
                key(branch, output);
            }
            output.push(')');
        }
        ExprKind::Match { scrutinee, arms } => {
            output.push_str("T(");
            key(scrutinee, output);
            for arm in arms {
                let _ = write!(output, ",{:?}=>", arm.pattern);
                key(&arm.body, output);
            }
            output.push(')');
        }
        ExprKind::Block(block) => {
            let _ = write!(output, "K({:?})", block.statements);
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            let _ = write!(output, "G({inclusive},");
            if let Some(start) = start {
                key(start, output);
            }
            output.push(',');
            if let Some(end) = end {
                key(end, output);
            }
            output.push(')');
        }
        ExprKind::Assign { target, op, value } => {
            let _ = write!(output, "Q({op:?},");
            key(target, output);
            output.push(',');
            key(value, output);
            output.push(')');
        }
        ExprKind::Return(value) => {
            output.push_str("Z(");
            if let Some(value) = value {
                key(value, output);
            }
            output.push(')');
        }
        ExprKind::Break => output.push_str("BREAK"),
        ExprKind::Continue => output.push_str("CONTINUE"),
        ExprKind::Try(inner) | ExprKind::Paren(inner) => {
            output.push_str("P(");
            key(inner, output);
            output.push(')');
        }
        ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => {
            let _ = write!(output, "O({operand:?})");
        }
        ExprKind::Cast { operand, target } => {
            let _ = write!(output, "K({target:?},");
            key(operand, output);
            output.push(')');
        }
        _ => {}
    }
}

pub(super) fn fingerprint(expr: &Expr) -> String {
    let mut output = String::new();
    key(expr, &mut output);
    output
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        let mut counts: BTreeMap<String, (usize, String, bpc_diagnostics::ByteSpan)> =
            BTreeMap::new();
        walk::visit_block(&function.body, &mut |expr| {
            let ExprKind::StructLiteral { name, fields } = &expr.kind else {
                return;
            };
            if fields.len() < MIN_FIELDS {
                return;
            }
            let mut fingerprint = String::new();
            key(expr, &mut fingerprint);
            let entry = counts
                .entry(fingerprint)
                .or_insert_with(|| (0, name.clone(), expr.span));
            entry.0 += 1;
        });
        for (count, name, span) in counts.values() {
            if *count < MIN_REPEATS {
                continue;
            }
            push(
                ctx,
                out,
                "E0571",
                format!(
                    "struct literal `{name}` is repeated {count} times in `fn {}`; extract a pure constructor",
                    function.name
                ),
                *span,
                "return the literal from one `pure fn` constructor (for example `proc_parse_error()`) and reuse it on every exit path",
            );
        }
    });
}
