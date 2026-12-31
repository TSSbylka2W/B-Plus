use crate::neuro_agent_ir::{FlowBlock, IrLoop, IrStmt};

pub fn dataflow_edges(consts: &[(String, i64)], blocks: &[FlowBlock]) -> Vec<(String, String)> {
    let mut producers: Vec<String> = consts.iter().map(|(name, _)| name.clone()).collect();
    let mut edges = Vec::new();
    for block in blocks {
        for (index, stmt) in block.stmts.iter().enumerate() {
            let consumer = match stmt {
                IrStmt::Let { name, .. }
                | IrStmt::Var { name, .. }
                | IrStmt::Assign { name, .. }
                | IrStmt::IndexAssign { name, .. }
                | IrStmt::WhileLen { source: name, .. } => name.clone(),
                IrStmt::Guard { .. } => format!("{}:guard{}", block.label, index),
                IrStmt::If { .. } => format!("{}:if{}", block.label, index),
                IrStmt::While { .. } => format!("{}:while{}", block.label, index),
                IrStmt::Loop(IrLoop::Range { acc, .. } | IrLoop::Array { acc, .. }) => acc.clone(),
                IrStmt::Loop(IrLoop::Fold(spec) | IrLoop::Scan(spec)) => spec.acc.clone(),
                IrStmt::Return(_) => "return".to_owned(),
                IrStmt::ForEach { .. } => format!("{}:for{}", block.label, index),
                IrStmt::Expr(_) => format!("{}:expr{}", block.label, index),
            };
            for read in stmt.reads() {
                if producers.contains(&read) {
                    edges.push((read, consumer.clone()));
                }
            }
            if let IrStmt::Let { name, .. } | IrStmt::Var { name, .. } = stmt
                && !producers.iter().any(|item| item == name)
            {
                producers.push(name.clone());
            }
            if let IrStmt::Loop(
                IrLoop::Range { acc, .. } | IrLoop::Array { acc, .. },
            ) = stmt
                && !producers.iter().any(|item| item == acc)
            {
                producers.push(acc.clone());
            }
            if let IrStmt::Loop(IrLoop::Fold(spec) | IrLoop::Scan(spec)) = stmt
                && !producers.iter().any(|item| item == &spec.acc)
            {
                producers.push(spec.acc.clone());
            }
        }
    }
    edges.sort();
    edges.dedup();
    edges
}
