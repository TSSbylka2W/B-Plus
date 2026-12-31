mod abort_methods;
mod aggregate;
mod bind;
mod borrow;
mod borrow_lifetime;
mod borrow_path;
mod borrow_scan;
mod builtins;
mod builtins_extra;
mod builtins_io;
mod builtins_parallel;
mod builtins_simd;
mod expr;
mod expr_control;
mod flow;
mod gpu;
mod gpu_builtins;
mod items;
mod ops;
mod scan_methods;
mod stmt;
mod unary;
mod view;

use crate::checked::CheckedProgram;
use crate::error::TypeCheckError;
use crate::layout::LayoutEngine;
use crate::ty::{IntKind, Ty, ty_display};
use bpc_diagnostics::{ByteSpan, Diagnostic, Edit, Fix, FixSafety, Severity, Stage};
use bpc_parser::ast::{Literal, Program, TypeExpr};
use bpc_resolver::{DefId, DefKind, Resolution};
use std::collections::{BTreeMap, HashMap};

pub fn check_program(
    program: &Program,
    resolution: &Resolution,
    file: &str,
) -> Result<CheckedProgram, TypeCheckError> {
    let mut checker = Checker::new(program, resolution, file);
    checker.run();
    checker.finish()
}

pub type BoundedFunctions = HashMap<String, Vec<Option<(u64, Option<u64>)>>>;

#[derive(Clone)]
pub struct Binding {
    pub(crate) ty: Ty,
    pub(crate) mutable: bool,
    pub(crate) mutable_fix_at: Option<u32>,
    pub(crate) id: u32,
    pub(crate) origins: std::collections::BTreeSet<borrow_path::BorrowPath>,
}

pub struct Checker<'a> {
    pub(crate) program: &'a Program,
    pub(crate) resolution: &'a Resolution,
    pub(crate) file: String,
    pub(crate) errors: Vec<Diagnostic>,
    pub(crate) types: HashMap<ByteSpan, Ty>,
    pub(crate) coerced: HashMap<ByteSpan, Ty>,
    pub(crate) struct_fields: BTreeMap<DefId, BTreeMap<String, Ty>>,
    pub(crate) enum_variants: BTreeMap<DefId, Vec<(String, Vec<Ty>)>>,
    pub(crate) view_structs: std::collections::BTreeSet<DefId>,
    pub(crate) layouts: LayoutEngine,
    pub(crate) env: Vec<BTreeMap<String, Binding>>,
    pub(crate) return_ty: Ty,
    pub(crate) loop_depth: usize,
    pub(crate) borrow: borrow::BorrowState,
    pub(crate) borrow_scopes: Vec<Vec<u32>>,
    pub(crate) declaring_global: bool,
    pub(crate) skip_place_checks: usize,
    pub(crate) bounded_functions: BoundedFunctions,
    pub(crate) bounded_callee_direct: bool,
    pub(crate) function_params: HashMap<String, Vec<String>>,
    pub(crate) named_call_order: HashMap<ByteSpan, Vec<usize>>,
}

impl<'a> Checker<'a> {
    fn new(program: &'a Program, resolution: &'a Resolution, file: &str) -> Self {
        Self {
            program,
            resolution,
            file: file.to_owned(),
            errors: Vec::new(),
            types: HashMap::new(),
            coerced: HashMap::new(),
            struct_fields: BTreeMap::new(),
            enum_variants: BTreeMap::new(),
            view_structs: std::collections::BTreeSet::new(),
            layouts: LayoutEngine::default(),
            env: Vec::new(),
            return_ty: Ty::Void,
            loop_depth: 0,
            borrow: borrow::BorrowState::default(),
            borrow_scopes: Vec::new(),
            declaring_global: false,
            skip_place_checks: 0,
            bounded_functions: HashMap::new(),
            bounded_callee_direct: false,
            function_params: HashMap::new(),
            named_call_order: HashMap::new(),
        }
    }

    fn run(&mut self) {
        let (layouts, errors) = LayoutEngine::build(self.program, self.resolution, &self.file);
        self.layouts = layouts;
        self.errors.extend(errors);
        self.collect_struct_layouts();
        self.check_gpu_layout_structs();
        self.collect_enum_layouts();
        self.push_scope();
        self.declare_builtins();
        self.collect_function_signatures();
        self.collect_globals();
        self.check_fires();
        self.check_functions();
        self.check_entries();
        self.check_states();
        self.check_pipelines();
        self.pop_scope();
    }

