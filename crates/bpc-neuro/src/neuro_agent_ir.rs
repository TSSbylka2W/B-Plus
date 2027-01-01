use crate::neuro_agent_plan::TaskPlan;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IrExpr {
    Int(i64),
    Bool(bool),
    Var(String),
    Unary(String, Box<Self>),
    Binary(String, Box<Self>, Box<Self>),
    Call(String, Vec<Self>),
    Field(Box<Self>, String),
    Cond(Box<Self>, Box<Self>, Box<Self>),
    Index(Box<Self>, Box<Self>),
    Method(Box<Self>, String, Vec<Self>),
    Cast(Box<Self>, String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollectionLoop {
    pub source: String,
    pub index: String,
    pub item: String,
    pub acc: String,
    pub ty: String,
    pub init: IrExpr,
    pub op: String,
    pub body: IrExpr,
    pub filter: Option<IrExpr>,
    pub target: Option<String>,
    pub string_source: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IrLoop {
    Range {
        var: String,
        from: IrExpr,
        to: IrExpr,
        acc: String,
        ty: String,
        item: IrExpr,
    },
    Array {
        index: String,
        param: String,
        acc: String,
        ty: String,
        extra: Vec<IrExpr>,
        bound: Option<String>,
    },
    Fold(Box<CollectionLoop>),
    Scan(Box<CollectionLoop>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IrStmt {
    Let {
        name: String,
        ty: String,
        expr: IrExpr,
    },
    Var {
        name: String,
        ty: String,
        expr: IrExpr,
    },
    Assign {
        name: String,
        expr: IrExpr,
    },
    Guard {
        cond: IrExpr,
        ret: IrExpr,
    },
    If {
        cond: IrExpr,
        body: Vec<Self>,
    },
    While {
        cond: IrExpr,
        body: Vec<Self>,
    },
    Loop(IrLoop),
    Return(IrExpr),
    ForEach {
        var: String,
        iter: IrExpr,
        body: Vec<Self>,
    },
    Expr(IrExpr),
    IndexAssign {
        name: String,
        index: IrExpr,
        expr: IrExpr,
    },
    WhileLen {
        index: String,
        source: String,
        string_source: bool,
        body: Vec<Self>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IrFunction {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub return_type: String,
    pub stmts: Vec<IrStmt>,
}

fn reads_stmt(stmt: &IrStmt, out: &mut Vec<String>) {
    match stmt {
        IrStmt::Let { expr, .. } | IrStmt::Var { expr, .. } | IrStmt::Return(expr) => {
            expr.reads(out);
        }
        IrStmt::Assign { expr, .. } | IrStmt::Expr(expr) => expr.reads(out),
        IrStmt::IndexAssign { name, index, expr } => {
            out.push(name.clone());
            index.reads(out);
            expr.reads(out);
        }
        IrStmt::Guard { cond, ret } => {
            cond.reads(out);
            ret.reads(out);
        }
        IrStmt::If { cond, body } | IrStmt::While { cond, body } => {
            cond.reads(out);
            for item in body {
                reads_stmt(item, out);
            }
        }
        IrStmt::ForEach { iter, body, .. } => {
            iter.reads(out);
            for item in body {
                reads_stmt(item, out);
            }
        }
        IrStmt::Loop(IrLoop::Range { from, to, item, .. }) => {
            from.reads(out);
            to.reads(out);
            item.reads(out);
        }
        IrStmt::Loop(IrLoop::Array { param, extra, .. }) => {
            out.push(param.clone());
            for item in extra {
                item.reads(out);
            }
        }
        IrStmt::Loop(IrLoop::Fold(spec) | IrLoop::Scan(spec)) => {
            out.push(spec.source.clone());
            if let Some(target) = &spec.target {
                out.push(target.clone());
            }
            spec.init.reads(out);
            spec.body.reads(out);
            if let Some(filter) = &spec.filter {
                filter.reads(out);
            }
        }
        IrStmt::WhileLen { source, body, .. } => {
            out.push(source.clone());
            for item in body {
                reads_stmt(item, out);
            }
        }
    }
}

impl IrStmt {
    pub fn reads(&self) -> Vec<String> {
        let mut out = Vec::new();
        reads_stmt(self, &mut out);
        out.sort();
        out.dedup();
        out
    }
}

impl IrExpr {
    pub fn reads(&self, out: &mut Vec<String>) {
        match self {
            Self::Int(_) | Self::Bool(_) => {}
            Self::Var(name) => out.push(name.clone()),
            Self::Unary(_, inner) | Self::Field(inner, _) | Self::Cast(inner, _) => {
                inner.reads(out);
            }
            Self::Index(base, index) => {
                base.reads(out);
                index.reads(out);
            }
            Self::Method(base, _, args) => {
                base.reads(out);
                for arg in args {
                    arg.reads(out);
                }
            }
            Self::Binary(_, left, right) => {
                left.reads(out);
                right.reads(out);
            }
            Self::Call(_, args) => {
                for arg in args {
                    arg.reads(out);
                }
            }
            Self::Cond(cond, then_expr, else_expr) => {
                cond.reads(out);
                then_expr.reads(out);
                else_expr.reads(out);
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FlowBlock {
    pub label: String,
    pub stmts: Vec<IrStmt>,
    pub successors: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FlowIr {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub return_type: String,
    pub consts: Vec<(String, i64)>,
    pub globals: Vec<(String, String, i64)>,
    pub helpers: Vec<IrFunction>,
    pub blocks: Vec<FlowBlock>,
    pub dataflow: Vec<(String, String)>,
    pub explicit_rules: usize,
    pub looped: bool,
}

impl FlowIr {
    pub fn empty() -> Self {
        Self {
            name: String::new(),
            params: Vec::new(),
            return_type: String::new(),
            consts: Vec::new(),
            globals: Vec::new(),
            helpers: Vec::new(),
            blocks: Vec::new(),
            dataflow: Vec::new(),
            explicit_rules: 0,
            looped: false,
        }
    }

    pub fn has_program(&self) -> bool {
        self.explicit_rules > 0 || (self.looped && !self.blocks.is_empty())
    }

    pub fn is_complex(&self) -> bool {
        self.explicit_rules > 0
            || self.params.iter().any(|(_, ty)| {
                let trimmed = ty.trim();
                trimmed.starts_with('*')
                    || trimmed.starts_with('&')
                    || trimmed.starts_with('[')
                    || trimmed.starts_with("Vec")
                    || trimmed.contains("struct")
                    || trimmed.contains("enum")
                    || trimmed == "Global"
            })
    }

    pub fn complexity_hint(&self) -> &'static str {
        if self.params.iter().any(|(_, ty)| ty.trim().starts_with('*')) {
            "O(1)-ownership"
        } else if self.looped {
            "O(N)"
        } else {
            "O(1)"
        }
    }

    pub fn summary(&self) -> String {
        let stmts: usize = self.blocks.iter().map(|block| block.stmts.len()).sum();
        let edges: Vec<String> = self
            .dataflow
            .iter()
            .map(|(from, to)| format!("{from}->{to}"))
            .collect();
        format!(
            "blocks={} stmts={} edges={} complexity={}",
            self.blocks.len(),
            stmts,
            edges.join(","),
            self.complexity_hint()
        )
    }
}

pub fn needs_neural(plan: &TaskPlan) -> bool {
    plan.ir.is_complex()
        || plan.intent == crate::neuro_agent_plan::TaskIntent::Generic
        || (plan.requires.require_loop && plan.array_param().is_some())
}
