use crate::check_cache_canonical::CanonicalEncoder;
use crate::check_cache_canonical_expr::encode_expr;
use bpc_parser::ast::{
    AssignOp, BinaryOp, Block, FieldInit, ForCStmt, ForRangeStmt, LetKeyword, LetStmt, Literal,
    MatchArm, Pattern, SizeofOperand, Stmt, StmtKind, UnaryOp,
};

pub(crate) fn encode_block(encoder: &mut CanonicalEncoder, block: &Block) {
    encoder.count(block.statements.len());
    for statement in &block.statements {
        encode_stmt(encoder, statement);
    }
}

pub(crate) fn encode_stmt(encoder: &mut CanonicalEncoder, statement: &Stmt) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            encoder.tag(1);
            encode_let(encoder, let_stmt);
        }
        StmtKind::Expr(expr) => {
            encoder.tag(2);
            encode_expr(encoder, expr);
        }
        StmtKind::ForRange(for_range) => {
            encoder.tag(3);
            encode_for_range(encoder, for_range);
        }
        StmtKind::ForC(for_c) => {
            encoder.tag(4);
            encode_for_c(encoder, for_c);
        }
        StmtKind::While { condition, body } => {
            encoder.tag(5);
            encode_expr(encoder, condition);
            encode_block(encoder, body);
        }
        StmtKind::Loop(body) => {
            encoder.tag(6);
            encode_block(encoder, body);
        }
    }
}

fn encode_let(encoder: &mut CanonicalEncoder, let_stmt: &LetStmt) {
    encoder.tag(match let_stmt.keyword {
        LetKeyword::Let => 1,
        LetKeyword::Var => 2,
        LetKeyword::Const => 3,
    });
    encoder.flag(let_stmt.mutable);
    encoder.text(&let_stmt.name);
    encoder.flag(let_stmt.ty.is_some());
    if let Some(ty) = &let_stmt.ty {
        crate::check_cache_canonical_type::encode_type(encoder, ty);
    }
    encoder.flag(let_stmt.init.is_some());
    if let Some(init) = &let_stmt.init {
        encode_expr(encoder, init);
    }
}

fn encode_for_range(encoder: &mut CanonicalEncoder, for_range: &ForRangeStmt) {
    encoder.text(&for_range.name);
    encode_expr(encoder, &for_range.start);
    encode_expr(encoder, &for_range.end);
    encoder.flag(for_range.inclusive);
    encode_block(encoder, &for_range.body);
}

fn encode_for_c(encoder: &mut CanonicalEncoder, for_c: &ForCStmt) {
    encode_stmt(encoder, &for_c.init);
    encode_expr(encoder, &for_c.condition);
    encode_stmt(encoder, &for_c.step);
    encode_block(encoder, &for_c.body);
}

pub(crate) fn encode_field_init(encoder: &mut CanonicalEncoder, field: &FieldInit) {
    encoder.text(&field.name);
    encode_expr(encoder, &field.value);
}

pub(crate) fn encode_match_arm(encoder: &mut CanonicalEncoder, arm: &MatchArm) {
    encode_pattern(encoder, &arm.pattern);
    encoder.flag(arm.guard.is_some());
    if let Some(guard) = &arm.guard {
        encode_expr(encoder, guard);
    }
    encode_expr(encoder, &arm.body);
}

pub(crate) fn encode_sizeof(encoder: &mut CanonicalEncoder, operand: &SizeofOperand) {
    match operand {
        SizeofOperand::Type(ty) => {
            encoder.tag(1);
            crate::check_cache_canonical_type::encode_type(encoder, ty);
        }
        SizeofOperand::Expr(expr) => {
            encoder.tag(2);
            encode_expr(encoder, expr);
        }
    }
}

fn encode_pattern(encoder: &mut CanonicalEncoder, pattern: &Pattern) {
    match pattern {
        Pattern::Wildcard => encoder.tag(1),
        Pattern::Identifier(name) => {
            encoder.tag(2);
            encoder.text(name);
        }
        Pattern::Literal(literal) => {
            encoder.tag(3);
            encode_literal(encoder, literal);
        }
        Pattern::Path(segments) => {
            encoder.tag(4);
            encode_segments(encoder, segments);
        }
        Pattern::Variant { path, fields } => {
            encoder.tag(5);
            encode_segments(encoder, path);
            encoder.count(fields.len());
            for field in fields {
                encode_pattern(encoder, field);
            }
        }
    }
}

fn encode_segments(encoder: &mut CanonicalEncoder, segments: &[String]) {
    encoder.count(segments.len());
    for segment in segments {
        encoder.text(segment);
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

pub(crate) const fn binary_tag(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Add => 1,
        BinaryOp::Subtract => 2,
        BinaryOp::Multiply => 3,
        BinaryOp::Divide => 4,
        BinaryOp::Remainder => 5,
        BinaryOp::BitAnd => 6,
        BinaryOp::BitOr => 7,
        BinaryOp::BitXor => 8,
        BinaryOp::ShiftLeft => 9,
        BinaryOp::ShiftRight => 10,
        BinaryOp::Equal => 11,
        BinaryOp::NotEqual => 12,
        BinaryOp::Less => 13,
        BinaryOp::LessEqual => 14,
        BinaryOp::Greater => 15,
        BinaryOp::GreaterEqual => 16,
        BinaryOp::LogicalAnd => 17,
        BinaryOp::LogicalOr => 18,
    }
}

pub(crate) const fn unary_tag(op: UnaryOp) -> u8 {
    match op {
        UnaryOp::Negate => 1,
        UnaryOp::Not => 2,
        UnaryOp::BitNot => 3,
        UnaryOp::Reference => 4,
        UnaryOp::MutableReference => 5,
        UnaryOp::Dereference => 6,
    }
}

pub(crate) const fn assign_tag(op: AssignOp) -> u8 {
    match op {
        AssignOp::Assign => 1,
        AssignOp::AddAssign => 2,
        AssignOp::SubtractAssign => 3,
        AssignOp::MultiplyAssign => 4,
        AssignOp::DivideAssign => 5,
        AssignOp::RemainderAssign => 6,
        AssignOp::BitAndAssign => 7,
        AssignOp::BitOrAssign => 8,
        AssignOp::BitXorAssign => 9,
        AssignOp::ShiftLeftAssign => 10,
        AssignOp::ShiftRightAssign => 11,
    }
}
