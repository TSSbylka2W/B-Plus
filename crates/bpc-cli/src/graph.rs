use bpc_mir::{MirFunction, MirProgram, MirTerminator};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

fn successors(terminator: Option<&MirTerminator>) -> Vec<usize> {
    let mut out = Vec::new();
    match terminator {
        Some(MirTerminator::Goto(target)) => out.push(target.index()),
        Some(MirTerminator::Branch {
            then_block,
            else_block,
            ..
        }) => {
            out.push(then_block.index());
            if else_block.index() != then_block.index() {
                out.push(else_block.index());
            }
        }
        Some(MirTerminator::Return(_) | MirTerminator::Unreachable) | None => {}
    }
    out
}

fn terminator_label(terminator: Option<&MirTerminator>) -> String {
    match terminator {
        Some(MirTerminator::Goto(target)) => format!("goto b{}", target.index()),
        Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) => format!(
            "branch v{} ? b{} : b{}",
            condition.index(),
            then_block.index(),
            else_block.index()
        ),
        Some(MirTerminator::Return(Some(value))) => format!("return v{}", value.index()),
        Some(MirTerminator::Return(None)) => "return".to_owned(),
        Some(MirTerminator::Unreachable) => "unreachable".to_owned(),
        None => "fallthrough".to_owned(),
    }
}

pub fn cfg(program: &MirProgram) -> String {
    let mut out = String::new();
    for function in &program.functions {
        let _ = writeln!(out, "fn f{} {}", function.id.index(), function.name);
        for (index, block) in function.blocks.iter().enumerate() {
            let marker = if index == function.entry.index() {
                " entry"
            } else {
                ""
            };
            let targets: Vec<String> = successors(block.terminator.as_ref())
                .into_iter()
                .map(|target| format!("b{target}"))
                .collect();
            let _ = writeln!(
                out,
                "  b{index}{marker}: {} -> [{}]",
                terminator_label(block.terminator.as_ref()),
                targets.join(", ")
            );
        }
    }
    out
}

fn predecessors(count: usize, succs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); count];
    for (source, targets) in succs.iter().enumerate() {
        for &target in targets {
            if let Some(list) = preds.get_mut(target) {
                list.push(source);
            }
        }
    }
    preds
}

fn dominance(function: &MirFunction) -> Vec<Vec<bool>> {
    let count = function.blocks.len();
    let succs: Vec<Vec<usize>> = function
        .blocks
        .iter()
        .map(|block| successors(block.terminator.as_ref()))
        .collect();
    let preds = predecessors(count, &succs);
    let entry = function.entry.index();
    let mut dom = vec![vec![true; count]; count];
    if let Some(row) = dom.get_mut(entry) {
        for (index, value) in row.iter_mut().enumerate() {
            *value = index == entry;
        }
    }
    loop {
        let mut next_dom = dom.clone();
        for (block, next) in next_dom.iter_mut().enumerate() {
            if block == entry {
                continue;
            }
            let block_preds = preds.get(block).map_or(&[][..], Vec::as_slice);
            for (index, value) in next.iter_mut().enumerate() {
                *value = index == block
                    || (!block_preds.is_empty()
                        && block_preds.iter().all(|&pred| {
                            dom.get(pred)
                                .and_then(|row| row.get(index))
                                .copied()
                                .unwrap_or(false)
                        }));
            }
        }
        if next_dom == dom {
            break;
        }
        dom = next_dom;
    }
    dom
}

fn idom(dom: &[Vec<bool>], block: usize) -> Option<usize> {
    let strict: Vec<usize> = (0..dom.len())
        .filter(|&candidate| {
            candidate != block
                && dom
                    .get(block)
                    .and_then(|row| row.get(candidate))
                    .copied()
                    .unwrap_or(false)
        })
        .collect();
    strict.iter().copied().find(|&candidate| {
        strict.iter().all(|&other| {
            other == candidate
                || dom
                    .get(candidate)
                    .and_then(|row| row.get(other))
                    .copied()
                    .unwrap_or(false)
        })
    })
}