    fn finish(self) -> Result<CheckedProgram, TypeCheckError> {
        if self.errors.is_empty() {
            Ok(CheckedProgram::new(
                self.types,
                self.coerced,
                self.layouts,
                self.named_call_order,
            ))
        } else {
            Err(TypeCheckError::new(self.errors))
        }
    }

    pub(crate) fn push_scope(&mut self) {
        self.env.push(BTreeMap::new());
        self.borrow_scopes.push(Vec::new());
    }

    pub(crate) fn pop_scope(&mut self) {
        self.env.pop();
        if let Some(popped) = self.borrow_scopes.pop() {
            self.check_scope_end(&popped);
        }
    }

    pub(crate) fn update_binding(&mut self, name: &str, ty: Ty) {
        for scope in self.env.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                binding.ty = ty;
                return;
            }
        }
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<Binding> {
        for scope in self.env.iter().rev() {
            if let Some(binding) = scope.get(name) {
                return Some(binding.clone());
            }
        }
        None
    }

    pub(crate) fn lookup_ty(&self, name: &str) -> Option<Ty> {
        self.lookup(name).map(|binding| binding.ty)
    }

    pub(crate) fn resolve_type(&self, ty: &TypeExpr) -> Ty {
        crate::ty::resolve_type(ty, self.resolution)
    }

    pub(crate) fn struct_def_id(&self, name: &str) -> Option<DefId> {
        let def_id = self.resolution.lookup_from_root(name)?;
        let def = self.resolution.def(def_id)?;
        if def.kind() == DefKind::StructType {
            Some(def_id)
        } else {
            None
        }
    }

    pub(crate) fn ty_name(&self, ty: &Ty) -> String {
        ty_display(ty, self.resolution)
    }

    pub(crate) fn error(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        self.error_with_fix(code, message, span, help, None);
    }

    pub(crate) fn error_with_fix(
        &mut self,
        code: &str,
        message: String,
        span: ByteSpan,
        help: &str,
        fix: Option<Fix>,
    ) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message);
        if let Ok(diagnostic) = created {
            let diagnostic = diagnostic
                .with_file(self.file.clone())
                .with_span(span)
                .with_help(help);
            let diagnostic = match fix {
                Some(fix) => diagnostic.with_fix(fix),
                None => diagnostic,
            };
            self.errors.push(diagnostic);
        }
    }

    pub(crate) fn mismatch(
        &mut self,
        code: &str,
        expected: &Ty,
        actual: &Ty,
        span: ByteSpan,
        help: &str,
    ) {
        let expected_name = self.ty_name(expected);
        let actual_name = self.ty_name(actual);
        let message = format!("expected `{expected_name}`, found `{actual_name}`");
        self.error(code, message, span, help);
    }

    pub(crate) fn literal_type(literal: &Literal, expected: Option<&Ty>) -> Ty {
        match literal {
            Literal::Int(_) => Self::integer_literal_type(expected),
            Literal::Float(_) => match expected {
                Some(Ty::F32) => Ty::F32,
                _ => Ty::F64,
            },
            Literal::String(_) | Literal::ByteString(_) => Ty::String,
            Literal::Char(_) => Ty::Int(IntKind::I32),
            Literal::Byte(_) => Ty::Int(IntKind::U8),
            Literal::Bool(_) => Ty::Bool,
            Literal::Null => Ty::Null,
        }
    }

    fn integer_literal_type(expected: Option<&Ty>) -> Ty {
        match expected {
            Some(Ty::Int(kind)) => Ty::Int(*kind),
            _ => Ty::Int(IntKind::I64),
        }
    }

    pub(crate) fn binary_op_symbol(op: bpc_parser::ast::BinaryOp) -> &'static str {
        use bpc_parser::ast::BinaryOp;
        match op {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
            BinaryOp::Remainder => "%",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitOr => "|",
            BinaryOp::BitXor => "^",
            BinaryOp::ShiftLeft => "<<",
            BinaryOp::ShiftRight => ">>",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEqual => ">=",
            BinaryOp::LogicalAnd => "&&",
            BinaryOp::LogicalOr => "||",
        }
    }
}

pub fn make_mutable_fix(offset: u32) -> Option<Fix> {
    let edit = Edit::try_new(offset, offset, " mut").ok()?;
    Fix::try_new("make the binding mutable", FixSafety::Safe, vec![edit]).ok()
}
