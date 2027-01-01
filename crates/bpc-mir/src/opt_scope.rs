use crate::ir::MirProgram;
use crate::opt_options::{OptimizeOptions, activate, current_options};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockPolicy {
    pub speculate: bool,
    pub pack: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ScopePolicy {
    pub functions: HashMap<String, OptimizeOptions>,
    pub loops: HashMap<(String, usize), OptimizeOptions>,
    pub blocks: HashMap<(String, usize), BlockPolicy>,
}

impl ScopePolicy {
    pub fn function_options(&self, name: &str) -> Option<OptimizeOptions> {
        self.functions.get(name).copied()
    }

    pub fn loop_options(&self, name: &str, header: usize) -> Option<OptimizeOptions> {
        self.loops.get(&(name.to_owned(), header)).copied()
    }

    pub fn block_policy(&self, name: &str, block: usize) -> Option<BlockPolicy> {
        self.blocks.get(&(name.to_owned(), block)).copied()
    }
}

thread_local! {
    static ACTIVE_SCOPE: RefCell<Option<ScopePolicy>> = const { RefCell::new(None) };
    static CURRENT_FUNCTION: RefCell<String> = const { RefCell::new(String::new()) };
}

pub struct ScopeGuard {
    previous: Option<ScopePolicy>,
}

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ACTIVE_SCOPE.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

pub fn activate_scope(policy: Option<ScopePolicy>) -> ScopeGuard {
    let previous = ACTIVE_SCOPE.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), policy));
    ScopeGuard { previous }
}

pub struct FunctionGuard {
    previous: String,
}

impl Drop for FunctionGuard {
    fn drop(&mut self) {
        let previous = self.previous.clone();
        CURRENT_FUNCTION.with(|slot| *slot.borrow_mut() = previous);
    }
}

pub fn enter_function(name: &str) -> FunctionGuard {
    let previous = CURRENT_FUNCTION.with(|slot| {
        let mut current = slot.borrow_mut();
        let old = current.clone();
        *current = name.to_owned();
        old
    });
    FunctionGuard { previous }
}

fn current_function() -> String {
    CURRENT_FUNCTION.with(|slot| slot.borrow().clone())
}

fn with_scope<T>(fallback: T, read: impl FnOnce(&ScopePolicy) -> Option<T>) -> T {
    ACTIVE_SCOPE.with(|slot| {
        let borrowed = slot.borrow();
        match borrowed.as_ref() {
            Some(policy) => read(policy).unwrap_or(fallback),
            None => fallback,
        }
    })
}

pub fn loop_options(header: usize) -> OptimizeOptions {
    let fallback = current_options();
    let name = current_function();
    with_scope(fallback, |policy| policy.loop_options(&name, header))
}

pub fn block_speculate(block: usize) -> bool {
    let options = current_options();
    let fallback = options.speculate_branches();
    let name = current_function();
    with_scope(fallback, |policy| {
        policy.block_policy(&name, block).map(|value| value.speculate)
    })
}

pub fn block_pack(block: usize) -> bool {
    let options = current_options();
    let fallback = options.pack_scalars();
    let name = current_function();
    with_scope(fallback, |policy| {
        policy.block_policy(&name, block).map(|value| value.pack)
    })
}

fn vectorize_flag(options: OptimizeOptions) -> bool {
    options.vectorize_first()
        || options.vectorize_second()
        || options.force_lanes.is_some_and(|lanes| lanes > 1)
}

pub fn loop_vectorize(options: OptimizeOptions) -> bool {
    vectorize_flag(options)
}

pub fn loop_unroll(options: OptimizeOptions) -> bool {
    options.force_unroll()
}

pub fn run_phase(
    program: &mut MirProgram,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    options: OptimizeOptions,
    scope: Option<&ScopePolicy>,
    second: bool,
) {
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        let selected = scope
            .and_then(|policy| policy.function_options(&function.name))
            .unwrap_or(options);
        let _options_guard = activate(selected);
        let _function_guard = enter_function(&function.name);
        let vectorize = if second {
            selected.vectorize_second()
        } else {
            selected.vectorize_first()
        };
        crate::opt::optimize_function(function, builtins, vectorize, selected.full_granlund());
    }
}
