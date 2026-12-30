use super::Context;
use super::types::{Derive, TypeDef};
use crate::ast::{
    Attribute, Block, FunctionItem, ImplItem, Item, ItemKind, Param, TraitItem, TraitMethod,
    TypeExpr,
};

pub(super) fn trait_item(context: &mut Context<'_>, derive: Derive) -> Item {
    let self_ty = TypeExpr::Named("Self".to_owned());
    let (params, ret) = match derive {
        Derive::Clone => (
            vec![Param {
                name: "x".to_owned(),
                ty: self_ty.clone(),
            }],
            self_ty,
        ),
        Derive::Eq => (
            vec![
                Param {
                    name: "x".to_owned(),
                    ty: self_ty.clone(),
                },
                Param {
                    name: "y".to_owned(),
                    ty: self_ty,
                },
            ],
            TypeExpr::Named("bool".to_owned()),
        ),
        Derive::Debug => (
            vec![Param {
                name: "x".to_owned(),
                ty: self_ty,
            }],
            TypeExpr::Named("string".to_owned()),
        ),
    };
    let method = TraitMethod {
        name: derive.method().to_owned(),
        params,
        return_type: ret,
        span: context.builder.span(),
    };
    Item {
        kind: ItemKind::Trait(TraitItem {
            name: derive.name().to_owned(),
            type_params: Vec::new(),
            constraints: Vec::new(),
            types: Vec::new(),
            methods: vec![method],
        }),
        span: context.builder.span(),
    }
}

fn concrete_params(class_name: &str, derive: Derive) -> (Vec<Param>, TypeExpr) {
    let concrete = TypeExpr::Named(class_name.to_owned());
    match derive {
        Derive::Clone => (
            vec![Param {
                name: "x".to_owned(),
                ty: concrete.clone(),
            }],
            concrete,
        ),
        Derive::Eq => (
            vec![
                Param {
                    name: "x".to_owned(),
                    ty: concrete.clone(),
                },
                Param {
                    name: "y".to_owned(),
                    ty: concrete,
                },
            ],
            TypeExpr::Named("bool".to_owned()),
        ),
        Derive::Debug => (
            vec![Param {
                name: "x".to_owned(),
                ty: concrete,
            }],
            TypeExpr::Named("string".to_owned()),
        ),
    }
}

pub(super) fn helper_function(
    context: &mut Context<'_>,
    def: &TypeDef,
    derive: Derive,
) -> Option<Item> {
    let name = context.helpers.get(&(def.name.clone(), derive)).cloned()?;
    let (params, return_type) = concrete_params(&def.name, derive);
    let statements = match derive {
        Derive::Clone => super::clone::helper(context, def)?,
        Derive::Eq => super::eq::helper(context, def)?,
        Derive::Debug => super::debug::helper(context, def)?,
    };
    let body = context.builder.block(statements);
    let span = context.builder.span();
    Some(Item {
        kind: ItemKind::Function(FunctionItem {
            name,
            type_params: Vec::new(),
            const_params: Vec::new(),
            bounds: Vec::new(),
            exported: false,
            public: false,
            attributes: Vec::new(),
            params,
            return_type,
            clauses: Vec::new(),
            body,
        }),
        span,
    })
}

pub(super) fn impl_item(context: &mut Context<'_>, def: &TypeDef, derive: Derive) -> Option<Item> {
    let helper = context.helpers.get(&(def.name.clone(), derive))?.clone();
    let (params, return_type) = concrete_params(&def.name, derive);
    let mut args = Vec::new();
    for param in &params {
        args.push(context.builder.ident(&param.name));
    }
    let call = context.builder.call_name(&helper, args);
    let ret = context.builder.return_stmt(call);
    let body: Block = context.builder.block(vec![ret]);
    let method = FunctionItem {
        name: derive.method().to_owned(),
        type_params: Vec::new(),
        const_params: Vec::new(),
        bounds: Vec::new(),
        exported: false,
        public: false,
        attributes: Vec::<Attribute>::new(),
        params,
        return_type,
        clauses: Vec::new(),
        body,
    };
    Some(Item {
        kind: ItemKind::Impl(ImplItem {
            trait_name: derive.name().to_owned(),
            type_name: def.name.clone(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            types: Vec::new(),
            methods: vec![method],
        }),
        span: context.builder.span(),
    })
}
