use super::{
    ByteSpan, MResult, Mono, RangeBound, Subst, TypeExpr, is_builtin_generic_type, split_generic,
};
impl Mono<'_> {
    pub(crate) fn rewrite_type(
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
                if let Some(result) = self.rewrite_qualified_type(ty, subst, span) {
                    return result;
                }
                if base == "Simd" {
                    let args = self.canonical_args(&arg_texts, subst, span)?;
                    if args.len() == 2 && is_builtin_generic_type(&base, &args) {
                        return Ok(TypeExpr::Named(format!("Simd<{},{}>", args[0], args[1])));
                    }
                    return self.fail(
                        span,
                        "`Simd<T, N>` expects a scalar element type and lane count".to_owned(),
                    );
                }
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
            TypeExpr::Plastic(inner) => Ok(TypeExpr::Plastic(Box::new(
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

    pub(crate) fn canonical_args(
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
}
