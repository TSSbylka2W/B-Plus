use super::{
    ByteSpan, Diagnostic, HashMap, HashSet, Item, ItemKind, Job, MResult, Mono, RangeBound,
    Severity, Stage, Subst, TestItem, TypeExpr, VecDeque, is_builtin_generic_type, mangle_named,
    split_generic,
};
impl<'a> Mono<'a> {
    pub(crate) fn new(items: &[Item], file: &'a str, span_base: u32) -> Self {
        let mut templates = HashMap::new();
        let mut impl_templates = Vec::new();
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
                ItemKind::Impl(item_impl) if !item_impl.type_params.is_empty() => {
                    if let Some((base, _)) = crate::mono_names::split_generic(&item_impl.type_name)
                    {
                        impl_templates.push((base, item.clone()));
                    }
                }
                _ => {}
            }
        }
        Self {
            file,
            templates,
            impl_templates,
            impl_done: HashSet::new(),
            done: HashSet::new(),
            pending: VecDeque::new(),
            errors: Vec::new(),
            next_span_base: span_base,
            span_region: span_base,
        }
    }

    pub(crate) fn run(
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
                ItemKind::Impl(item_impl) if !item_impl.type_params.is_empty() => continue,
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
                provided: test.provided,
                properties: test.properties,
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
            self.instantiate_impls(&job.base, &job.args, &mut output)
                .ok()?;
        }
        Some((output, rewritten_tests))
    }

    fn instantiate_impls(
        &mut self,
        base: &str,
        args: &[String],
        output: &mut Vec<Item>,
    ) -> MResult<()> {
        let matching: Vec<Item> = self
            .impl_templates
            .iter()
            .filter(|(template_base, _)| template_base == base)
            .map(|(_, item)| item.clone())
            .collect();
        for item in matching {
            let ItemKind::Impl(impl_item) = &item.kind else {
                continue;
            };
            if impl_item.type_params.len() != args.len() {
                continue;
            }
            let key = format!("{base}::<{}>", args.join(","));
            if !self.impl_done.insert(key) {
                continue;
            }
            let subst: Subst = impl_item
                .type_params
                .iter()
                .cloned()
                .zip(args.iter().cloned())
                .collect();
            let mut rewritten = self.rewrite_impl(impl_item, &subst, item.span)?;
            rewritten.type_params.clear();
            let mut generated = Item {
                kind: ItemKind::Impl(rewritten),
                span: item.span,
            };
            self.shift_generated(&mut generated);
            output.push(generated);
        }
        Ok(())
    }

    pub(crate) fn fail<T>(&mut self, span: ByteSpan, message: String) -> MResult<T> {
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

    pub(crate) fn register(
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
}
mod mono_part1_impl2;
