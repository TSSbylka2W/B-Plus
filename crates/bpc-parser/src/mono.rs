mod mono_helpers;
use crate::ast::{Item, ItemKind, RangeBound, TestItem, TypeExpr};
use crate::mono_names::{is_builtin_generic_type, mangle_named, split_generic};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use mono_helpers::inject_builtins;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
pub type Subst = BTreeMap<String, String>;
pub type MResult<T> = Result<T, ()>;

struct Job {
    base: String,
    args: Vec<String>,
    mangled: String,
}

pub struct Mono<'a> {
    file: &'a str,
    templates: HashMap<String, Item>,
    impl_templates: Vec<(String, Item)>,
    impl_done: HashSet<String>,
    done: HashSet<String>,
    pending: VecDeque<Job>,
    errors: Vec<Diagnostic>,
    next_span_base: u32,
    span_region: u32,
}

pub fn monomorphize(
    mut items: Vec<Item>,
    tests: Vec<TestItem>,
    file: &str,
    span_base: u32,
) -> Result<(Vec<Item>, Vec<TestItem>), Vec<Diagnostic>> {
    inject_builtins(&mut items);
    let mut mono = Mono::new(&items, file, span_base);
    let output = mono.run(items, tests);
    mono.finish(output)
}
mod mono_part1;
