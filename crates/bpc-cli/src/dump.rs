use bpc_mir::MirProgram;
use std::fmt::Write;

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
