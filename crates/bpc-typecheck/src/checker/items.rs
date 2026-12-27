use super::Checker;
use crate::ty::Ty;
use bpc_parser::ast::{
    AssignOp, Block, EntryItem, Expr, ExprKind, FireItem, FunctionItem, ItemKind, PipelineItem,
    StateItem, StateMember, Stmt, StmtKind, StructItem, Transition,
};

const PIPELINE_SYMBOLS: &[&str] = &["dispatch", "input", "transient", "output"];
const TIMEOUT_MSG: &str = "state timeout must be an integer number of milliseconds";
const GUARD_MSG: &str = "use a boolean expression for the guard";

impl Checker<'_> {
    pub(crate) fn collect_struct_layouts(&mut self) {
        let program = self.program;
        for item in program.items() {
            if let ItemKind::Struct(struct_item) = &item.kind
                && struct_item.is_view
                && let Some(def_id) = self.struct_def_id(&struct_item.name)
            {
                self.view_structs.insert(def_id);
            }
        }
        for item in program.items() {
            if let ItemKind::Struct(struct_item) = &item.kind {
                self.collect_struct_layout(struct_item);
            }
        }
    }
    pub(crate) fn collect_enum_layouts(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Enum(item_enum) = &item.kind else {
                continue;
            };
            let Some(def_id) = self.resolution.lookup_from_root(&item_enum.name) else {
                continue;
            };
            let variants = item_enum
                .variants
                .iter()
                .map(|variant| {
                    let fields = variant
                        .fields
                        .iter()
                        .map(|field| self.resolve_type(field))
                        .collect();
                    (variant.name.clone(), fields)
                })
                .collect();
            self.enum_variants.insert(def_id, variants);
        }
    }
    fn collect_struct_layout(&mut self, item: &StructItem) {
        let Some(def_id) = self.struct_def_id(&item.name) else {
            return;
        };
        let mut fields = std::collections::BTreeMap::new();
        for field in &item.fields {
            let ty = self.resolve_type(&field.ty);
            self.reject_view_storage(&ty, field.span);
            fields.insert(field.name.clone(), ty);
        }
        self.struct_fields.insert(def_id, fields);
    }
    pub(crate) fn collect_function_signatures(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let bounds: Vec<Option<(u64, Option<u64>)>> = function
                .params
                .iter()
                .map(|param| param.ty.as_bounded_bytes())
                .collect();
            if bounds.iter().any(Option::is_some) {
                self.bounded_functions.insert(function.name.clone(), bounds);
            }
            let parameter_names = function
                .params
                .iter()
                .map(|param| param.name.clone())
                .collect();
            self.function_params
                .insert(function.name.clone(), parameter_names);
            let params: Vec<Ty> = function
                .params
                .iter()
                .map(|param| self.resolve_type(&param.ty))
                .collect();
            for ty in &params {
                self.reject_view_value(ty, function.body.span);
            }
            let ret = self.resolve_type(&function.return_type);
            self.reject_view_storage(&ret, function.body.span);
            let signature = Ty::Fn {
                params,
                ret: Box::new(ret),
            };
            self.bind(&function.name, signature, false);
        }
    }
    pub(crate) fn collect_globals(&mut self) {
        let program = self.program;
        self.declaring_global = true;
        for item in program.items() {
            if let ItemKind::Global(statement) = &item.kind
                && let StmtKind::Let(let_stmt) = &statement.kind
            {
                let annotated = let_stmt.ty.as_ref().map(|ty| self.resolve_type(ty));
                let init_ty = let_stmt
                    .init
                    .as_ref()
                    .map(|init| self.check_expr(init, annotated.as_ref()));
                let ty = annotated.or(init_ty).unwrap_or(Ty::Any);
                self.reject_view_storage(&ty, statement.span);
                let origins = let_stmt
                    .init
                    .as_ref()
                    .map_or_default(|init| self.expr_origins(init.span));
                self.bind_let_at(let_stmt, ty, statement.span, origins);
            }
        }
        self.declaring_global = false;
    }
    pub(crate) fn check_fires(&mut self) {
        let program = self.program;
        for item in program.items() {
            if let ItemKind::Fire(fire) = &item.kind {
                self.check_fire(fire);
            }
        }
    }

    fn check_fire(&mut self, fire: &FireItem) {
        for arg in &fire.args {
            self.check_expr(arg, None);
        }
    }

    pub(crate) fn check_functions(&mut self) {
        let program = self.program;
        for item in program.items() {
            if let ItemKind::Function(function) = &item.kind {
                self.check_function(function);
            }
        }
    }

    fn check_function(&mut self, function: &FunctionItem) {
        self.begin_function_borrow(&function.body);
        self.push_scope();
        for param in &function.params {
            let ty = self.resolve_type(&param.ty);
            self.bind(&param.name, ty, false);
        }
        let return_ty = self.resolve_type(&function.return_type);
        self.check_body(&function.body, return_ty);
        self.pop_scope();
    }

    pub(crate) fn check_entries(&mut self) {
        let program = self.program;
        for item in program.items() {
            if let ItemKind::Entry(entry) = &item.kind {
                self.check_entry(entry);
            }
        }
    }

    fn check_entry(&mut self, entry: &EntryItem) {
        self.push_scope();
        self.check_body(&entry.body, Ty::Void);
        self.pop_scope();
    }

    fn check_body(&mut self, block: &Block, return_ty: Ty) {
        let previous_return = std::mem::replace(&mut self.return_ty, return_ty);
        let previous_loop = std::mem::replace(&mut self.loop_depth, 0);
        self.check_block(block);
        self.return_ty = previous_return;
        self.loop_depth = previous_loop;
    }

    pub(crate) fn check_states(&mut self) {
        let program = self.program;
        for item in program.items() {
            if let ItemKind::State(state) = &item.kind {
                self.check_state(state);
            }
        }
    }

    fn check_state(&mut self, state: &StateItem) {
        self.push_scope();
        let previous_return = std::mem::replace(&mut self.return_ty, Ty::Void);
        let previous_loop = std::mem::replace(&mut self.loop_depth, 0);
        for member in &state.members {
            if let StateMember::Var(statement) = member
                && let StmtKind::Let(let_stmt) = &statement.kind
            {
                self.bind_let(
                    &let_stmt.name,
                    Ty::Any,
                    let_stmt.mutable,
                    let_stmt.keyword,
                    let_stmt.keyword_span,
                );
            }
        }
        for member in &state.members {
            if let StateMember::Var(statement) = member
                && let StmtKind::Let(let_stmt) = &statement.kind
            {
                self.check_state_var(let_stmt);
            }
        }
        for member in &state.members {
            match member {
                StateMember::Var(_) => {}
                StateMember::Entry(block) | StateMember::Exit(block) => {
                    self.check_block(block);
                }
                StateMember::Transition(transition) => self.check_transition(transition),
            }
        }
        self.return_ty = previous_return;
        self.loop_depth = previous_loop;
        self.pop_scope();
    }

    fn check_state_var(&mut self, let_stmt: &bpc_parser::ast::LetStmt) {
        let annotated = let_stmt.ty.as_ref().map(|ty| self.resolve_type(ty));
        let init_ty = let_stmt
            .init
            .as_ref()
            .map(|init| self.check_expr(init, annotated.as_ref()));
        let ty = annotated.or(init_ty).unwrap_or(Ty::Any);
        self.update_binding(&let_stmt.name, ty);
    }

    fn check_transition(&mut self, transition: &Transition) {
        let int_ty = Ty::Int(crate::ty::IntKind::I64);
        if let Some(timeout) = &transition.timeout {
            self.check_expr_with(timeout, Some(&int_ty), "E0301", TIMEOUT_MSG);
        }
        let bool_ty = Ty::Bool;
        if let Some(guard) = &transition.guard {
            self.check_expr_with(guard, Some(&bool_ty), "E0313", GUARD_MSG);
        }
        if let Some(body) = &transition.body {
            self.check_block(body);
        }
    }

    pub(crate) fn check_pipelines(&mut self) {
        let program = self.program;
        for item in program.items() {
            if let ItemKind::Pipeline(pipeline) = &item.kind {
                self.check_pipeline(pipeline);
            }
        }
    }

    fn check_pipeline(&mut self, pipeline: &PipelineItem) {
        self.push_scope();
        for name in PIPELINE_SYMBOLS {
            self.bind(name, Ty::Any, false);
        }
        for resource in &pipeline.resources {
            self.bind(&resource.name, Ty::Any, false);
        }
        for pass in &pipeline.passes {
            self.bind(&pass.name, Ty::Any, false);
        }
        self.check_pipeline_resources(pipeline);
        for resource in &pipeline.resources {
            for statement in &resource.statements {
                self.check_pipeline_stmt(statement);
            }
        }
        for pass in &pipeline.passes {
            for statement in &pass.statements {
                self.check_pipeline_stmt(statement);
            }
        }
        self.pop_scope();
    }

    fn check_pipeline_stmt(&mut self, statement: &Stmt) {
        if let Some(value) = pipeline_property_value(statement) {
            self.check_expr(value, None);
        } else {
            self.check_stmt(statement);
        }
    }
}

fn pipeline_property_value(statement: &Stmt) -> Option<&Expr> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign { target, op, value } = &expr.kind else {
        return None;
    };
    (*op == AssignOp::Assign && matches!(&target.kind, ExprKind::Identifier(_))).then_some(value)
}
