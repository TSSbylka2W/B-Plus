mod arena_expr;

use super::Rules;
use bpc_parser::ast::{
    Block, EntryItem, ForCStmt, ForRangeStmt, FunctionItem, ItemKind, LetStmt, PipelineItem,
    StateItem, StateMember, Stmt, StmtKind, Transition,
};
use bpc_resolver::DefId;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ARENA_BYTES: u64 = 65_536;
const OFFSET_PREFIX: &str = "__bpc_arena_off_";

#[derive(Clone, Default)]
struct Env {
    derived: BTreeSet<DefId>,
    arenas: BTreeMap<DefId, u64>,
    locals: BTreeMap<String, DefId>,
}

impl Rules<'_> {
    pub(super) fn check_arenas(&mut self) {
        let program = self.program;
        for item in program.items() {
            match &item.kind {
                ItemKind::Function(function) => self.arena_function(function),
                ItemKind::Entry(entry) => self.arena_entry(entry),
                ItemKind::State(state) => self.arena_state(state),
                ItemKind::Pipeline(pipeline) => self.arena_pipeline(pipeline),
                _ => {}
            }
        }
    }

    fn arena_function(&mut self, function: &FunctionItem) {
        let mut env = Env::default();
        self.arena_block(&function.body, &mut env);
    }

    fn arena_entry(&mut self, entry: &EntryItem) {
        let mut env = Env::default();
        self.arena_block(&entry.body, &mut env);
    }

    fn arena_state(&mut self, state: &StateItem) {
        let env = Env::default();
        for member in &state.members {
            match member {
                StateMember::Entry(block) | StateMember::Exit(block) => {
                    let mut inner = env.clone();
                    self.arena_block(block, &mut inner);
                }
                StateMember::Transition(transition) => {
                    let mut inner = env.clone();
                    self.arena_transition(transition, &mut inner);
                }
                StateMember::Var(_) => {}
            }
        }
    }

    fn arena_transition(&mut self, transition: &Transition, env: &mut Env) {
        if let Some(guard) = &transition.guard {
            let _ = self.arena_expr(guard, env);
        }
        if let Some(body) = &transition.body {
            self.arena_block(body, env);
        }
    }

    fn arena_pipeline(&mut self, pipeline: &PipelineItem) {
        let mut env = Env::default();
        for resource in &pipeline.resources {
            for statement in &resource.statements {
                self.arena_stmt(statement, &mut env);
            }
        }
        for pass in &pipeline.passes {
            for statement in &pass.statements {
                self.arena_stmt(statement, &mut env);
            }
        }
    }

    fn arena_block(&mut self, block: &Block, env: &mut Env) -> bool {
        let mut tail = false;
        for statement in &block.statements {
            tail = self.arena_stmt(statement, env);
        }
        tail
    }

    fn arena_stmt(&mut self, statement: &Stmt, env: &mut Env) -> bool {
        match &statement.kind {
            StmtKind::Let(let_stmt) => self.arena_let(statement, let_stmt, env),
            StmtKind::Expr(expr) => self.arena_expr(expr, env),
            StmtKind::ForRange(for_range) => self.arena_for_range(for_range, env),
            StmtKind::ForC(for_c) => self.arena_for_c(for_c, env),
            StmtKind::While { condition, body } => {
                let _ = self.arena_expr(condition, env);
                let mut inner = env.clone();
                let _ = self.arena_block(body, &mut inner);
                env.derived.extend(inner.derived);
                false
            }
            StmtKind::Loop(body) => {
                let mut inner = env.clone();
                let _ = self.arena_block(body, &mut inner);
                env.derived.extend(inner.derived);
                false
            }
        }
    }

    fn arena_let(&mut self, statement: &Stmt, let_stmt: &LetStmt, env: &mut Env) -> bool {
        if let Some(rest) = let_stmt.name.strip_prefix(OFFSET_PREFIX) {
            if let Some((capacity, arena_name)) = rest.split_once('_')
                && let Ok(capacity) = capacity.parse::<u64>()
            {
                if capacity == 0 || capacity > MAX_ARENA_BYTES {
                    self.report(
                        "E0442",
                        format!(
                            "arena budget {capacity} exceeds the allowed fixed limit of {MAX_ARENA_BYTES} bytes"
                        ),
                        statement.span,
                        "choose an Arena<N> capacity between 1 and 65536 bytes",
                    );
                }
                if let Some(arena_def) = env.locals.get(arena_name).copied() {
                    env.arenas.insert(arena_def, capacity);
                }
            }
            return false;
        }
        let def = self.index.local_at(statement.span, &let_stmt.name);
        if let Some(def) = def {
            env.locals.insert(let_stmt.name.clone(), def);
        }
        let derived = let_stmt
            .init
            .as_ref()
            .is_some_and(|init| self.arena_expr(init, env));
        if let Some(def) = def {
            if derived {
                env.derived.insert(def);
            } else {
                env.derived.remove(&def);
            }
        }
        false
    }

    fn arena_for_range(&mut self, for_range: &ForRangeStmt, env: &mut Env) -> bool {
        let _ = self.arena_expr(&for_range.start, env);
        let _ = self.arena_expr(&for_range.end, env);
        let mut inner = env.clone();
        let _ = self.arena_block(&for_range.body, &mut inner);
        env.derived.extend(inner.derived);
        false
    }

    fn arena_for_c(&mut self, for_c: &ForCStmt, env: &mut Env) -> bool {
        let mut inner = env.clone();
        let _ = self.arena_stmt(&for_c.init, &mut inner);
        let _ = self.arena_expr(&for_c.condition, &mut inner);
        let _ = self.arena_stmt(&for_c.step, &mut inner);
        let _ = self.arena_block(&for_c.body, &mut inner);
        env.derived.extend(inner.derived);
        false
    }
}
