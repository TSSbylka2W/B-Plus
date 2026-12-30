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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IrStmt {
    Let { name: String, ty: String, expr: IrExpr },
    Guard { cond: IrExpr, ret: IrExpr },
    Loop(IrLoop),
    Return(IrExpr),
}

impl IrStmt {
    pub fn reads(&self) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            Self::Let { expr, .. } | Self::Return(expr) => expr.reads(&mut out),
            Self::Guard { cond, ret } => {
                cond.reads(&mut out);
                ret.reads(&mut out);
            }
            Self::Loop(IrLoop::Range { from, to, item, .. }) => {
                from.reads(&mut out);
                to.reads(&mut out);
                item.reads(&mut out);
            }
            Self::Loop(IrLoop::Array { param, extra, .. }) => {
                out.push(param.clone());
                for item in extra {
                    item.reads(&mut out);
                }
            }
        }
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
            Self::Unary(_, inner) | Self::Field(inner, _) => inner.reads(out),
            Self::Binary(_, left, right) => {
                left.reads(out);
                right.reads(out);
            }
            Self::Call(_, args) => {
                for arg in args {
                    arg.reads(out);
                }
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

pub fn dataflow_edges(consts: &[(String, i64)], blocks: &[FlowBlock]) -> Vec<(String, String)> {
    let mut producers: Vec<String> = consts.iter().map(|(name, _)| name.clone()).collect();
    let mut edges = Vec::new();
    for block in blocks {
        for (index, stmt) in block.stmts.iter().enumerate() {
            let consumer = match stmt {
                IrStmt::Let { name, .. } => name.clone(),
                IrStmt::Guard { .. } => format!("{}:guard{}", block.label, index),
                IrStmt::Loop(IrLoop::Range { acc, .. } | IrLoop::Array { acc, .. }) => acc.clone(),
                IrStmt::Return(_) => "return".to_owned(),
            };
            for read in stmt.reads() {
                if producers.contains(&read) {
                    edges.push((read, consumer.clone()));
                }
            }
            if let IrStmt::Let { name, .. } = stmt
                && !producers.iter().any(|item| item == name)
            {
                producers.push(name.clone());
            }
            if let IrStmt::Loop(IrLoop::Range { acc, .. } | IrLoop::Array { acc, .. }) = stmt
                && !producers.iter().any(|item| item == acc)
            {
                producers.push(acc.clone());
            }
        }
    }
    edges.sort();
    edges.dedup();
    edges
}
