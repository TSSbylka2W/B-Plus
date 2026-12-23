use crate::SynthError;
use crate::ast::{render_expr, render_type};
use bpc_parser::ast::{ContractKind, Expr, FunctionItem, ItemKind, Program, TypeExpr};
use bpc_parser::parse_program;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AxiomParam {
    pub name: String,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Axiom {
    pub name: String,
    pub params: Vec<AxiomParam>,
    pub return_type: TypeExpr,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
}

impl Axiom {
    #[must_use]
    pub fn has_contracts(&self) -> bool {
        !self.requires.is_empty() || !self.ensures.is_empty()
    }

    fn from_function(function: &FunctionItem) -> Self {
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        for clause in &function.clauses {
            match clause.kind {
                ContractKind::Requires => requires.push(clause.expr.clone()),
                ContractKind::Ensures => ensures.push(clause.expr.clone()),
                ContractKind::Decreases => {}
            }
        }
        let params = function
            .params
            .iter()
            .map(|param| AxiomParam {
                name: param.name.clone(),
                ty: param.ty.clone(),
            })
            .collect();
        Self {
            name: function.name.clone(),
            params,
            return_type: function.return_type.clone(),
            requires,
            ensures,
        }
    }

    fn to_source(&self) -> String {
        let params: Vec<String> = self
            .params
            .iter()
            .map(|param| format!("{}: {}", param.name, render_type(&param.ty)))
            .collect();
        let clauses: String = self
            .requires
            .iter()
            .map(|expr| format!(" requires({})", render_expr(expr)))
            .chain(
                self.ensures
                    .iter()
                    .map(|expr| format!(" ensures({})", render_expr(expr))),
            )
            .collect();
        format!(
            "#[total]\nfn {}({}) -> {}{} {{\n    return 0\n}}\n",
            self.name,
            params.join(", "),
            render_type(&self.return_type),
            clauses
        )
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AxiomDb {
    axioms: Vec<Axiom>,
}

impl AxiomDb {
    #[must_use]
    pub fn collect(program: &Program) -> Self {
        let mut axioms = Vec::new();
        for item in program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let total = function
                .attributes
                .iter()
                .any(|attribute| attribute.name == "total");
            if !total {
                continue;
            }
            let axiom = Axiom::from_function(function);
            if axiom.has_contracts() {
                axioms.push(axiom);
            }
        }
        Self { axioms }
    }

    pub fn collect_source(source: &str, file: &str) -> Result<Self, SynthError> {
        let program = parse_program(source, file)
            .map_err(|error| SynthError::new(format!("cannot parse axioms: {error:?}")))?;
        Ok(Self::collect(&program))
    }

    #[must_use]
    pub fn axioms(&self) -> &[Axiom] {
        &self.axioms
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Axiom> {
        self.axioms.iter().find(|axiom| axiom.name == name)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.axioms.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.axioms.len()
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for axiom in &self.axioms {
            text.push_str(&axiom.to_source());
            text.push('\n');
        }
        text
    }

    pub fn write(&self, path: impl AsRef<Path>) -> Result<(), SynthError> {
        fs::write(path, self.to_text().as_bytes())
            .map_err(|error| SynthError::new(format!("cannot write axioms: {error}")))
    }

    pub fn read(path: impl AsRef<Path>) -> Result<Self, SynthError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path)
            .map_err(|error| SynthError::new(format!("cannot read axioms: {error}")))?;
        Self::collect_source(&text, ".bpc-axioms")
    }

    pub fn from_text(text: &str) -> Result<Self, SynthError> {
        Self::collect_source(text, ".bpc-axioms")
    }
}
