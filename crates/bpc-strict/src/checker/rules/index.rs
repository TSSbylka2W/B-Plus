use super::net_wait::analyze_net_waiters;
use super::thread::{ThreadInput, analyze_threads};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Program, TypeExpr};
use bpc_resolver::{Def, DefId, DefKind, Resolution};
use bpc_typecheck::Ty;
use std::collections::{BTreeSet, HashMap};

pub struct Index {
    pub refs: HashMap<ByteSpan, DefId>,
    pub defs: HashMap<(ByteSpan, String), DefId>,
    pub def_kinds: HashMap<DefId, DefKind>,
    pub function_ids: HashMap<String, DefId>,
    pub globals: BTreeSet<DefId>,
    pub forbidden: BTreeSet<DefId>,
    pub net_waiters: BTreeSet<DefId>,
    pub lock_ranks: super::lock_rank::LockRanks,
}

impl Index {
    pub fn ref_at(&self, span: ByteSpan) -> Option<DefId> {
        self.refs.get(&span).copied()
    }

    pub fn local_at(&self, span: ByteSpan, name: &str) -> Option<DefId> {
        self.defs.get(&(span, name.to_owned())).copied()
    }

    pub fn def_kind(&self, id: DefId) -> Option<DefKind> {
        self.def_kinds.get(&id).copied()
    }
}

pub fn build_index(program: &Program, resolution: &Resolution) -> Index {
    let mut refs = HashMap::new();
    for reference in resolution.references() {
        refs.insert(reference.span(), reference.target());
    }
    let mut defs = HashMap::new();
    let mut def_kinds = HashMap::new();
    for def in resolution.defs() {
        def_kinds.insert(def.id(), def.kind());
        if matches!(
            def.kind(),
            DefKind::Local
                | DefKind::Parameter
                | DefKind::Global
                | DefKind::Const
                | DefKind::StateVariable
        ) {
            defs.insert((def.span(), def.name().to_owned()), def.id());
        }
    }
    let mut functions = BTreeSet::new();
    let mut function_ids = HashMap::new();
    let mut globals = BTreeSet::new();
    for def in resolution.defs() {
        if def.kind() == DefKind::Function {
            functions.insert(def.id());
            function_ids.insert(def.name().to_owned(), def.id());
        }
        if def.kind() == DefKind::Global {
            globals.insert(def.id());
        }
    }
    let input = ThreadInput {
        program,
        refs: &refs,
        globals: &globals,
        functions: &functions,
        function_ids: &function_ids,
    };
    let forbidden = analyze_threads(&input);
    let net_waiters = analyze_net_waiters(program, &refs, &functions, &function_ids);
    let lock_ranks = super::lock_rank::analyze_lock_ranks(program, &refs);
    Index {
        refs,
        defs,
        def_kinds,
        function_ids,
        globals,
        forbidden,
        net_waiters,
        lock_ranks,
    }
}

pub fn type_contains_ref(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Reference(_) | TypeExpr::MutableReference(_) | TypeExpr::Plastic(_) => true,
        TypeExpr::Array { length, element } => length.is_none() || type_contains_ref(element),
        TypeExpr::Pointer(element) => type_contains_ref(element),
        TypeExpr::Function { params, ret } => {
            params.iter().any(type_contains_ref) || type_contains_ref(ret)
        }
        TypeExpr::Named(_) | TypeExpr::Range { .. } => false,
    }
}

pub fn resolve_type_expr(ty: &TypeExpr, resolution: &Resolution) -> Ty {
    let stripped = bpc_parser::strip_qualifiers(ty);
    if stripped != *ty {
        return resolve_type_expr(&stripped, resolution);
    }
    match ty {
        TypeExpr::Named(name) => resolve_named(name, resolution),
        TypeExpr::Range { base, .. } => resolve_named(base, resolution),
        TypeExpr::Array { length, element } => Ty::Array {
            length: length.as_deref().and_then(|text| text.parse::<u64>().ok()),
            element: Box::new(resolve_type_expr(element, resolution)),
        },
        TypeExpr::Reference(inner) => Ty::Ref(Box::new(resolve_type_expr(inner, resolution))),
        TypeExpr::MutableReference(inner) => {
            Ty::MutRef(Box::new(resolve_type_expr(inner, resolution)))
        }
        TypeExpr::Plastic(inner) => Ty::MutRef(Box::new(resolve_type_expr(inner, resolution))),
        TypeExpr::Pointer(inner) => Ty::Ptr(Box::new(resolve_type_expr(inner, resolution))),
        TypeExpr::Function { params, ret } => Ty::Fn {
            params: params
                .iter()
                .map(|param| resolve_type_expr(param, resolution))
                .collect(),
            ret: Box::new(resolve_type_expr(ret, resolution)),
        },
    }
}

pub fn resolve_named(name: &str, resolution: &Resolution) -> Ty {
    if let Some(builtin) = bpc_typecheck::builtin_type(name) {
        return builtin;
    }
    if let Some(kind) = bpc_typecheck::IntKind::from_name(name) {
        return Ty::Int(kind);
    }
    match name {
        "f32" => Ty::F32,
        "f64" => Ty::F64,
        "bool" => Ty::Bool,
        "string" => Ty::String,
        "void" => Ty::Void,
        "any" | "Self" => Ty::Any,
        _ => {
            let root = name.split("::").next().unwrap_or(name);
            resolution
                .lookup_from_root(root)
                .filter(|id| def_is_type(resolution, *id))
                .map_or(Ty::Any, Ty::Named)
        }
    }
}

fn def_is_type(resolution: &Resolution, id: DefId) -> bool {
    resolution
        .def(id)
        .is_some_and(|def: &Def| def.kind().is_type())
}
