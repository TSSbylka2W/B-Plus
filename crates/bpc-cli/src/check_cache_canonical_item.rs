use crate::check_cache_canonical::CanonicalEncoder;
use crate::check_cache_canonical_expr::encode_expr;
use crate::check_cache_canonical_stmt::{encode_block, encode_stmt};
use crate::check_cache_canonical_type::{
    encode_assoc_decl, encode_attributes, encode_binding, encode_clauses, encode_field,
    encode_params, encode_trait_method, encode_type, encode_type_list,
};
use bpc_parser::ast::{
    EntryItem, EnumItem, FireItem, FunctionItem, ImplItem, Item, ItemKind, PipelineItem, StateItem,
    StateMember, StructItem, TraitItem, Transition,
};

pub fn encode_item(encoder: &mut CanonicalEncoder, item: &Item) {
    match &item.kind {
        ItemKind::Function(function) => {
            encoder.tag(1);
            encode_function(encoder, function);
        }
        ItemKind::Struct(item_struct) => encode_struct(encoder, item_struct),
        ItemKind::Enum(item_enum) => encode_enum(encoder, item_enum),
        ItemKind::Trait(item_trait) => encode_trait(encoder, item_trait),
        ItemKind::Impl(item_impl) => encode_impl(encoder, item_impl),
        ItemKind::State(item_state) => encode_state(encoder, item_state),
        ItemKind::Entry(entry) => encode_entry(encoder, entry),
        ItemKind::Fire(fire) => encode_fire(encoder, fire),
        ItemKind::Pipeline(pipeline) => encode_pipeline(encoder, pipeline),
        ItemKind::Import(import) => {
            encoder.tag(10);
            encoder.text(&import.path);
        }
        ItemKind::Global(statement) => {
            encoder.tag(11);
            encode_stmt(encoder, statement);
        }
    }
}

fn encode_function(encoder: &mut CanonicalEncoder, function: &FunctionItem) {
    encoder.text(&function.name);
    encode_type_list(encoder, &function.type_params);
    encode_type_list(encoder, &function.const_params);
    encoder.count(function.bounds.len());
    for bound in &function.bounds {
        encoder.text(&bound.ty);
        encoder.text(&bound.trait_name);
    }
    encoder.flag(function.exported);
    encode_attributes(encoder, &function.attributes);
    encode_params(encoder, &function.params);
    encode_type(encoder, &function.return_type);
    encode_clauses(encoder, &function.clauses);
    encode_block(encoder, &function.body);
}

fn encode_struct(encoder: &mut CanonicalEncoder, item_struct: &StructItem) {
    encoder.tag(2);
    encoder.text(&item_struct.name);
    encode_type_list(encoder, &item_struct.type_params);
    encode_type_list(encoder, &item_struct.const_params);
    encoder.flag(item_struct.is_view);
    encode_attributes(encoder, &item_struct.attributes);
    encoder.count(item_struct.fields.len());
    for field in &item_struct.fields {
        encode_field(encoder, field);
    }
}

fn encode_enum(encoder: &mut CanonicalEncoder, item_enum: &EnumItem) {
    encoder.tag(3);
    encoder.text(&item_enum.name);
    encode_type_list(encoder, &item_enum.type_params);
    encode_type_list(encoder, &item_enum.const_params);
    encode_attributes(encoder, &item_enum.attributes);
    encoder.count(item_enum.variants.len());
    for variant in &item_enum.variants {
        encoder.text(&variant.name);
        encoder.count(variant.fields.len());
        for field in &variant.fields {
            encode_type(encoder, field);
        }
    }
}

fn encode_trait(encoder: &mut CanonicalEncoder, item_trait: &TraitItem) {
    encoder.tag(4);
    encoder.text(&item_trait.name);
    encode_type_list(encoder, &item_trait.type_params);
    encode_attributes(encoder, &item_trait.constraints);
    encoder.count(item_trait.types.len());
    for item_type in &item_trait.types {
        encode_assoc_decl(encoder, item_type);
    }
    encoder.count(item_trait.methods.len());
    for method in &item_trait.methods {
        encode_trait_method(encoder, method);
    }
}

fn encode_impl(encoder: &mut CanonicalEncoder, item_impl: &ImplItem) {
    encoder.tag(5);
    encoder.text(&item_impl.trait_name);
    encoder.text(&item_impl.type_name);
    encode_type_list(encoder, &item_impl.type_params);
    encoder.count(item_impl.bounds.len());
    for bound in &item_impl.bounds {
        encoder.text(&bound.ty);
        encoder.text(&bound.trait_name);
    }
    encoder.count(item_impl.types.len());
    for binding in &item_impl.types {
        encode_binding(encoder, binding);
    }
    encoder.count(item_impl.methods.len());
    for method in &item_impl.methods {
        encode_function(encoder, method);
    }
}

fn encode_state(encoder: &mut CanonicalEncoder, item_state: &StateItem) {
    encoder.tag(6);
    encoder.text(&item_state.name);
    encoder.flag(item_state.final_state);
    encoder.count(item_state.members.len());
    for member in &item_state.members {
        match member {
            StateMember::Var(statement) => {
                encoder.tag(1);
                encode_stmt(encoder, statement);
            }
            StateMember::Entry(block) => {
                encoder.tag(2);
                encode_block(encoder, block);
            }
            StateMember::Exit(block) => {
                encoder.tag(3);
                encode_block(encoder, block);
            }
            StateMember::Transition(transition) => {
                encoder.tag(4);
                encode_transition(encoder, transition);
            }
        }
    }
}

fn encode_transition(encoder: &mut CanonicalEncoder, transition: &Transition) {
    encoder.text(&transition.event);
    encode_optional_expr(encoder, transition.timeout.as_ref());
    encode_optional_expr(encoder, transition.guard.as_ref());
    encoder.text(&transition.target);
    encoder.flag(transition.body.is_some());
    if let Some(body) = &transition.body {
        encode_block(encoder, body);
    }
}

fn encode_optional_expr(encoder: &mut CanonicalEncoder, expr: Option<&bpc_parser::ast::Expr>) {
    encoder.flag(expr.is_some());
    if let Some(expr) = expr {
        encode_expr(encoder, expr);
    }
}

fn encode_entry(encoder: &mut CanonicalEncoder, entry: &EntryItem) {
    encoder.tag(7);
    encoder.text(&entry.name);
    encode_block(encoder, &entry.body);
}

fn encode_fire(encoder: &mut CanonicalEncoder, fire: &FireItem) {
    encoder.tag(8);
    encoder.text(&fire.event);
    encoder.count(fire.args.len());
    for arg in &fire.args {
        encode_expr(encoder, arg);
    }
}

fn encode_pipeline(encoder: &mut CanonicalEncoder, pipeline: &PipelineItem) {
    encoder.tag(9);
    encoder.text(&pipeline.name);
    encoder.count(pipeline.resources.len());
    for resource in &pipeline.resources {
        encode_statement_block(encoder, &resource.name, &resource.statements);
    }
    encoder.count(pipeline.passes.len());
    for pass in &pipeline.passes {
        encode_statement_block(encoder, &pass.name, &pass.statements);
    }
}

fn encode_statement_block(
    encoder: &mut CanonicalEncoder,
    name: &str,
    statements: &[bpc_parser::ast::Stmt],
) {
    encoder.text(name);
    encoder.count(statements.len());
    for statement in statements {
        encode_stmt(encoder, statement);
    }
}
