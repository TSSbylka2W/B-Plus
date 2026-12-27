use bpc_parser::ast::{
    Block, Expr, ExprKind, Literal, MatchArm, Pattern, SizeofOperand, Stmt, StmtKind, TypeExpr,
};
use std::hash::{Hash, Hasher};

pub(super) struct Digest {
    hasher: std::collections::hash_map::DefaultHasher,
    nodes: usize,
}

impl Digest {
    pub(super) fn new() -> Self {
        Self {
            hasher: std::collections::hash_map::DefaultHasher::new(),
            nodes: 0,
        }
    }

    fn tag(&mut self, tag: u8) {
        self.nodes += 1;
        tag.hash(&mut self.hasher);
    }

    fn text(&mut self, text: &str) {
        text.hash(&mut self.hasher);
    }

    pub(super) fn finish(self) -> (u64, usize) {
        (self.hasher.finish(), self.nodes)
    }
}

fn hash_expr(expr: &Expr, digest: &mut Digest) {
    match &expr.kind {
        ExprKind::Literal(literal) => {
            digest.tag(1);
            match literal {
                Literal::Int(text)
                | Literal::Float(text)
                | Literal::String(text)
                | Literal::Char(text)
                | Literal::Byte(text)
                | Literal::ByteString(text) => digest.text(text),
                Literal::Bool(value) => digest.text(&value.to_string()),
                Literal::Null => digest.text("null"),
            }
        }
        ExprKind::Identifier(name) => {
            digest.tag(2);
            digest.text(name);
        }
        ExprKind::Binary { op, left, right } => {
            digest.tag(3);
            digest.text(&format!("{op:?}"));
            hash_expr(left, digest);
            hash_expr(right, digest);
        }
        ExprKind::Unary { op, operand } => {
            digest.tag(4);
            digest.text(&format!("{op:?}"));
            hash_expr(operand, digest);
        }
        ExprKind::Call { callee, args } => {
            digest.tag(5);
            hash_expr(callee, digest);
            for arg in args {
                hash_expr(arg, digest);
            }
            if let Some(names) = &expr.named_arguments {
                digest.text(&format!("{names:?}"));
            }
        }
        _ => hash_expr_rest(expr, digest),
    }
}

fn hash_expr_rest(expr: &Expr, digest: &mut Digest) {
    match &expr.kind {
        ExprKind::Member { object, name } => {
            digest.tag(6);
            hash_expr(object, digest);
            digest.text(name);
        }
        ExprKind::Index { object, index } => {
            digest.tag(7);
            hash_expr(object, digest);
            hash_expr(index, digest);
        }
        ExprKind::Array(elements) => {
            digest.tag(8);
            for element in elements {
                hash_expr(element, digest);
            }
        }
        ExprKind::ArrayRepeat { element, count } => {
            digest.tag(9);
            hash_expr(element, digest);
            count.hash(&mut digest.hasher);
        }
        ExprKind::StructLiteral { name, fields } => {
            digest.tag(10);
            digest.text(name);
            for field in fields {
                digest.text(&field.name);
                hash_expr(&field.value, digest);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            digest.tag(11);
            hash_expr(condition, digest);
            hash_block(then_branch, digest);
            if let Some(branch) = else_branch {
                hash_expr(branch, digest);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            digest.tag(12);
            hash_expr(scrutinee, digest);
            for arm in arms {
                hash_match_arm(arm, digest);
            }
        }
        ExprKind::Block(block) => {
            digest.tag(13);
            hash_block(block, digest);
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            digest.tag(14);
            inclusive.hash(&mut digest.hasher);
            if let Some(start) = start {
                hash_expr(start, digest);
            }
            if let Some(end) = end {
                hash_expr(end, digest);
            }
        }
        ExprKind::Assign { target, op, value } => {
            digest.tag(15);
            digest.text(&format!("{op:?}"));
            hash_expr(target, digest);
            hash_expr(value, digest);
        }
        ExprKind::Return(value) => {
            digest.tag(16);
            if let Some(value) = value {
                hash_expr(value, digest);
            }
        }
        ExprKind::Break => digest.tag(17),
        ExprKind::Continue => digest.tag(18),
        ExprKind::Try(inner) => {
            digest.tag(19);
            hash_expr(inner, digest);
        }
        ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => {
            digest.tag(20);
            hash_sizeof(operand, digest);
        }
        ExprKind::Cast { operand, target } => {
            digest.tag(21);
            hash_expr(operand, digest);
            hash_ty(target, digest);
        }
        ExprKind::Paren(inner) => {
            digest.tag(22);
            hash_expr(inner, digest);
        }
        _ => {}
    }
}

fn hash_sizeof(operand: &SizeofOperand, digest: &mut Digest) {
    match operand {
        SizeofOperand::Type(ty) => hash_ty(ty, digest),
        SizeofOperand::Expr(inner) => hash_expr(inner, digest),
    }
}

fn hash_ty(ty: &TypeExpr, digest: &mut Digest) {
    digest.text(&ty.render());
}

fn hash_pattern(pattern: &Pattern, digest: &mut Digest) {
    digest.text(&format!("{pattern:?}"));
}

fn hash_match_arm(arm: &MatchArm, digest: &mut Digest) {
    hash_pattern(&arm.pattern, digest);
    if let Some(guard) = &arm.guard {
        hash_expr(guard, digest);
    }
    hash_expr(&arm.body, digest);
}

fn hash_stmt(statement: &Stmt, digest: &mut Digest) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            digest.tag(30);
            digest.text(&format!("{:?}", let_stmt.keyword));
            let_stmt.mutable.hash(&mut digest.hasher);
            digest.text(&let_stmt.name);
            if let Some(ty) = &let_stmt.ty {
                hash_ty(ty, digest);
            }
            if let Some(init) = &let_stmt.init {
                hash_expr(init, digest);
            }
        }
        StmtKind::Expr(expr) => hash_expr(expr, digest),
        StmtKind::ForRange(for_range) => {
            digest.tag(31);
            digest.text(&for_range.name);
            for_range.inclusive.hash(&mut digest.hasher);
            hash_expr(&for_range.start, digest);
            hash_expr(&for_range.end, digest);
            hash_block(&for_range.body, digest);
        }
        StmtKind::ForC(for_c) => {
            digest.tag(32);
            hash_stmt(&for_c.init, digest);
            hash_expr(&for_c.condition, digest);
            hash_stmt(&for_c.step, digest);
            hash_block(&for_c.body, digest);
        }
        StmtKind::While { condition, body } => {
            digest.tag(33);
            hash_expr(condition, digest);
            hash_block(body, digest);
        }
        StmtKind::Loop(body) => {
            digest.tag(34);
            hash_block(body, digest);
        }
    }
}

fn hash_block(block: &Block, digest: &mut Digest) {
    digest.tag(40);
    block.statements.len().hash(&mut digest.hasher);
    for statement in &block.statements {
        hash_stmt(statement, digest);
    }
}

pub(super) fn stmt_hash(statement: &Stmt) -> u64 {
    let mut digest = Digest::new();
    hash_stmt(statement, &mut digest);
    digest.finish().0
}

pub(super) fn block_hash(block: &Block) -> (u64, usize) {
    let mut digest = Digest::new();
    hash_block(block, &mut digest);
    digest.finish()
}
