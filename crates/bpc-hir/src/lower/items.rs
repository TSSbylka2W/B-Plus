use super::{Binding, Lowerer};
use crate::ids::{EnumId, FunctionId, GlobalId, StructId};
use crate::module::{
    BuiltinFunction, HirEnum, HirField, HirFunction, HirFunctionKind, HirGlobal, HirStruct,
    HirVariant,
};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, StmtKind};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;
use std::collections::HashMap;

impl Lowerer<'_> {
    pub fn predeclare_structs(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Struct(item_struct) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&item_struct.name) else {
                self.error(
                    "E0501",
                    format!("struct `{}` has no resolved declaration", item_struct.name),
                    item.span,
                    "check that the struct is declared at module scope",
                );
                continue;
            };
            let fields = item_struct
                .fields
                .iter()
                .map(|field| HirField {
                    name: field.name.clone(),
                    ty: self.resolve_type(&field.ty),
                })
                .collect();
            let id = StructId::new(self.structs.len());
            self.struct_ids.insert(def, id);
            self.structs.push(HirStruct {
                id,
                def,
                name: item_struct.name.clone(),
                fields,
                span: item.span,
            });
        }
    }
    pub fn predeclare_enums(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Enum(item_enum) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&item_enum.name) else {
                self.error(
                    "E0501",
                    format!("enum `{}` has no resolved declaration", item_enum.name),
                    item.span,
                    "check that the enum is declared at module scope",
                );
                continue;
            };
            let resolution = self.resolution;
            let variant_defs: HashMap<String, bpc_resolver::DefId> = resolution
                .variants_of(def)
                .map(|variant| (variant.name().to_owned(), variant.id()))
                .collect();
            let variants = item_enum
                .variants
                .iter()
                .map(|variant| HirVariant {
                    name: variant.name.clone(),
                    def: variant_defs.get(&variant.name).copied().unwrap_or(def),
                    fields: variant
                        .fields
                        .iter()
                        .map(|field| self.resolve_type(field))
                        .collect(),
                })
                .collect();
            let id = EnumId::new(self.enums.len());
            self.enum_ids.insert(def, id);
            self.enums.push(HirEnum {
                id,
                def,
                name: item_enum.name.clone(),
                variants,
                span: item.span,
            });
        }
    }
    pub fn predeclare_functions(&mut self) {
        let resolution = self.resolution;
        let builtins: Vec<(String, bpc_resolver::DefId)> = resolution
            .defs()
            .iter()
            .filter(|def| def.kind() == DefKind::BuiltinFunction)
            .filter(|def| BuiltinFunction::from_name(def.name()).is_some())
            .map(|def| (def.name().to_owned(), def.id()))
            .collect();
        for (name, def) in builtins {
            let builtin = BuiltinFunction::from_name(&name);
            if let Some(kind) = builtin {
                self.push_function(
                    def,
                    name,
                    HirFunctionKind::Builtin(kind),
                    Ty::Void,
                    ByteSpan::saturating_new(0, 0),
                );
            }
        }
        let program = self.program;
        for item in program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&function.name) else {
                self.error(
                    "E0501",
                    format!("function `{}` has no resolved declaration", function.name),
                    item.span,
                    "check that the function is declared at module scope",
                );
                continue;
            };
            let return_type = self.resolve_type(&function.return_type);
            let return_range = crate::lower::types::range_bounds(&function.return_type);
            let total = function
                .attributes
                .iter()
                .any(|attribute| attribute.name == "total");
            let secret = function
                .attributes
                .iter()
                .any(|attribute| attribute.name == "secret");
            let id = self.push_function(
                def,
                function.name.clone(),
                HirFunctionKind::User,
                return_type,
                item.span,
            );
            if let Some(slot) = self.functions.get_mut(id.index()) {
                slot.return_range = return_range;
                slot.total = total;
                slot.secret = secret;
            }
        }
    }
    fn push_function(
        &mut self,
        def: bpc_resolver::DefId,
        name: String,
        kind: HirFunctionKind,
        return_type: Ty,
        span: ByteSpan,
    ) -> FunctionId {
        let id = FunctionId::new(self.functions.len());
        self.function_ids.insert(def, id);
        self.functions.push(HirFunction {
            id,
            def,
            name,
            kind,
            params: Vec::new(),
            param_ranges: Vec::new(),
            param_min_lengths: Vec::new(),
            return_range: None,
            total: false,
            secret: false,
            return_type,
            locals: Vec::new(),
            body: Self::empty_block(span),
            span,
        });
        id
    }

    pub fn predeclare_globals(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Global(statement) = &item.kind else {
                continue;
            };
            let StmtKind::Let(let_stmt) = &statement.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&let_stmt.name) else {
                self.error(
                    "E0501",
                    format!("global `{}` has no resolved declaration", let_stmt.name),
                    item.span,
                    "check that the global is declared at module scope",
                );
                continue;
            };
            let ty = let_stmt.ty.as_ref().map_or_else(
                || {
                    let_stmt
                        .init
                        .as_ref()
                        .map_or(Ty::Any, |init| self.ty_of_expr(init))
                },
                |annotation| self.resolve_type(annotation),
            );
            self.push_global(def, let_stmt.name.clone(), ty, let_stmt.mutable, item.span);
        }
    }

    pub fn push_global(
        &mut self,
        def: bpc_resolver::DefId,
        name: String,
        ty: Ty,
        mutable: bool,
        span: ByteSpan,
    ) -> GlobalId {
        let id = GlobalId::new(self.globals.len());
        self.global_ids.insert(def, id);
        self.globals.push(HirGlobal {
            id,
            def,
            name,
            ty,
            mutable,
            init: None,
            locals: Vec::new(),
            span,
        });
        id
    }

    pub fn lower_module_globals(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Global(statement) = &item.kind else {
                continue;
            };
            let StmtKind::Let(let_stmt) = &statement.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&let_stmt.name) else {
                continue;
            };
            let Some(id) = self.global_ids.get(&def).copied() else {
                continue;
            };
            self.reset_locals();
            let init = let_stmt.init.as_ref().map(|init| self.lower_expr(init));
            let locals = std::mem::take(&mut self.locals);
            if let Some(slot) = self.globals.get_mut(id.index()) {
                slot.init = init;
                slot.locals = locals;
            }
        }
        self.env.clear();
    }
    pub fn lower_functions(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&function.name) else {
                continue;
            };
            let Some(id) = self.function_ids.get(&def).copied() else {
                continue;
            };
            self.reset_locals();
            let mut params = Vec::with_capacity(function.params.len());
            let mut param_ranges = Vec::with_capacity(function.params.len());
            let mut param_min_lengths = Vec::with_capacity(function.params.len());
            for param in &function.params {
                let ty = self.resolve_type(&param.ty);
                let align = bpc_parser::alignment_of(&param.ty).unwrap_or(1);
                let flags = bpc_parser::qualifier_flags(&param.ty);
                let local = self.new_local(&param.name, ty, false, align, flags, item.span);
                self.bind(&param.name, Binding::Local(local));
                params.push(local);
                param_ranges.push(crate::lower::types::range_bounds(&param.ty));
                param_min_lengths.push(param.ty.as_bounded_bytes().map(|(min, _)| min));
            }
            let mut body = self.lower_block(&function.body);
            if let Some(core) = super::pin::pin_core(function) {
                super::pin::prepend_pin(&self.functions, &mut body, core, item.span);
            }
            let locals = std::mem::take(&mut self.locals);
            if let Some(slot) = self.functions.get_mut(id.index()) {
                slot.params = params;
                slot.param_ranges = param_ranges;
                slot.param_min_lengths = param_min_lengths;
                slot.locals = locals;
                slot.body = body;
            }
        }
        self.env.clear();
    }
}
