use bpc_parser::ast::{
    Block, Expr, ExprKind, FunctionItem, ItemKind, SizeofOperand, Stmt, StmtKind, TraitMethod,
    TypeExpr,
};
use std::collections::BTreeSet;

pub fn collect_item(kind: &ItemKind) -> BTreeSet<String> {
    let mut output = BTreeSet::new();
    collect_kind(kind, &mut output);
    output
}

fn collect_kind(kind: &ItemKind, output: &mut BTreeSet<String>) {
    match kind {
        ItemKind::Function(function) => collect_function(function, output),
        ItemKind::Struct(item_struct) => {
            for field in &item_struct.fields {
                collect_type(&field.ty, output);
            }
        }
        ItemKind::Enum(item_enum) => {
            for variant in &item_enum.variants {
                for field in &variant.fields {
                    collect_type(field, output);
                }
            }
        }
        ItemKind::Trait(item_trait) => {
            for method in &item_trait.methods {
                collect_method_types(method, output);
            }
        }
        ItemKind::Impl(item_impl) => {
            for binding in &item_impl.types {
                collect_type(&binding.ty, output);
            }
            for method in &item_impl.methods {
                collect_function(method, output);
            }
        }
        ItemKind::State(item_state) => {
            for member in &item_state.members {
                match member {
                    bpc_parser::ast::StateMember::Var(statement) => {
                        collect_stmt(statement, output);
                    }
                    bpc_parser::ast::StateMember::Entry(block)
                    | bpc_parser::ast::StateMember::Exit(block) => collect_block(block, output),
                    bpc_parser::ast::StateMember::Transition(transition) => {
                        collect_optional(transition.timeout.as_ref(), output);
                        collect_optional(transition.guard.as_ref(), output);
                        if let Some(body) = &transition.body {
                            collect_block(body, output);
                        }
                    }
                }
            }
        }
        ItemKind::Entry(entry) => collect_block(&entry.body, output),
        ItemKind::Fire(fire) => {
            for arg in &fire.args {
                collect_expr(arg, output);
            }
        }
        ItemKind::Pipeline(pipeline) => {
            for resource in &pipeline.resources {
                for statement in &resource.statements {
                    collect_stmt(statement, output);
                }
            }
            for pass in &pipeline.passes {
                for statement in &pass.statements {
                    collect_stmt(statement, output);
                }
            }
        }
        ItemKind::Global(statement) => collect_stmt(statement, output),
        ItemKind::Import(_) => {}
    }
}

fn collect_optional(expr: Option<&Expr>, output: &mut BTreeSet<String>) {
    if let Some(expr) = expr {
        collect_expr(expr, output);
    }
}

fn collect_function(function: &FunctionItem, output: &mut BTreeSet<String>) {
    for bound in &function.bounds {
        output.insert(bound.ty.clone());
        output.insert(bound.trait_name.clone());
    }
    for param in &function.params {
        collect_type(&param.ty, output);
    }
    collect_type(&function.return_type, output);
    for clause in &function.clauses {
        collect_expr(&clause.expr, output);
    }
    collect_block(&function.body, output);
}

fn collect_method_types(method: &TraitMethod, output: &mut BTreeSet<String>) {
    for param in &method.params {
        collect_type(&param.ty, output);
    }
    collect_type(&method.return_type, output);
}

fn collect_type(ty: &TypeExpr, output: &mut BTreeSet<String>) {
    match ty {
        TypeExpr::Named(name) => {
            output.insert(name.clone());
        }
        TypeExpr::Range { base, .. } => {
            output.insert(base.clone());
        }
        TypeExpr::Array { element, .. }
        | TypeExpr::Reference(element)
        | TypeExpr::MutableReference(element)
        | TypeExpr::Plastic(element)
        | TypeExpr::Pointer(element) => collect_type(element, output),
        TypeExpr::Function { params, ret } => {
            for param in params {
                collect_type(param, output);
            }
            collect_type(ret, output);
        }
    }
}

fn collect_block(block: &Block, output: &mut BTreeSet<String>) {
    for statement in &block.statements {
        collect_stmt(statement, output);
    }
}

fn collect_stmt(statement: &Stmt, output: &mut BTreeSet<String>) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => collect_optional(let_stmt.init.as_ref(), output),
        StmtKind::Expr(expr) => collect_expr(expr, output),
        StmtKind::ForRange(for_range) => {
            collect_expr(&for_range.start, output);
            collect_expr(&for_range.end, output);
            collect_block(&for_range.body, output);
        }
        StmtKind::ForC(for_c) => {
            collect_stmt(&for_c.init, output);
            collect_expr(&for_c.condition, output);
            collect_stmt(&for_c.step, output);
            collect_block(&for_c.body, output);
        }
        StmtKind::While { condition, body } => {
            collect_expr(condition, output);
            collect_block(body, output);
        }
        StmtKind::Loop(body) => collect_block(body, output),
    }
}

fn collect_expr(expr: &Expr, output: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Return(None)
        | ExprKind::Sizeof(SizeofOperand::Type(_))
        | ExprKind::Alignof(SizeofOperand::Type(_)) => {}
        ExprKind::Identifier(name) => {
            output.insert(name.clone());
        }
        ExprKind::Binary { left, right, .. } => {
            collect_expr(left, output);
            collect_expr(right, output);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Return(Some(operand))
        | ExprKind::ArrayRepeat {
            element: operand, ..
        } => collect_expr(operand, output),
        ExprKind::Call { callee, args } => {
            collect_expr(callee, output);
            for arg in args {
                collect_expr(arg, output);
            }
        }
        ExprKind::Index { object, index } => {
            collect_expr(object, output);
            collect_expr(index, output);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                collect_expr(element, output);
            }
        }
        ExprKind::StructLiteral { name, fields } => {
            output.insert(name.clone());
            for field in fields {
                collect_expr(&field.value, output);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr(condition, output);
            collect_block(then_branch, output);
            collect_optional(else_branch.as_deref(), output);
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_expr(scrutinee, output);
            for arm in arms {
                collect_optional(arm.guard.as_ref(), output);
                collect_expr(&arm.body, output);
            }
        }
        ExprKind::Block(block) => collect_block(block, output),
        ExprKind::Range { start, end, .. } => {
            collect_optional(start.as_deref(), output);
            collect_optional(end.as_deref(), output);
        }
        ExprKind::Assign { target, value, .. } => {
            collect_expr(target, output);
            collect_expr(value, output);
        }
        ExprKind::Sizeof(SizeofOperand::Expr(inner))
        | ExprKind::Alignof(SizeofOperand::Expr(inner)) => collect_expr(inner, output),

        ExprKind::Cast { operand, target } => {
            collect_expr(operand, output);
            collect_type(target, output);
        }
    }
}
