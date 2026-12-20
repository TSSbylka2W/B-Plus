use super::bounds::BoundCalls;
use super::rewrite_expr::{Dispatch, rewrite_expr};
use crate::ast::{Block, Item, ItemKind, Stmt, StmtKind};
use std::collections::BTreeMap;

pub(super) fn rewrite_item(
    item: &mut Item,
    mapping: &BTreeMap<(String, String), String>,
    traits: &BTreeMap<String, String>,
    calls: &BoundCalls,
    dispatch: &Dispatch<'_>,
) {
    match &mut item.kind {
        ItemKind::Function(function) => {
            let mut locals: BTreeMap<String, String> = function
                .params
                .iter()
                .map(|param| (param.name.clone(), param.ty.render()))
                .collect();
            rewrite_block(
                &mut function.body,
                mapping,
                traits,
                calls,
                dispatch,
                &mut locals,
            );
        }
        ItemKind::Entry(entry) => {
            let mut locals = BTreeMap::new();
            rewrite_block(
                &mut entry.body,
                mapping,
                traits,
                calls,
                dispatch,
                &mut locals,
            );
        }
        ItemKind::Global(statement) => {
            let mut locals = BTreeMap::new();
            rewrite_stmt(statement, mapping, traits, calls, dispatch, &mut locals);
        }
        ItemKind::State(state) => {
            for member in &mut state.members {
                let mut locals = BTreeMap::new();
                match member {
                    crate::ast::StateMember::Var(statement) => {
                        rewrite_stmt(statement, mapping, traits, calls, dispatch, &mut locals);
                    }
                    crate::ast::StateMember::Entry(block)
                    | crate::ast::StateMember::Exit(block) => {
                        rewrite_block(block, mapping, traits, calls, dispatch, &mut locals);
                    }
                    crate::ast::StateMember::Transition(transition) => {
                        if let Some(timeout) = &mut transition.timeout {
                            rewrite_expr(timeout, mapping, traits, calls, dispatch, &mut locals);
                        }
                        if let Some(guard) = &mut transition.guard {
                            rewrite_expr(guard, mapping, traits, calls, dispatch, &mut locals);
                        }
                        if let Some(body) = &mut transition.body {
                            rewrite_block(body, mapping, traits, calls, dispatch, &mut locals);
                        }
                    }
                }
            }
        }
        ItemKind::Fire(fire) => {
            let mut locals = BTreeMap::new();
            for arg in &mut fire.args {
                rewrite_expr(arg, mapping, traits, calls, dispatch, &mut locals);
            }
        }
        ItemKind::Pipeline(pipeline) => {
            let mut locals = BTreeMap::new();
            for resource in &mut pipeline.resources {
                for statement in &mut resource.statements {
                    rewrite_stmt(statement, mapping, traits, calls, dispatch, &mut locals);
                }
            }
            for pass in &mut pipeline.passes {
                for statement in &mut pass.statements {
                    rewrite_stmt(statement, mapping, traits, calls, dispatch, &mut locals);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn rewrite_block(
    block: &mut Block,
    mapping: &BTreeMap<(String, String), String>,
    traits: &BTreeMap<String, String>,
    calls: &BoundCalls,
    dispatch: &Dispatch<'_>,
    locals: &mut BTreeMap<String, String>,
) {
    for statement in &mut block.statements {
        rewrite_stmt(statement, mapping, traits, calls, dispatch, locals);
    }
}

fn rewrite_stmt(
    statement: &mut Stmt,
    mapping: &BTreeMap<(String, String), String>,
    traits: &BTreeMap<String, String>,
    calls: &BoundCalls,
    dispatch: &Dispatch<'_>,
    locals: &mut BTreeMap<String, String>,
) {
    match &mut statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &mut let_stmt.init {
                rewrite_expr(init, mapping, traits, calls, dispatch, locals);
            }
            if let Some(ty) = &let_stmt.ty {
                locals.insert(let_stmt.name.clone(), ty.render());
            }
        }
        StmtKind::Expr(expr) => rewrite_expr(expr, mapping, traits, calls, dispatch, locals),
        StmtKind::ForRange(for_range) => {
            rewrite_expr(
                &mut for_range.start,
                mapping,
                traits,
                calls,
                dispatch,
                locals,
            );
            rewrite_expr(&mut for_range.end, mapping, traits, calls, dispatch, locals);
            rewrite_block(
                &mut for_range.body,
                mapping,
                traits,
                calls,
                dispatch,
                locals,
            );
        }
        StmtKind::ForC(for_c) => {
            rewrite_stmt(&mut for_c.init, mapping, traits, calls, dispatch, locals);
            rewrite_expr(
                &mut for_c.condition,
                mapping,
                traits,
                calls,
                dispatch,
                locals,
            );
            rewrite_stmt(&mut for_c.step, mapping, traits, calls, dispatch, locals);
            rewrite_block(&mut for_c.body, mapping, traits, calls, dispatch, locals);
        }
        StmtKind::While { condition, body } => {
            rewrite_expr(condition, mapping, traits, calls, dispatch, locals);
            rewrite_block(body, mapping, traits, calls, dispatch, locals);
        }
        StmtKind::Loop(body) => rewrite_block(body, mapping, traits, calls, dispatch, locals),
    }
}
