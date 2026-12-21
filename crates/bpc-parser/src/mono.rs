mod mono_helpers;
use crate::ast::{Item, ItemKind, RangeBound, TestItem, TypeExpr};
use crate::mono_names::{is_builtin_generic_type, mangle_named, split_generic, split_turbofish};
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

impl<'a> Mono<'a> {
    fn new(items: &[Item], file: &'a str, span_base: u32) -> Self {
        let mut templates = HashMap::new();
        for item in items {
            match &item.kind {
                ItemKind::Function(function) if !function.type_params.is_empty() => {
                    templates.insert(function.name.clone(), item.clone());
                }
                ItemKind::Struct(item_struct) if !item_struct.type_params.is_empty() => {
                    templates.insert(item_struct.name.clone(), item.clone());
                }
                ItemKind::Enum(item_enum) if !item_enum.type_params.is_empty() => {
                    templates.insert(item_enum.name.clone(), item.clone());
                }
                _ => {}
            }
        }
        Self {
            file,
            templates,
            done: HashSet::new(),
            pending: VecDeque::new(),
            errors: Vec::new(),
            next_span_base: span_base,
            span_region: span_base,
        }
    }

    fn run(
        &mut self,
        items: Vec<Item>,
        tests: Vec<TestItem>,
    ) -> Option<(Vec<Item>, Vec<TestItem>)> {
        let mut output = Vec::new();
        let empty = Subst::new();
        for item in items {
            match &item.kind {
                ItemKind::Function(function) if !function.type_params.is_empty() => continue,
                ItemKind::Struct(item_struct) if !item_struct.type_params.is_empty() => continue,
                ItemKind::Enum(item_enum) if !item_enum.type_params.is_empty() => continue,
                _ => {}
            }
            let rewritten = self.rewrite_item(&item, &empty).ok()?;
            output.push(rewritten);
        }
        let mut rewritten_tests = Vec::new();
        for test in tests {
            rewritten_tests.push(TestItem {
                name: test.name,
                body: self.rewrite_block(&test.body, &empty).ok()?,
            });
        }
        while let Some(job) = self.pending.pop_front() {
            let Some(template) = self.templates.get(&job.base).cloned() else {
                continue;
            };
            let subst: Subst = match &template.kind {
                ItemKind::Function(function) => function
                    .type_params
                    .iter()
                    .cloned()
                    .zip(job.args.iter().cloned())
                    .collect(),
                ItemKind::Struct(item_struct) => item_struct
                    .type_params
                    .iter()
                    .cloned()
                    .zip(job.args.iter().cloned())
                    .collect(),
                ItemKind::Enum(item_enum) => item_enum
                    .type_params
                    .iter()
                    .cloned()
                    .zip(job.args.iter().cloned())
                    .collect(),
                _ => continue,
            };
            let mut item = template;
            match &mut item.kind {
                ItemKind::Function(function) => {
                    function.name.clone_from(&job.mangled);
                    function.type_params.clear();
                    function.const_params.clear();
                }
                ItemKind::Struct(item_struct) => {
                    item_struct.name.clone_from(&job.mangled);
                    item_struct.type_params.clear();
                    item_struct.const_params.clear();
                }
                ItemKind::Enum(item_enum) => {
                    item_enum.name.clone_from(&job.mangled);
                    item_enum.type_params.clear();
                    item_enum.const_params.clear();
                }
                _ => continue,
            }
            let mut generated = self.rewrite_item(&item, &subst).ok()?;
            self.shift_generated(&mut generated);
            output.push(generated);
        }
        Some((output, rewritten_tests))
    }

