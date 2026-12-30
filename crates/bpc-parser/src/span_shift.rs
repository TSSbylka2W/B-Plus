use crate::ast::{
    Block, Expr, ExprKind, Item, ItemKind, SizeofOperand, StateMember, Stmt, StmtKind, TestItem,
};
use bpc_diagnostics::ByteSpan;

pub fn shift_span(span: &mut ByteSpan, base: u32) {
    *span = ByteSpan::saturating_new(
        span.start().saturating_add(base),
        span.end().saturating_add(base),
    );
}

pub fn shift_item(item: &mut Item, base: u32) {
    shift_span(&mut item.span, base);
    match &mut item.kind {
        ItemKind::Function(function) => {
            for bound in &mut function.bounds {
                shift_span(&mut bound.span, base);
            }
            for clause in &mut function.clauses {
                shift_span(&mut clause.span, base);
                shift_expr(&mut clause.expr, base);
            }
            shift_block(&mut function.body, base);
        }
        ItemKind::Struct(item_struct) => {
            for attribute in &mut item_struct.attributes {
                shift_span(&mut attribute.span, base);
            }
            for field in &mut item_struct.fields {
                shift_span(&mut field.span, base);
                for attribute in &mut field.attributes {
                    shift_span(&mut attribute.span, base);
                }
            }
        }
        ItemKind::Enum(_) | ItemKind::Import(_) => {}
        ItemKind::Trait(item_trait) => {
            for constraint in &mut item_trait.constraints {
                shift_span(&mut constraint.span, base);
            }
            for method in &mut item_trait.methods {
                shift_span(&mut method.span, base);
            }
        }
        ItemKind::Impl(item_impl) => {
            for bound in &mut item_impl.bounds {
                shift_span(&mut bound.span, base);
            }
            for method in &mut item_impl.methods {
                for bound in &mut method.bounds {
                    shift_span(&mut bound.span, base);
                }
                shift_span(&mut method.body.span, base);
                shift_block(&mut method.body, base);
            }
        }
        ItemKind::State(state) => {
            for member in &mut state.members {
                match member {
                    StateMember::Var(statement) => shift_stmt(statement, base),
                    StateMember::Entry(block) | StateMember::Exit(block) => {
                        shift_block(block, base);
                    }
                    StateMember::Transition(transition) => {
                        if let Some(timeout) = &mut transition.timeout {
                            shift_expr(timeout, base);
                        }
                        if let Some(guard) = &mut transition.guard {
                            shift_expr(guard, base);
                        }
                        if let Some(body) = &mut transition.body {
                            shift_block(body, base);
                        }
                    }
                }
            }
        }
        ItemKind::Entry(entry) => shift_block(&mut entry.body, base),
        ItemKind::Fire(fire) => {
            for arg in &mut fire.args {
                shift_expr(arg, base);
            }
        }
        ItemKind::Pipeline(pipeline) => {
            for resource in &mut pipeline.resources {
                for statement in &mut resource.statements {
                    shift_stmt(statement, base);
                }
            }
            for pass in &mut pipeline.passes {
                for statement in &mut pass.statements {
                    shift_stmt(statement, base);
                }
            }
        }
        ItemKind::Global(statement) => shift_stmt(statement, base),
    }
}

pub fn shift_test(test: &mut TestItem, base: u32) {
    shift_block(&mut test.body, base);
}

fn shift_block(block: &mut Block, base: u32) {
    shift_span(&mut block.span, base);
    for statement in &mut block.statements {
        shift_stmt(statement, base);
    }
}

fn shift_stmt(statement: &mut Stmt, base: u32) {
    shift_span(&mut statement.span, base);
    match &mut statement.kind {
        StmtKind::Let(let_stmt) => {
            shift_span(&mut let_stmt.keyword_span, base);
            if let Some(init) = &mut let_stmt.init {
                shift_expr(init, base);
            }
        }
        StmtKind::Expr(expr) => shift_expr(expr, base),
        StmtKind::ForRange(for_range) => {
            shift_expr(&mut for_range.start, base);
            shift_expr(&mut for_range.end, base);
            shift_block(&mut for_range.body, base);
        }
        StmtKind::ForC(for_c) => {
            shift_stmt(&mut for_c.init, base);
            shift_expr(&mut for_c.condition, base);
            shift_stmt(&mut for_c.step, base);
            shift_block(&mut for_c.body, base);
        }
        StmtKind::While { condition, body } => {
            shift_expr(condition, base);
            shift_block(body, base);
        }
        StmtKind::Loop(block) => shift_block(block, base),
    }
}

fn shift_expr(expr: &mut Expr, base: u32) {
    shift_span(&mut expr.span, base);
    match &mut expr.kind {
        ExprKind::Literal(_) | ExprKind::Identifier(_) | ExprKind::Break | ExprKind::Continue => {}
        ExprKind::Binary { left, right, .. } => {
            shift_expr(left, base);
            shift_expr(right, base);
        }
        ExprKind::Unary { operand, .. } | ExprKind::Try(operand) | ExprKind::Paren(operand) => {
            shift_expr(operand, base);
        }
        ExprKind::Call { callee, args } => {
            shift_expr(callee, base);
            for arg in args {
                shift_expr(arg, base);
            }
        }
        ExprKind::Member { object, .. } => shift_expr(object, base),
        ExprKind::Index { object, index } => {
            shift_expr(object, base);
            shift_expr(index, base);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                shift_expr(element, base);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => shift_expr(element, base),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                shift_expr(&mut field.value, base);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            shift_expr(condition, base);
            shift_block(then_branch, base);
            if let Some(branch) = else_branch {
                shift_expr(branch, base);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            shift_expr(scrutinee, base);
            for arm in arms {
                shift_span(&mut arm.span, base);
                if let Some(guard) = &mut arm.guard {
                    shift_expr(guard, base);
                }
                shift_expr(&mut arm.body, base);
            }
        }
        ExprKind::Block(block) => shift_block(block, base),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                shift_expr(start, base);
            }
            if let Some(end) = end {
                shift_expr(end, base);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            shift_expr(target, base);
            shift_expr(value, base);
        }
        ExprKind::Return(value) => {
            if let Some(value) = value {
                shift_expr(value, base);
            }
        }
        ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => {
            if let SizeofOperand::Expr(inner) = operand {
                shift_expr(inner, base);
            }
        }
        ExprKind::Cast { operand, .. } => shift_expr(operand, base),
    }
}
