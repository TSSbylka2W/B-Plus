use crate::check_cache_canonical::CanonicalEncoder;
use crate::check_cache_canonical_expr::encode_expr;
use bpc_parser::ast::{
    AssocTypeBinding, AssocTypeDecl, Attribute, ConstExpr, ContractClause, ContractKind, FieldDef,
    Param, TraitMethod, TypeExpr,
};

pub(crate) fn encode_type_list(encoder: &mut CanonicalEncoder, names: &[String]) {
    encoder.count(names.len());
    for name in names {
        encoder.text(name);
    }
}

pub(crate) fn encode_attributes(encoder: &mut CanonicalEncoder, attributes: &[Attribute]) {
    encoder.count(attributes.len());
    for attribute in attributes {
        encoder.text(&attribute.name);
        encoder.flag(attribute.arg.is_some());
        if let Some(arg) = &attribute.arg {
            encoder.text(arg);
        }
    }
}

pub(crate) fn encode_params(encoder: &mut CanonicalEncoder, params: &[Param]) {
    encoder.count(params.len());
    for param in params {
        encoder.text(&param.name);
        encode_type(encoder, &param.ty);
    }
}

pub(crate) fn encode_clauses(encoder: &mut CanonicalEncoder, clauses: &[ContractClause]) {
    encoder.count(clauses.len());
    for clause in clauses {
        encoder.tag(match clause.kind {
            ContractKind::Requires => 1,
            ContractKind::Ensures => 2,
            ContractKind::Decreases => 3,
        });
        encode_expr(encoder, &clause.expr);
    }
}

pub(crate) fn encode_field(encoder: &mut CanonicalEncoder, field: &FieldDef) {
    encoder.text(&field.name);
    encode_type(encoder, &field.ty);
    encode_attributes(encoder, &field.attributes);
    encoder.flag(field.offset.is_some());
    if let Some(offset) = field.offset {
        encoder.u64(offset);
    }
}

pub(crate) fn encode_assoc_decl(encoder: &mut CanonicalEncoder, item_type: &AssocTypeDecl) {
    encoder.text(&item_type.name);
}

pub(crate) fn encode_trait_method(encoder: &mut CanonicalEncoder, method: &TraitMethod) {
    encoder.text(&method.name);
    encode_params(encoder, &method.params);
    encode_type(encoder, &method.return_type);
}

pub(crate) fn encode_binding(encoder: &mut CanonicalEncoder, binding: &AssocTypeBinding) {
    encoder.text(&binding.name);
    encode_type(encoder, &binding.ty);
}

pub(crate) fn encode_type(encoder: &mut CanonicalEncoder, ty: &TypeExpr) {
    match ty {
        TypeExpr::Named(name) => {
            encoder.tag(1);
            encoder.text(name);
        }
        TypeExpr::Range { base, lo, hi } => {
            encoder.tag(2);
            encoder.text(base);
            encode_const_expr(encoder, lo);
            encode_const_expr(encoder, hi);
        }
        TypeExpr::Array { length, element } => {
            encoder.tag(3);
            encoder.flag(length.is_some());
            if let Some(length) = length {
                encoder.text(length);
            }
            encode_type(encoder, element);
        }
        TypeExpr::Reference(inner) => {
            encoder.tag(4);
            encode_type(encoder, inner);
        }
        TypeExpr::MutableReference(inner) => {
            encoder.tag(5);
            encode_type(encoder, inner);
        }
        TypeExpr::Plastic(inner) => {
            encoder.tag(6);
            encode_type(encoder, inner);
        }
        TypeExpr::Pointer(inner) => {
            encoder.tag(7);
            encode_type(encoder, inner);
        }
        TypeExpr::Function { params, ret } => {
            encoder.tag(8);
            encoder.count(params.len());
            for param in params {
                encode_type(encoder, param);
            }
            encode_type(encoder, ret);
        }
    }
}

fn encode_const_expr(encoder: &mut CanonicalEncoder, expr: &ConstExpr) {
    match expr {
        ConstExpr::Const(value) => {
            encoder.tag(1);
            encoder.i128(*value);
        }
        ConstExpr::Param { negative, name } => {
            encoder.tag(2);
            encoder.flag(*negative);
            encoder.text(name);
        }
        ConstExpr::Add(left, right) => {
            encoder.tag(3);
            encode_const_expr(encoder, left);
            encode_const_expr(encoder, right);
        }
        ConstExpr::Sub(left, right) => {
            encoder.tag(4);
            encode_const_expr(encoder, left);
            encode_const_expr(encoder, right);
        }
    }
}