    pub(super) fn fail<T>(&mut self, span: ByteSpan, message: String) -> MResult<T> {
        let created = Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(span)
                    .with_help("declare the generic item or check the type arguments"),
            );
        }
        Err(())
    }

    pub(super) fn register(
        &mut self,
        base: &str,
        args: Vec<String>,
        span: ByteSpan,
    ) -> MResult<String> {
        let (expected, params, consts) = match self.templates.get(base) {
            Some(template) => match &template.kind {
                ItemKind::Function(function) => (
                    function.type_params.len(),
                    function.type_params.clone(),
                    function.const_params.clone(),
                ),
                ItemKind::Struct(item_struct) => (
                    item_struct.type_params.len(),
                    item_struct.type_params.clone(),
                    item_struct.const_params.clone(),
                ),
                ItemKind::Enum(item_enum) => (
                    item_enum.type_params.len(),
                    item_enum.type_params.clone(),
                    item_enum.const_params.clone(),
                ),
                _ => (0, Vec::new(), Vec::new()),
            },
            None => return self.fail(span, format!("unknown generic item `{base}`")),
        };
        if expected != args.len() {
            return self.fail(
                span,
                format!(
                    "generic item `{base}` expects {expected} type argument(s), found {}",
                    args.len()
                ),
            );
        }
        self.check_arg_kinds(base, &params, &consts, &args, span)?;
        let mangled = mangle_named(base, &args);
        let key = format!("{base}::<{}>", args.join(","));
        if self.done.insert(key) {
            self.pending.push_back(Job {
                base: base.to_owned(),
                args,
                mangled: mangled.clone(),
            });
        }
        Ok(mangled)
    }

    pub(super) fn rewrite_type(
        &mut self,
        ty: &TypeExpr,
        subst: &Subst,
        span: ByteSpan,
    ) -> MResult<TypeExpr> {
        match ty {
            TypeExpr::Named(name) => {
                if let Some(replacement) = subst.get(name) {
                    let Some(parsed) = TypeExpr::parse_text(replacement) else {
                        return self.fail(span, format!("invalid type argument `{replacement}`"));
                    };
                    return self.rewrite_type(&parsed, &Subst::new(), span);
                }
                let Some((base, arg_texts)) = split_generic(name) else {
                    return Ok(ty.clone());
                };
                if is_builtin_generic_type(&base, &arg_texts) {
                    return Ok(ty.clone());
                }
                let args = self.canonical_args(&arg_texts, subst, span)?;
                let mangled = self.register(&base, args, span)?;
                Ok(TypeExpr::Named(mangled))
            }
            TypeExpr::Pointer(inner) => Ok(TypeExpr::Pointer(Box::new(
                self.rewrite_type(inner, subst, span)?,
            ))),
            TypeExpr::Range { base, lo, hi } => {
                let lo = self.resolve_range_bound(lo, subst, span)?;
                let hi = self.resolve_range_bound(hi, subst, span)?;
                if !crate::ast::valid_range(base, lo, hi) {
                    return self
                        .fail_range(span, format!("invalid static range `{base}[{lo}..{hi}]`"));
                }
                Ok(TypeExpr::Range {
                    base: base.clone(),
                    lo: RangeBound::Const(lo),
                    hi: RangeBound::Const(hi),
                })
            }
            TypeExpr::Reference(inner) => Ok(TypeExpr::Reference(Box::new(
                self.rewrite_type(inner, subst, span)?,
            ))),
            TypeExpr::MutableReference(inner) => Ok(TypeExpr::MutableReference(Box::new(
                self.rewrite_type(inner, subst, span)?,
            ))),
            TypeExpr::Array { length, element } => {
                if ty.as_bounded_bytes().is_some() {
                    return Ok(ty.clone());
                }
                let length = match length {
                    Some(text) => Some(self.const_length(text, subst, span)?),
                    None => None,
                };
                Ok(TypeExpr::Array {
                    length,
                    element: Box::new(self.rewrite_type(element, subst, span)?),
                })
            }
            TypeExpr::Function { params, ret } => Ok(TypeExpr::Function {
                params: params
                    .iter()
                    .map(|param| self.rewrite_type(param, subst, span))
                    .collect::<MResult<Vec<_>>>()?,
                ret: Box::new(self.rewrite_type(ret, subst, span)?),
            }),
        }
    }

    fn canonical_args(
        &mut self,
        texts: &[String],
        subst: &Subst,
        span: ByteSpan,
    ) -> MResult<Vec<String>> {
        let mut args = Vec::new();
        for text in texts {
            let Some(parsed) = TypeExpr::parse_text(text) else {
                return self.fail(span, format!("invalid type argument `{text}`"));
            };
            args.push(self.rewrite_type(&parsed, subst, span)?.render());
        }
        Ok(args)
    }

    pub(super) fn rewrite_turbofish(
        &mut self,
        name: &str,
        subst: &Subst,
        span: ByteSpan,
    ) -> MResult<String> {
        let Some((base, arg_texts)) = split_turbofish(name) else {
            return Ok(name.to_owned());
        };
        let args = self.canonical_args(&arg_texts, subst, span)?;
        self.register(&base, args, span)
    }
}
