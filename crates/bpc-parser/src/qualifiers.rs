use crate::ast::{
    Attribute, Block, EntryItem, Expr, ExprKind, FieldDef, ForCStmt, Item, ItemKind, LetStmt,
    MatchArm, PipelineItem, Program, SizeofOperand, StateItem, StateMember, Stmt, StmtKind,
    StructItem, TypeExpr,
};
use crate::qualifiers_types::{aligned_parts, strip, wrapper_parts};

pub fn rewrite(program: &Program) -> Program {
    let mut items = program.items().to_vec();
    for item in &mut items {
        rewrite_item(item);
    }
    Program::new(items)
        .with_tests(program.tests().to_vec())
        .with_forbid_unsafe(program.forbid_unsafe())
        .with_allow_legacy_style(program.allow_legacy_style())
}

fn rewrite_item(item: &mut Item) {
    match &mut item.kind {
        ItemKind::Function(function) => {
            for param in &mut function.params {
                preserve_qualified(&mut param.ty);
            }
            function.return_type = strip(&function.return_type);
            for clause in &mut function.clauses {
                rewrite_expr(&mut clause.expr);
            }
            rewrite_block(&mut function.body);
        }
        ItemKind::Struct(struct_item) => rewrite_struct(struct_item),
        ItemKind::Enum(enum_item) => {
            for variant in &mut enum_item.variants {
                for ty in &mut variant.fields {
                    *ty = strip(ty);
                }
            }
        }
        ItemKind::Global(statement) => rewrite_stmt(statement),
        ItemKind::Entry(entry) => rewrite_entry(entry),
        ItemKind::State(state) => rewrite_state(state),
        ItemKind::Fire(fire) => {
            for arg in &mut fire.args {
                rewrite_expr(arg);
            }
        }
        ItemKind::Pipeline(pipeline) => rewrite_pipeline(pipeline),
        ItemKind::Trait(_) | ItemKind::Impl(_) | ItemKind::Import(_) => {}
    }
}

fn rewrite_struct(item: &mut StructItem) {
    for field in &mut item.fields {
        rewrite_field(field);
    }
}

fn rewrite_field(field: &mut FieldDef) {
    let Some((align, inner)) = aligned_parts(&field.ty) else {
        field.ty = strip(&field.ty);
        return;
    };
    field.ty = strip(&inner);
    if field.attributes.iter().any(|attr| attr.name == "align") {
        return;
    }
    field.attributes.push(Attribute {
        name: "align".to_owned(),
        arg: Some(align.to_string()),
        span: field.span,
    });
}

fn rewrite_entry(entry: &mut EntryItem) {
    rewrite_block(&mut entry.body);
}

fn rewrite_state(state: &mut StateItem) {
    for member in &mut state.members {
        match member {
            StateMember::Var(statement) => rewrite_stmt(statement),
            StateMember::Entry(block) | StateMember::Exit(block) => rewrite_block(block),
            StateMember::Transition(transition) => {
                if let Some(timeout) = &mut transition.timeout {
                    rewrite_expr(timeout);
                }
                if let Some(guard) = &mut transition.guard {
                    rewrite_expr(guard);
                }
                if let Some(body) = &mut transition.body {
                    rewrite_block(body);
                }
            }
        }
    }
}

fn rewrite_pipeline(pipeline: &mut PipelineItem) {
    for resource in &mut pipeline.resources {
        for statement in &mut resource.statements {
            rewrite_stmt(statement);
        }
    }
    for pass in &mut pipeline.passes {
        for statement in &mut pass.statements {
            rewrite_stmt(statement);
        }
    }
}

fn rewrite_block(block: &mut Block) {
    for statement in &mut block.statements {
        rewrite_stmt(statement);
    }
}

fn rewrite_stmt(statement: &mut Stmt) {
    match &mut statement.kind {
        StmtKind::Let(let_stmt) => rewrite_let(let_stmt),
        StmtKind::Expr(expr) => rewrite_expr(expr),
        StmtKind::ForRange(for_range) => {
            rewrite_expr(&mut for_range.start);
            rewrite_expr(&mut for_range.end);
            rewrite_block(&mut for_range.body);
        }
        StmtKind::ForC(for_c) => rewrite_for_c(for_c),
        StmtKind::While { condition, body } => {
            rewrite_expr(condition);
            rewrite_block(body);
        }
        StmtKind::Loop(body) => rewrite_block(body),
    }
}

fn preserve_qualified(ty: &mut TypeExpr) {
    let Some((base, prefix, mut inner)) = wrapper_parts(ty) else {
        *ty = strip(ty);
        return;
    };
    preserve_qualified(&mut inner);
    let rendered = prefix.map_or_else(
        || format!("{base}<{}>", inner.render()),
        |prefix| format!("{base}<{prefix}, {}>", inner.render()),
    );
    *ty = TypeExpr::Named(rendered);
}

fn rewrite_let(let_stmt: &mut LetStmt) {
    if let Some(ty) = &mut let_stmt.ty {
        preserve_qualified(ty);
    }
    if let Some(init) = &mut let_stmt.init {
        rewrite_expr(init);
    }
}

fn rewrite_for_c(for_c: &mut ForCStmt) {
    rewrite_stmt(&mut for_c.init);
    rewrite_expr(&mut for_c.condition);
    rewrite_stmt(&mut for_c.step);
    rewrite_block(&mut for_c.body);
}

fn rewrite_expr(expr: &mut Expr) {
    match &mut expr.kind {
        ExprKind::Binary { left, right, .. } => {
            rewrite_expr(left);
            rewrite_expr(right);
        }
        ExprKind::Unary { operand, .. } | ExprKind::Paren(operand) | ExprKind::Try(operand) => {
            rewrite_expr(operand);
        }
        ExprKind::Call { callee, args } => {
            rewrite_expr(callee);
            for arg in args {
                rewrite_expr(arg);
            }
        }
        ExprKind::Member { object, .. } => rewrite_expr(object),
        ExprKind::Index { object, index } => {
            rewrite_expr(object);
            rewrite_expr(index);
        }
        ExprKind::Array(items) => {
            for item in items {
                rewrite_expr(item);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => rewrite_expr(element),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                rewrite_expr(&mut field.value);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            rewrite_expr(condition);
            rewrite_block(then_branch);
            if let Some(branch) = else_branch {
                rewrite_expr(branch);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            rewrite_expr(scrutinee);
            for arm in arms {
                rewrite_arm(arm);
            }
        }
        ExprKind::Block(block) => rewrite_block(block),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                rewrite_expr(start);
            }
            if let Some(end) = end {
                rewrite_expr(end);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            rewrite_expr(target);
            rewrite_expr(value);
        }
        ExprKind::Return(value) => {
            if let Some(value) = value {
                rewrite_expr(value);
            }
        }
        ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => rewrite_sizeof(operand),
        ExprKind::Cast { operand, target } => {
            rewrite_expr(operand);
            *target = strip(target);
        }
        ExprKind::Literal(_) | ExprKind::Identifier(_) | ExprKind::Break | ExprKind::Continue => {}
    }
}

fn rewrite_arm(arm: &mut MatchArm) {
    if let Some(guard) = &mut arm.guard {
        rewrite_expr(guard);
    }
    rewrite_expr(&mut arm.body);
}

fn rewrite_sizeof(operand: &mut SizeofOperand) {
    match operand {
        SizeofOperand::Type(ty) => *ty = strip(ty),
        SizeofOperand::Expr(expr) => rewrite_expr(expr),
    }
}
