use crate::ir::{MirFunction, MirProgram, MirTerminator};
use crate::opt_dom::Dominators;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CfgIssue {
    EmptyFunction {
        function: String,
    },
    MissingEntry {
        function: String,
        entry: usize,
    },
    MissingTerminator {
        function: String,
        block: usize,
    },
    DanglingEdge {
        function: String,
        block: usize,
        target: usize,
    },
    UnreachableBlock {
        function: String,
        block: usize,
    },
    NoExitPath {
        function: String,
        block: usize,
    },
    LostReturn {
        function: String,
    },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CfgSummary {
    pub blocks: usize,
    pub reachable: usize,
    pub edges: usize,
    pub loops: usize,
    pub exits: usize,
    pub returns: usize,
    pub issues: Vec<CfgIssue>,
}

fn successors(function: &MirFunction, block: usize) -> Vec<usize> {
    let Some(item) = function.blocks.get(block) else {
        return Vec::new();
    };
    match item.terminator.as_ref() {
        Some(MirTerminator::Goto(target)) => vec![target.index()],
        Some(MirTerminator::Branch {
            then_block,
            else_block,
            ..
        }) => vec![then_block.index(), else_block.index()],
        _ => Vec::new(),
    }
}

fn walk(function: &MirFunction, start: usize) -> Vec<bool> {
    let blocks = function.blocks.len();
    let mut seen = vec![false; blocks];
    if start >= blocks {
        return seen;
    }
    let mut stack = vec![start];
    while let Some(block) = stack.pop() {
        if let Some(flag) = seen.get_mut(block) {
            if *flag {
                continue;
            }
            *flag = true;
            stack.extend(successors(function, block));
        }
    }
    seen
}

fn reverse_reachable(function: &MirFunction) -> Vec<bool> {
    let blocks = function.blocks.len();
    let mut preds = vec![Vec::new(); blocks];
    for block in 0..blocks {
        for target in successors(function, block) {
            if let Some(row) = preds.get_mut(target) {
                row.push(block);
            }
        }
    }
    let mut seen = vec![false; blocks];
    let mut stack = Vec::new();
    for (block, item) in function.blocks.iter().enumerate() {
        if matches!(
            item.terminator,
            Some(MirTerminator::Return(_) | MirTerminator::Unreachable)
        ) {
            stack.push(block);
        }
    }
    while let Some(block) = stack.pop() {
        if let Some(flag) = seen.get_mut(block) {
            if *flag {
                continue;
            }
            *flag = true;
            if let Some(row) = preds.get(block) {
                stack.extend(row.iter().copied());
            }
        }
    }
    seen
}

pub fn summarize_cfg(function: &MirFunction) -> CfgSummary {
    let mut summary = CfgSummary {
        blocks: function.blocks.len(),
        ..CfgSummary::default()
    };
    if function.blocks.is_empty() {
        summary.issues.push(CfgIssue::EmptyFunction {
            function: function.name.clone(),
        });
        return summary;
    }
    let entry = function.entry.index();
    if entry >= function.blocks.len() {
        summary.issues.push(CfgIssue::MissingEntry {
            function: function.name.clone(),
            entry,
        });
        return summary;
    }
    for (block, item) in function.blocks.iter().enumerate() {
        let Some(terminator) = item.terminator.as_ref() else {
            summary.issues.push(CfgIssue::MissingTerminator {
                function: function.name.clone(),
                block,
            });
            continue;
        };
        let targets = match terminator {
            MirTerminator::Goto(target) => vec![target.index()],
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![then_block.index(), else_block.index()],
            MirTerminator::Return(_) => {
                summary.exits += 1;
                summary.returns += 1;
                Vec::new()
            }
            MirTerminator::Unreachable => {
                summary.exits += 1;
                Vec::new()
            }
        };
        for target in targets {
            summary.edges += 1;
            if target >= function.blocks.len() {
                summary.issues.push(CfgIssue::DanglingEdge {
                    function: function.name.clone(),
                    block,
                    target,
                });
            }
        }
    }
    let forward = walk(function, entry);
    summary.reachable = forward.iter().filter(|flag| **flag).count();
    let exits = reverse_reachable(function);
    for block in 0..function.blocks.len() {
        if forward.get(block).copied().unwrap_or(false) {
            if !exits.get(block).copied().unwrap_or(false) {
                summary.issues.push(CfgIssue::NoExitPath {
                    function: function.name.clone(),
                    block,
                });
            }
        } else if function.blocks[block].terminator.is_some() {
            summary.issues.push(CfgIssue::UnreachableBlock {
                function: function.name.clone(),
                block,
            });
        }
    }
    let dominators = Dominators::compute(function);
    for block in 0..function.blocks.len() {
        for target in successors(function, block) {
            if target < function.blocks.len() && dominators.dominates(target, block) {
                summary.loops += 1;
            }
        }
    }
    summary
}

pub fn audit_cfg_program(program: &MirProgram) -> Vec<CfgIssue> {
    let mut issues = Vec::new();
    for function in &program.functions {
        issues.extend(summarize_cfg(function).issues);
    }
    issues
}

pub fn check_cfg_preservation(before: &MirFunction, after: &MirFunction) -> Vec<CfgIssue> {
    let source = summarize_cfg(before);
    let target = summarize_cfg(after);
    let mut issues = Vec::new();
    if source.returns > 0 && target.returns == 0 {
        issues.push(CfgIssue::LostReturn {
            function: after.name.clone(),
        });
    }
    if source.reachable > 0 && target.reachable == 0 {
        issues.push(CfgIssue::LostReturn {
            function: after.name.clone(),
        });
    }
    issues.extend(
        target
            .issues
            .into_iter()
            .filter(|issue| !matches!(issue, CfgIssue::UnreachableBlock { .. })),
    );
    issues
}
