use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, UnaryOp};
use std::collections::BTreeSet;

fn ip_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "ip"
        || lower.contains("addr")
        || lower.contains("ipv4")
        || lower.contains("octet")
        || lower.contains("loopback")
        || lower.contains("reserved")
        || lower.contains("private")
        || lower.contains("ssrf")
        || lower.ends_with("_ip")
        || lower.starts_with("ip_")
        || lower.contains("_ip_")
}

fn integer_literal(expr: &Expr) -> Option<u128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => crate::literal::parse_integer(text),
        ExprKind::Paren(inner) => integer_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => integer_literal(operand).map(|value| (!value).wrapping_neg()),
        _ => None,
    }
}

fn name_of(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Paren(inner) => name_of(inner),
        _ => None,
    }
}

fn contains_ip_name(expr: &Expr) -> bool {
    let mut found = false;
    walk::visit_expr(expr, &mut |inner| match &inner.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } if ip_name(name) => {
            found = true;
        }
        _ => {}
    });
    found
}

fn mask_like(value: u128) -> bool {
    value == 127 || (255..=0xFFFF_FFFF).contains(&value)
}

fn upper_identifier(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("MAX")
        || upper.contains("IPV4")
        || upper.contains("ADDR")
        || upper.contains("U32")
        || upper.contains("LIMIT")
}

fn is_zero(expr: &Expr) -> bool {
    integer_literal(expr) == Some(0)
}

const IPV4_MAX: u128 = 4_294_967_295;

fn upper_bound(op: BinaryOp, right: &Expr) -> bool {
    match op {
        BinaryOp::LessEqual => {
            integer_literal(right).is_some_and(|value| value >= IPV4_MAX)
                || matches!(&right.kind, ExprKind::Identifier(name) if upper_identifier(name))
        }
        BinaryOp::Less => {
            integer_literal(right).is_some_and(|value| value >= IPV4_MAX)
                || matches!(&right.kind, ExprKind::Identifier(name) if upper_identifier(name))
        }
        _ => false,
    }
}

fn block_upper_bounds(block: &Block) -> BTreeSet<String> {
    let mut bounded = BTreeSet::new();
    walk::visit_block(block, &mut |expr| {
        let ExprKind::Binary { op, left, right } = &expr.kind else {
            return;
        };
        if matches!(op, BinaryOp::LessEqual | BinaryOp::Less) {
            if let Some(name) = name_of(left)
                && upper_bound(*op, right)
            {
                bounded.insert(name.to_owned());
            }
            if let Some(name) = name_of(right)
                && upper_bound(*op, left)
            {
                bounded.insert(name.to_owned());
            }
        }
    });
    bounded
}

fn report_mask(ctx: &Context<'_>, out: &mut Vec<Diagnostic>, span: bpc_diagnostics::ByteSpan) {
    push(
        ctx,
        out,
        "E0565",
        "hand-written IPv4 bit mask is forbidden".to_owned(),
        span,
        "reuse the canonical `net_addr_is_reserved` / `net_addr_port_valid` helpers from `std/net.bplus` instead of casting IPv4 octets with literal masks",
    );
}

fn report_bound(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    span: bpc_diagnostics::ByteSpan,
    name: &str,
) {
    push(
        ctx,
        out,
        "E0565",
        format!("IPv4 check on `{name}` lacks the upper bound `{name} <= 4294967295`"),
        span,
        "validate every IPv4 address with `addr >= 0 && addr <= 4294967295` (0xFFFFFFFF) or call `net_addr_port_valid`",
    );
}

fn check_expr(
    ctx: &Context<'_>,
    expr: &Expr,
    ip_context: bool,
    bounded: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::Binary {
            op: BinaryOp::BitAnd,
            left,
            right,
        } => {
            let mask = integer_literal(left)
                .or_else(|| integer_literal(right))
                .filter(|value| mask_like(*value));
            if mask.is_some() && (ip_context || contains_ip_name(left) || contains_ip_name(right)) {
                report_mask(ctx, out, expr.span);
            }
        }
        ExprKind::Binary { op, left, right }
            if matches!(op, BinaryOp::GreaterEqual | BinaryOp::Greater) && is_zero(right) =>
        {
            if let Some(name) = name_of(left)
                && ip_name(name)
                && !bounded.contains(name)
            {
                report_bound(ctx, out, expr.span, name);
            }
        }
        ExprKind::Binary { op, left, right }
            if matches!(op, BinaryOp::LessEqual | BinaryOp::Less) && is_zero(left) =>
        {
            if let Some(name) = name_of(right)
                && ip_name(name)
                && !bounded.contains(name)
            {
                report_bound(ctx, out, expr.span, name);
            }
        }
        _ => {}
    }
}

fn scan_block(
    ctx: &Context<'_>,
    block: &Block,
    ip_context: bool,
    bounded: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    walk::visit_block(block, &mut |expr| {
        check_expr(ctx, expr, ip_context, bounded, out);
    });
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        let ip_context = ip_name(&function.name);
        let bounded = block_upper_bounds(&function.body);
        scan_block(ctx, &function.body, ip_context, &bounded, out);
    });
    for test in ctx.program.tests() {
        let bounded = block_upper_bounds(&test.body);
        scan_block(ctx, &test.body, false, &bounded, out);
    }
}
