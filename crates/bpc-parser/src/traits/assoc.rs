use crate::ast::{
    Block, Expr, ExprKind, FunctionItem, ImplItem, ItemKind, Stmt, StmtKind, TypeExpr,
};
use std::collections::BTreeMap;

pub(super) fn bindings(item_impl: &ImplItem) -> BTreeMap<String, TypeExpr> {
    item_impl
        .types
        .iter()
        .map(|binding| (binding.name.clone(), binding.ty.clone()))
        .collect()
}

pub(super) fn resolve_ty(
    ty: &TypeExpr,
    self_ty: &str,
    bindings: &BTreeMap<String, TypeExpr>,
) -> TypeExpr {
    match ty {
        TypeExpr::Named(name) => resolve_named(name, self_ty, bindings),
        TypeExpr::Range { base, lo, hi } => TypeExpr::Range {
            base: base.clone(),
            lo: lo.clone(),
            hi: hi.clone(),
        },
        TypeExpr::Pointer(inner) => {
            TypeExpr::Pointer(Box::new(resolve_ty(inner, self_ty, bindings)))
        }
        TypeExpr::Reference(inner) => {
            TypeExpr::Reference(Box::new(resolve_ty(inner, self_ty, bindings)))
        }
        TypeExpr::MutableReference(inner) => {
            TypeExpr::MutableReference(Box::new(resolve_ty(inner, self_ty, bindings)))
        }
        TypeExpr::Plastic(inner) => {
            TypeExpr::Plastic(Box::new(resolve_ty(inner, self_ty, bindings)))
        }
        TypeExpr::Array { length, element } => TypeExpr::Array {
            length: length.clone(),
            element: Box::new(resolve_ty(element, self_ty, bindings)),
        },
        TypeExpr::Function { params, ret } => TypeExpr::Function {
            params: params
                .iter()
                .map(|param| resolve_ty(param, self_ty, bindings))
                .collect(),
            ret: Box::new(resolve_ty(ret, self_ty, bindings)),
        },
    }
}

fn resolve_named(name: &str, self_ty: &str, bindings: &BTreeMap<String, TypeExpr>) -> TypeExpr {
    if name == "Self" {
        return self_type(self_ty);
    }
    if let Some(assoc) = name.strip_prefix("Self::") {
        if let Some(bound) = bindings.get(assoc) {
            return bound.clone();
        }
        return self_type(self_ty);
    }
    if let Some((base, args)) = crate::mono_names::split_generic(name) {
        let resolved: Vec<String> = args
            .iter()
            .map(|arg| {
                TypeExpr::parse_text(arg).map_or_else(
                    || arg.clone(),
                    |inner| resolve_ty(&inner, self_ty, bindings).render(),
                )
            })
            .collect();
        return TypeExpr::Named(crate::mono_names::mangle_named(&base, &resolved));
    }
    TypeExpr::Named(name.to_owned())
}

fn self_type(self_ty: &str) -> TypeExpr {
    if let Some((base, args)) = crate::mono_names::split_generic(self_ty) {
        return TypeExpr::Named(crate::mono_names::mangle_named(&base, &args));
    }
    TypeExpr::Named(self_ty.to_owned())
}

pub(super) fn resolve_function(
    function: &mut FunctionItem,
    self_ty: &str,
    bindings: &BTreeMap<String, TypeExpr>,
) {
    for param in &mut function.params {
        param.ty = resolve_ty(&param.ty, self_ty, bindings);
    }
    function.return_type = resolve_ty(&function.return_type, self_ty, bindings);
    resolve_block(&mut function.body, self_ty, bindings);
}

fn resolve_block(block: &mut Block, self_ty: &str, bindings: &BTreeMap<String, TypeExpr>) {
    for statement in &mut block.statements {
        resolve_stmt(statement, self_ty, bindings);
    }
}

fn resolve_stmt(statement: &mut Stmt, self_ty: &str, bindings: &BTreeMap<String, TypeExpr>) {
    match &mut statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(ty) = &let_stmt.ty {
                let_stmt.ty = Some(resolve_ty(ty, self_ty, bindings));
            }
            if let Some(init) = &mut let_stmt.init {
                resolve_expr(init, self_ty, bindings);
            }
        }
        StmtKind::Expr(expr) => resolve_expr(expr, self_ty, bindings),
        StmtKind::ForRange(for_range) => {
            resolve_expr(&mut for_range.start, self_ty, bindings);
            resolve_expr(&mut for_range.end, self_ty, bindings);
            resolve_block(&mut for_range.body, self_ty, bindings);
        }
        StmtKind::ForC(for_c) => {
            resolve_stmt(&mut for_c.init, self_ty, bindings);
            resolve_expr(&mut for_c.condition, self_ty, bindings);
            resolve_stmt(&mut for_c.step, self_ty, bindings);
            resolve_block(&mut for_c.body, self_ty, bindings);
        }
        StmtKind::While { condition, body } => {
            resolve_expr(condition, self_ty, bindings);
            resolve_block(body, self_ty, bindings);
        }
        StmtKind::Loop(body) => resolve_block(body, self_ty, bindings),
    }
}

fn resolve_expr(expr: &mut Expr, self_ty: &str, bindings: &BTreeMap<String, TypeExpr>) {
    match &mut expr.kind {
        ExprKind::Call { callee, args } => {
            resolve_expr(callee, self_ty, bindings);
            for arg in args {
                resolve_expr(arg, self_ty, bindings);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            resolve_expr(left, self_ty, bindings);
            resolve_expr(right, self_ty, bindings);
        }
        ExprKind::Unary { operand, .. } => resolve_expr(operand, self_ty, bindings),
        ExprKind::Member { object, .. } => resolve_expr(object, self_ty, bindings),
        ExprKind::Index { object, index } => {
            resolve_expr(object, self_ty, bindings);
            resolve_expr(index, self_ty, bindings);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                resolve_expr(element, self_ty, bindings);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => {
            resolve_expr(element, self_ty, bindings);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                resolve_expr(&mut field.value, self_ty, bindings);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            resolve_expr(condition, self_ty, bindings);
            resolve_block(then_branch, self_ty, bindings);
            if let Some(branch) = else_branch {
                resolve_expr(branch, self_ty, bindings);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            resolve_expr(scrutinee, self_ty, bindings);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    resolve_expr(guard, self_ty, bindings);
                }
                resolve_expr(&mut arm.body, self_ty, bindings);
            }
        }
        ExprKind::Block(block) => resolve_block(block, self_ty, bindings),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                resolve_expr(start, self_ty, bindings);
            }
            if let Some(end) = end {
                resolve_expr(end, self_ty, bindings);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            resolve_expr(target, self_ty, bindings);
            resolve_expr(value, self_ty, bindings);
        }
        ExprKind::Return(Some(value)) => resolve_expr(value, self_ty, bindings),
        ExprKind::Try(inner) | ExprKind::Paren(inner) => {
            resolve_expr(inner, self_ty, bindings);
        }
        ExprKind::Cast { operand, target } => {
            resolve_expr(operand, self_ty, bindings);
            *target = resolve_ty(target, self_ty, bindings);
        }
        _ => {}
    }
}

pub(super) fn expand(items: Vec<crate::ast::Item>) -> Vec<crate::ast::Item> {
    items
        .into_iter()
        .map(|mut item| {
            if let ItemKind::Impl(item_impl) = &mut item.kind {
                let bindings = bindings(item_impl);
                let self_ty = item_impl.type_name.clone();
                for method in &mut item_impl.methods {
                    resolve_function(method, &self_ty, &bindings);
                }
            }
            item
        })
        .collect()
}
