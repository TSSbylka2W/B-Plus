use bpc_bir::BirProgram;
use bpc_hir::{HirFunctionKind, HirProgram};
use bpc_mir::{MirDebugMap, MirProgram, MirTerminator};
use bpc_source::LineIndex;
use std::fmt::Write as _;

pub fn hir(program: &HirProgram) -> String {
    let mut out = String::new();
    for global in &program.globals {
        let suffix = if global.mutable { " mut" } else { "" };
        let _ = writeln!(
            out,
            "global g{} {}: {:?}{}",
            global.id.index(),
            global.name,
            global.ty,
            suffix
        );
    }
    for function in &program.functions {
        let suffix = match function.kind {
            HirFunctionKind::Builtin(kind) => format!(" builtin {}", kind.name()),
            HirFunctionKind::User => String::new(),
        };
        let _ = writeln!(
            out,
            "fn f{} {} -> {:?}{}",
            function.id.index(),
            function.name,
            function.return_type,
            suffix
        );
        let params: Vec<String> = function
            .params
            .iter()
            .map(|param| format!("l{}", param.index()))
            .collect();
        let _ = writeln!(out, "  params: {}", params.join(", "));
        for local in &function.locals {
            let suffix = if local.mutable { " mut" } else { "" };
            let _ = writeln!(
                out,
                "  local l{} {}: {:?}{}",
                local.id.index(),
                local.name,
                local.ty,
                suffix
            );
        }
        for statement in &function.body.statements {
            let _ = writeln!(out, "  {:?}", statement.kind);
        }
    }
    out
}

pub fn bir(program: &BirProgram) -> String {
    let mut out = String::new();
    for global in &program.globals {
        let suffix = if global.mutable { " mut" } else { "" };
        let _ = writeln!(
            out,
            "global g{} {}: {:?}{}",
            global.id.index(),
            global.name,
            global.ty,
            suffix
        );
    }
    for function in &program.functions {
        let _ = writeln!(
            out,
            "fn f{} {} -> {:?}",
            function.id.index(),
            function.name,
            function.return_type
        );
        let params: Vec<String> = function
            .params
            .iter()
            .map(|param| format!("r{}", param.index()))
            .collect();
        let _ = writeln!(out, "  params: {}", params.join(", "));
        let regs: Vec<String> = function
            .regs
            .iter()
            .enumerate()
            .map(|(index, reg)| format!("r{index}: {:?}", reg.ty))
            .collect();
        let _ = writeln!(out, "  regs: {}", regs.join(", "));
        for (index, block) in function.blocks.iter().enumerate() {
            let marker = if index == function.entry.index() {
                " entry"
            } else {
                ""
            };
            let _ = writeln!(out, "  block b{index}{marker}:");
            for instr in &block.instrs {
                let _ = writeln!(out, "    {instr:?}");
            }
            if let Some(terminator) = &block.terminator {
                let _ = writeln!(out, "    {terminator:?}");
            }
        }
    }
    out
}

pub fn mir_lines(
    program: &MirProgram,
    map: &MirDebugMap,
    index: &LineIndex,
) -> Vec<(u32, String)> {
    let mut lines = Vec::new();
    for global in &program.globals {
        let suffix = if global.mutable { " mut" } else { "" };
        lines.push((
            0,
            format!(
                "global g{} {}: {:?}{}",
                global.id.index(),
                global.name,
                global.ty,
                suffix
            ),
        ));
    }
    for function in &program.functions {
        lines.push((
            0,
            format!(
                "fn f{} {} -> {:?}",
                function.id.index(),
                function.name,
                function.return_type
            ),
        ));
        let params: Vec<String> = function
            .params
            .iter()
            .map(|param| format!("v{}", param.index()))
            .collect();
        lines.push((0, format!("  params: {}", params.join(", "))));
        let regs: Vec<String> = function
            .vregs
            .iter()
            .enumerate()
            .map(|(index, info)| format!("v{index}: {:?}", info.ty))
            .collect();
        lines.push((0, format!("  vregs: {}", regs.join(", "))));
        lines.push((0, format!("  slots: {}", function.slots.len())));
        for (block_index, block) in function.blocks.iter().enumerate() {
            lines.push((0, format!("  block b{block_index}:")));
            for (instr_index, instr) in block.instrs.iter().enumerate() {
                let span = map.span_at(function.id, block_index, instr_index);
                let line = if span.is_empty() {
                    0
                } else {
                    index.position(span.start()).line()
                };
                lines.push((line, format!("    {instr:?}")));
            }
            if let Some(terminator) = &block.terminator {
                lines.push((0, format!("    {terminator:?}")));
            }
        }
    }
    lines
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
            let successors = block.terminator.as_ref().map_or_else(
                || "none".to_owned(),
                |terminator| match terminator {
                    MirTerminator::Goto(target) => format!("b{}", target.index()),
                    MirTerminator::Branch {
                        then_block,
                        else_block,
                        ..
                    } => format!("b{} b{}", then_block.index(), else_block.index()),
                    MirTerminator::Return(_) => "return".to_owned(),
                    MirTerminator::Unreachable => "unreachable".to_owned(),
                },
            );
            let _ = writeln!(
                out,
                "  b{index}{marker} ({} instrs) -> {successors}",
                block.instrs.len()
            );
        }
    }
    out
}