fn write_tree(out: &mut String, children: &[Vec<usize>], node: usize, depth: usize) {
    let _ = writeln!(out, "{:indent$}b{node}", "", indent = depth * 2);
    if let Some(kids) = children.get(node) {
        for &kid in kids {
            write_tree(out, children, kid, depth + 1);
        }
    }
}

pub fn dom(program: &MirProgram) -> String {
    let mut out = String::new();
    for function in &program.functions {
        let dom = dominance(function);
        let count = function.blocks.len();
        let entry = function.entry.index();
        let _ = writeln!(out, "fn f{} {}", function.id.index(), function.name);
        for (index, row) in dom.iter().enumerate() {
            let names: Vec<String> = row
                .iter()
                .enumerate()
                .filter(|&(_, &inside)| inside)
                .map(|(block, _)| format!("b{block}"))
                .collect();
            let _ = writeln!(out, "  dom b{index}: {{{}}}", names.join(", "));
        }
        let mut children = vec![Vec::new(); count];
        let mut roots = Vec::new();
        for index in 0..count {
            if index == entry {
                roots.push(index);
                continue;
            }
            match idom(&dom, index) {
                Some(parent) => {
                    if let Some(list) = children.get_mut(parent) {
                        list.push(index);
                    }
                }
                None => roots.push(index),
            }
        }
        let _ = writeln!(out, "  dom tree:");
        for root in roots {
            write_tree(&mut out, &children, root, 2);
        }
    }
    out
}

fn collect_loop(node: usize, header: usize, preds: &[Vec<usize>], body: &mut BTreeSet<usize>) {
    if node == header || !body.insert(node) {
        return;
    }
    if let Some(list) = preds.get(node) {
        for &pred in list {
            collect_loop(pred, header, preds, body);
        }
    }
}

pub fn loops(program: &MirProgram) -> String {
    let mut out = String::new();
    for function in &program.functions {
        let dom = dominance(function);
        let count = function.blocks.len();
        let succs: Vec<Vec<usize>> = function
            .blocks
            .iter()
            .map(|block| successors(block.terminator.as_ref()))
            .collect();
        let preds = predecessors(count, &succs);
        let mut found: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (source, targets) in succs.iter().enumerate() {
            for &header in targets {
                let back = dom
                    .get(source)
                    .and_then(|row| row.get(header))
                    .copied()
                    .unwrap_or(false);
                if !back {
                    continue;
                }
                let body = found.entry(header).or_default();
                body.insert(header);
                collect_loop(source, header, &preds, body);
            }
        }
        let _ = writeln!(out, "fn f{} {}", function.id.index(), function.name);
        if found.is_empty() {
            let _ = writeln!(out, "  (no loops)");
        }
        for (header, body) in &found {
            let members: Vec<String> = body.iter().map(|block| format!("b{block}")).collect();
            let _ = writeln!(out, "  loop header b{header}: {{{}}}", members.join(", "));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{cfg, dom, loops};
    use crate::pipeline::lower_source;

    fn mir() -> bpc_mir::MirProgram {
        let source = "fn main() {\n print_i64(sum(3))\n}\nfn sum(n: i64) -> i64 {\n var total: i64 = 0\n for i in 0..n { total = total + i * i }\n if total > 0 { print_i64(total) } else { print(\"zero\") }\n return total\n}";
        match lower_source(source, "test.bplus") {
            Ok(program) => program,
            Err(diagnostics) => panic!("lowering failed: {diagnostics:?}"),
        }
    }

    #[test]
    fn prints_cfg_and_dominators() {
        let program = mir();
        let text = cfg(&program);
        assert!(text.contains("entry:"), "{text}");
        assert!(text.contains("-> [b"), "{text}");
        let dom_text = dom(&program);
        assert!(dom_text.contains("dom b0: {b0}"), "{dom_text}");
        assert!(dom_text.contains("dom tree:"), "{dom_text}");
        let loop_text = loops(&program);
        assert!(loop_text.contains("loop header"), "{loop_text}");
    }

    #[test]
    fn handles_loop_free_programs() {
        let program = match lower_source("fn main() { print_i64(1) }", "test.bplus") {
            Ok(program) => program,
            Err(diagnostics) => panic!("lowering failed: {diagnostics:?}"),
        };
        assert!(loops(&program).contains("(no loops)"));
    }
}
