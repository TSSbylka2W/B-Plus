use super::Context;
use super::contracts_walker::Walker;
use super::helpers::function_env;
use bpc_parser::ast::ItemKind;
use std::collections::BTreeMap;

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    let mut walker = Walker { ctx, out };
    for item in ctx.program.items() {
        match &item.kind {
            ItemKind::Function(function) => {
                let env = function_env(function);
                walker.walk_block(&function.body, env);
            }
            ItemKind::Entry(entry) => walker.walk_block(&entry.body, BTreeMap::new()),
            ItemKind::Global(statement) => walker.walk_stmt(statement, &mut BTreeMap::new()),
            ItemKind::State(state) => {
                let mut base = BTreeMap::new();
                for member in &state.members {
                    if let bpc_parser::ast::StateMember::Var(statement) = member {
                        walker.walk_stmt(statement, &mut base);
                    }
                }
                for member in &state.members {
                    let mut env = base.clone();
                    match member {
                        bpc_parser::ast::StateMember::Var(_) => {}
                        bpc_parser::ast::StateMember::Entry(block)
                        | bpc_parser::ast::StateMember::Exit(block) => {
                            walker.walk_block(block, env);
                        }
                        bpc_parser::ast::StateMember::Transition(transition) => {
                            if let Some(guard) = &transition.guard {
                                walker.walk_expr(guard, &mut env);
                            }
                            if let Some(body) = &transition.body {
                                walker.walk_block(body, env);
                            }
                        }
                    }
                }
            }
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    let mut env = BTreeMap::new();
                    for statement in &resource.statements {
                        walker.walk_stmt(statement, &mut env);
                    }
                }
                for pass in &pipeline.passes {
                    let mut env = BTreeMap::new();
                    for statement in &pass.statements {
                        walker.walk_stmt(statement, &mut env);
                    }
                }
            }
            ItemKind::Fire(fire) => {
                let mut env = BTreeMap::new();
                for arg in &fire.args {
                    walker.walk_expr(arg, &mut env);
                }
            }
            _ => {}
        }
    }
}

