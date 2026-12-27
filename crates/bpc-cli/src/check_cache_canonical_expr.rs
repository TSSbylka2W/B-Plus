use crate::check_cache_canonical::CanonicalEncoder;
use crate::check_cache_canonical_stmt::{
    assign_tag, binary_tag, encode_block, encode_field_init, encode_match_arm, encode_sizeof,
    unary_tag,
};
use bpc_parser::ast::{Expr, ExprKind, Literal};

pub(crate) fn encode_expr(encoder: &mut CanonicalEncoder, expr: &Expr) {
    match &expr.kind {
        ExprKind::Literal(literal) => {
            encoder.tag(1);
            encode_literal(encoder, literal);
        }
        ExprKind::Identifier(name) => {
            encoder.tag(2);
            encoder.text(name);
        }
        ExprKind::Binary { op, left, right } => {
            encoder.tag(3);
            encoder.tag(binary_tag(*op));
            encode_expr(encoder, left);
            encode_expr(encoder, right);
        }
        ExprKind::Unary { op, operand } => {
            encoder.tag(4);
            encoder.tag(unary_tag(*op));
            encode_expr(encoder, operand);
        }
        ExprKind::Call { callee, args } => {
            encoder.tag(5);
            encode_expr(encoder, callee);
            encoder.count(args.len());
            for arg in args {
                encode_expr(encoder, arg);
            }
        }
        ExprKind::Member { object, name } => {
            encoder.tag(6);
            encode_expr(encoder, object);
            encoder.text(name);
        }
        ExprKind::Index { object, index } => {
            encoder.tag(7);
            encode_expr(encoder, object);
            encode_expr(encoder, index);
        }
        ExprKind::Array(elements) => {
            encoder.tag(8);
            encoder.count(elements.len());
            for element in elements {
                encode_expr(encoder, element);
            }
        }
        ExprKind::ArrayRepeat { element, count } => {
            encoder.tag(9);
            encode_expr(encoder, element);
            encoder.u64(*count);
        }
        ExprKind::StructLiteral { name, fields } => {
            encoder.tag(10);
            encoder.text(name);
            encoder.count(fields.len());
            for field in fields {
                encode_field_init(encoder, field);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            encoder.tag(11);
            encode_expr(encoder, condition);
            encode_block(encoder, then_branch);
            encoder.flag(else_branch.is_some());
            if let Some(branch) = else_branch {
                encode_expr(encoder, branch);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            encoder.tag(12);
            encode_expr(encoder, scrutinee);
            encoder.count(arms.len());
            for arm in arms {
                encode_match_arm(encoder, arm);
            }
        }
        ExprKind::Block(block) => {
            encoder.tag(13);
            encode_block(encoder, block);
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            encoder.tag(14);
            encoder.flag(start.is_some());
            if let Some(value) = start {
                encode_expr(encoder, value);
            }
            encoder.flag(end.is_some());
            if let Some(value) = end {
                encode_expr(encoder, value);
            }
            encoder.flag(*inclusive);
        }
        ExprKind::Assign { target, op, value } => {
            encoder.tag(15);
            encode_expr(encoder, target);
            encoder.tag(assign_tag(*op));
            encode_expr(encoder, value);
        }
        ExprKind::Return(value) => {
            encoder.tag(16);
            encoder.flag(value.is_some());
            if let Some(value) = value {
                encode_expr(encoder, value);
            }
        }
        ExprKind::Break => encoder.tag(17),
        ExprKind::Continue => encoder.tag(18),
        ExprKind::Try(value) => {
            encoder.tag(19);
            encode_expr(encoder, value);
        }
        ExprKind::Sizeof(operand) => {
            encoder.tag(20);
            encode_sizeof(encoder, operand);
        }
        ExprKind::Alignof(operand) => {
            encoder.tag(21);
            encode_sizeof(encoder, operand);
        }
        ExprKind::Cast { operand, target } => {
            encoder.tag(22);
            encode_expr(encoder, operand);
            crate::check_cache_canonical_type::encode_type(encoder, target);
        }
        ExprKind::Paren(inner) => {
            encoder.tag(23);
            encode_expr(encoder, inner);
        }
    }
    encoder.flag(expr.named_arguments.is_some());
    if let Some(names) = &expr.named_arguments {
        encoder.count(names.len());
        for name in names {
            match name {
                Some(name) => {
                    encoder.flag(true);
                    encoder.text(name);
                }
                None => encoder.flag(false),
            }
        }
    }
}

fn encode_literal(encoder: &mut CanonicalEncoder, literal: &Literal) {
    match literal {
        Literal::Int(text) => {
            encoder.tag(1);
            encoder.text(text);
        }
        Literal::Float(text) => {
            encoder.tag(2);
            encoder.text(text);
        }
        Literal::String(text) => {
            encoder.tag(3);
            encoder.text(text);
        }
        Literal::Char(text) => {
            encoder.tag(4);
            encoder.text(text);
        }
        Literal::Byte(text) => {
            encoder.tag(5);
            encoder.text(text);
        }
        Literal::ByteString(text) => {
            encoder.tag(6);
            encoder.text(text);
        }
        Literal::Bool(value) => {
            encoder.tag(7);
            encoder.flag(*value);
        }
        Literal::Null => encoder.tag(8),
    }
}
