use bpc_bir::BirProgram;
use bpc_hir::{HirFunctionKind, HirProgram};
use bpc_mir::MirProgram;
use std::fmt::Write;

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

pub fn program(program: &MirProgram) -> String {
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
            .map(|param| format!("v{}", param.index()))
            .collect();
        let _ = writeln!(out, "  params: {}", params.join(", "));
        let regs: Vec<String> = function
            .vregs
            .iter()
            .enumerate()
            .map(|(index, info)| format!("v{index}: {:?}", info.ty))
            .collect();
        let _ = writeln!(out, "  vregs: {}", regs.join(", "));
        let _ = writeln!(out, "  slots: {}", function.slots.len());
        for (index, block) in function.blocks.iter().enumerate() {
            let _ = writeln!(out, "  block b{index}:");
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
