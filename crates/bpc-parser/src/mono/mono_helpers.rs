use super::{MResult, Mono, Subst};
use crate::ast::{
    EnumItem, EnumVariantDef, Item, ItemKind, RangeBound, TestItem, TraitBound, TypeExpr,
};
use crate::mono_names::split_turbofish;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};

impl Mono<'_> {
    pub(crate) fn rewrite_turbofish(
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

    pub(super) fn rewrite_qualified_type(
        &mut self,
        ty: &TypeExpr,
        subst: &Subst,
        span: ByteSpan,
    ) -> Option<MResult<TypeExpr>> {
        let (base, prefix, inner) = crate::qualifiers_types::wrapper_parts(ty)?;
        Some(self.rewrite_type(&inner, subst, span).map_or_else(
            |()| Err(()),
            |inner| {
                let rendered = prefix.map_or_else(
                    || format!("{base}<{}>", inner.render()),
                    |prefix| format!("{base}<{prefix}, {}>", inner.render()),
                );
                Ok(TypeExpr::Named(rendered))
            },
        ))
    }
}

pub(super) fn inject_builtins(items: &mut Vec<Item>) {
    let names: std::collections::HashSet<String> = items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Enum(item) => Some(item.name.clone()),
            ItemKind::Struct(item) => Some(item.name.clone()),
            ItemKind::Function(item) => Some(item.name.clone()),
            _ => None,
        })
        .collect();
    let span = ByteSpan::saturating_new(0, 0);
    if !names.contains("Option") {
        items.insert(
            0,
            builtin_enum(
                "Option",
                vec!["T".to_owned()],
                vec![
                    ("Some", vec![TypeExpr::Named("T".to_owned())]),
                    ("None", Vec::new()),
                ],
                span,
            ),
        );
    }
    if !names.contains("Result") {
        items.insert(
            0,
            builtin_enum(
                "Result",
                vec!["T".to_owned(), "E".to_owned()],
                vec![
                    ("Ok", vec![TypeExpr::Named("T".to_owned())]),
                    ("Err", vec![TypeExpr::Named("E".to_owned())]),
                ],
                span,
            ),
        );
    }
}

impl Mono<'_> {
    pub(super) fn check_arg_kinds(
        &mut self,
        base: &str,
        params: &[String],
        consts: &[String],
        args: &[String],
        span: ByteSpan,
    ) -> MResult<()> {
        for (param, arg) in params.iter().zip(args) {
            if consts.contains(param) {
                if arg.parse::<u64>().is_err() {
                    return self.fail(
                        span,
                        format!(
                            "const parameter `{param}` of `{base}` requires a non-negative integer"
                        ),
                    );
                }
            } else if !arg.is_empty() && arg.chars().all(|ch| ch.is_ascii_digit()) {
                return self.fail(
                    span,
                    format!("type parameter `{param}` of `{base}` requires a type argument"),
                );
            }
        }
        Ok(())
    }

    pub(super) fn const_length(
        &mut self,
        text: &str,
        subst: &super::Subst,
        span: ByteSpan,
    ) -> MResult<String> {
        let Some(expr) = crate::ast::parse_const_expr(text) else {
            return self.fail(span, format!("invalid const length expression `{text}`"));
        };
        let value = self.resolve_const_expr(&expr, subst, span)?;
        if value < 0 || u64::try_from(value).is_err() {
            return self.fail(
                span,
                format!("const length expression `{text}` must resolve to a non-negative integer"),
            );
        }
        Ok(value.to_string())
    }

    pub(super) fn resolve_range_bound(
        &mut self,
        bound: &RangeBound,
        subst: &super::Subst,
        span: ByteSpan,
    ) -> MResult<i128> {
        self.resolve_const_expr(bound, subst, span)
    }

    fn resolve_const_expr(
        &mut self,
        bound: &RangeBound,
        subst: &super::Subst,
        span: ByteSpan,
    ) -> MResult<i128> {
        match bound {
            RangeBound::Const(value) => Ok(*value),
            RangeBound::Param { negative, name } => {
                let Some(value) = subst.get(name) else {
                    return self.fail(span, format!("unknown const parameter `{name}`"));
                };
                let Ok(magnitude) = value.parse::<i128>() else {
                    return self.fail(
                        span,
                        format!("const parameter `{name}` requires an integer argument"),
                    );
                };
                Ok(if *negative {
                    magnitude.saturating_neg()
                } else {
                    magnitude
                })
            }
            RangeBound::Add(left, right) => {
                let a = self.resolve_const_expr(left, subst, span)?;
                let b = self.resolve_const_expr(right, subst, span)?;
                a.checked_add(b).map_or_else(
                    || self.fail_range(span, "const expression overflows i128".to_owned()),
                    Ok,
                )
            }
            RangeBound::Sub(left, right) => {
                let a = self.resolve_const_expr(left, subst, span)?;
                let b = self.resolve_const_expr(right, subst, span)?;
                a.checked_sub(b).map_or_else(
                    || self.fail_range(span, "const expression overflows i128".to_owned()),
                    Ok,
                )
            }
        }
    }

    pub(super) fn fail_range<T>(&mut self, span: ByteSpan, message: String) -> MResult<T> {
        let created = Diagnostic::try_new("E0444", Severity::Error, Stage::Parser, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(span)
                    .with_help(
                        "use a static range whose bounds resolve within the base integer type",
                    ),
            );
        }
        Err(())
    }

    pub(super) fn shift_generated(&mut self, item: &mut Item) {
        let bounds: Vec<ByteSpan> = match &item.kind {
            ItemKind::Function(function) => function.bounds.iter().map(|b| b.span).collect(),
            _ => Vec::new(),
        };
        crate::span_shift::shift_item(item, self.next_span_base);
        if let ItemKind::Function(function) = &mut item.kind {
            for (bound, span) in function.bounds.iter_mut().zip(bounds) {
                bound.span = span;
            }
        }
        self.next_span_base = self.next_span_base.saturating_add(self.span_region);
    }

    pub(crate) fn rewrite_bounds(
        &mut self,
        bounds: &[TraitBound],
        subst: &super::Subst,
        span: ByteSpan,
    ) -> super::MResult<Vec<TraitBound>> {
        bounds
            .iter()
            .map(|bound| {
                let ty = TypeExpr::Named(bound.ty.clone());
                let rewritten = self.rewrite_type(&ty, subst, span)?;
                Ok(TraitBound {
                    ty: rewritten.render(),
                    trait_name: bound.trait_name.clone(),
                    span: bound.span,
                })
            })
            .collect()
    }
}

pub(super) fn builtin_enum(
    name: &str,
    type_params: Vec<String>,
    variants: Vec<(&str, Vec<TypeExpr>)>,
    span: ByteSpan,
) -> Item {
    let variants = variants
        .into_iter()
        .map(|(name, fields)| EnumVariantDef {
            name: name.to_owned(),
            fields,
        })
        .collect();
    Item {
        kind: ItemKind::Enum(EnumItem {
            name: name.to_owned(),
            type_params,
            const_params: Vec::new(),
            attributes: Vec::new(),
            variants,
        }),
        span,
    }
}

impl Mono<'_> {
    pub(super) fn finish(
        &mut self,
        output: Option<(Vec<Item>, Vec<TestItem>)>,
    ) -> Result<(Vec<Item>, Vec<TestItem>), Vec<Diagnostic>> {
        let errors = std::mem::take(&mut self.errors);
        match output {
            Some(items) if errors.is_empty() => Ok(items),
            _ => Err(errors),
        }
    }
}
