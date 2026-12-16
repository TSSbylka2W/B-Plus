mod aggregate;
mod expr;
mod flow;
mod items;
mod ops;
mod stmt;

use crate::checked::CheckedProgram;
use crate::error::TypeCheckError;
use crate::ty::{IntKind, Ty, ty_display};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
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

#[derive(Clone, Debug)]
pub struct Binding {
    pub(crate) ty: Ty,
    pub(crate) mutable: bool,
}

pub struct Checker<'a> {
    pub(crate) program: &'a Program,
    pub(crate) resolution: &'a Resolution,
    pub(crate) file: String,
    pub(crate) errors: Vec<Diagnostic>,
    pub(crate) types: HashMap<ByteSpan, Ty>,
    pub(crate) coerced: HashMap<ByteSpan, Ty>,
    pub(crate) struct_fields: BTreeMap<DefId, BTreeMap<String, Ty>>,
    pub(crate) env: Vec<BTreeMap<String, Binding>>,
    pub(crate) return_ty: Ty,
    pub(crate) loop_depth: usize,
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
            env: Vec::new(),
            return_ty: Ty::Void,
            loop_depth: 0,
        }
    }

    fn run(&mut self) {
        self.collect_struct_layouts();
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
            Ok(CheckedProgram::new(self.types, self.coerced))
        } else {
            Err(TypeCheckError::new(self.errors))
        }
    }

    fn declare_builtins(&mut self) {
        let print = Ty::Fn {
            params: vec![Ty::String],
            ret: Box::new(Ty::Void),
        };
        self.bind("print", print, false);
        let print_i64 = Ty::Fn {
            params: vec![Ty::Int(IntKind::I64)],
            ret: Box::new(Ty::Void),
        };
        self.bind("print_i64", print_i64, false);
        let len = Ty::Fn {
            params: vec![Ty::Any],
            ret: Box::new(Ty::Int(IntKind::I64)),
        };
        self.bind("len", len, false);
    }

    pub(crate) fn push_scope(&mut self) {
        self.env.push(BTreeMap::new());
    }

    pub(crate) fn pop_scope(&mut self) {
        self.env.pop();
    }

    pub(crate) fn bind(&mut self, name: &str, ty: Ty, mutable: bool) {
        if let Some(scope) = self.env.last_mut() {
            scope.insert(name.to_owned(), Binding { ty, mutable });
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

    pub(crate) fn resolve_type(&mut self, ty: &TypeExpr) -> Ty {
        match ty {
            TypeExpr::Named(name) => self.resolve_named_type(name),
            TypeExpr::Array { length, element } => Ty::Array {
                length: *length,
                element: Box::new(self.resolve_type(element)),
            },
            TypeExpr::Reference(inner) => Ty::Ref(Box::new(self.resolve_type(inner))),
            TypeExpr::MutableReference(inner) => Ty::MutRef(Box::new(self.resolve_type(inner))),
        }
    }

    fn resolve_named_type(&self, name: &str) -> Ty {
        if let Some(kind) = IntKind::from_name(name) {
            return Ty::Int(kind);
        }
        match name {
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            "bool" => Ty::Bool,
            "string" => Ty::String,
            "void" => Ty::Void,
            "any" | "Self" => Ty::Any,
            _ => self.resolve_user_type(name),
        }
    }

    fn resolve_user_type(&self, name: &str) -> Ty {
        let root = name.split("::").next().map_or(name, |root| root);
        let resolution = self.resolution;
        if let Some(def_id) = resolution.lookup_from_root(root)
            && resolution
                .def(def_id)
                .is_some_and(|def| def.kind().is_type())
        {
            return Ty::Named(def_id);
        }
        Ty::Any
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
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.clone())
                    .with_span(span)
                    .with_help(help),
            );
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
            Literal::Null => Ty::Any,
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
