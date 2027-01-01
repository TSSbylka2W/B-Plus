use crate::context::Module;
use crate::emit_fn::emit_function;
use crate::error::LlvmError;
use crate::release_runtime::RELEASE_RUNTIME;
use crate::support::VOID;
use bpc_hir::FunctionId;
use bpc_mir::{MirFunction, MirInstr, MirProgram};
use std::collections::HashSet;

pub fn emit(program: &MirProgram, triple: &str, release: bool) -> Result<String, LlvmError> {
    let mut module = Module::new(program, triple);
    let reachable = reachable_functions(program);
    let profile_meta = if crate::context::profile_instrument() {
        crate::profile_emit::prepare(&mut module, program, &reachable)
    } else {
        Vec::new()
    };
    let mut functions = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        if !reachable.contains(&function.id) {
            continue;
        }
        functions.push(emit_function(&mut module, program, function)?);
    }
    let windows_release = release && triple.contains("windows");
    let mut runtime = Vec::new();
    let mut index = 0_usize;
    while index < module.runtime_needed.len() {
        let kind = module.runtime_needed[index];
        index += 1;
        let text = crate::runtime::define(kind, &mut module)?;
        let text = if module.runtime_is_fast(kind) {
            text
        } else {
            text.replacen("define fastcc ", "define ", 1)
        };
        runtime.push(text);
    }
    let mut main = emit_main(&mut module, program, windows_release)?;
    if windows_release {
        main.push_str("\n\n");
        main.push_str(RELEASE_RUNTIME);
    }
    let mut output = Vec::new();
    output.push("; ModuleID = 'bpc'".to_owned());
    output.push("source_filename = \"bpc\"".to_owned());
    output.push(format!("target triple = \"{triple}\""));
    output.push(String::new());
    output.extend(module.global_defs.iter().cloned());
    if !module.global_defs.is_empty() {
        output.push(String::new());
    }
    output.extend(module.string_defs.iter().cloned());
    if !module.string_defs.is_empty() {
        output.push(String::new());
    }
    let profile_extras = crate::profile_emit::extras(&module, &profile_meta);
    if !profile_extras.is_empty() {
        output.push(profile_extras);
        output.push(String::new());
    }
    let mut externs = module.externs.clone();
    externs.sort_by(|left, right| left.0.cmp(&right.0));
    for (_, declaration) in &externs {
        output.push(declaration.clone());
    }
    if !externs.is_empty() {
        output.push(String::new());
    }
    for function in functions {
        output.push(function);
        output.push(String::new());
    }
    for definition in runtime {
        output.push(definition);
        output.push(String::new());
    }
    output.push(main);
    output.push(String::new());
    output.push(
        "attributes #0 = { nounwind willreturn \"target-features\"=\"+avx2,+bmi2,+popcnt,+aes\" }"
            .to_owned(),
    );
    output.push(
        "attributes #1 = { nounwind willreturn optnone noinline \"target-features\"=\"+avx2,+bmi2,+popcnt,+aes\" }"
            .to_owned(),
    );
    output.push("attributes #2 = { \"target-features\"=\"+avx2,+bmi2,+popcnt,+aes\" }".to_owned());
    output.push(
        "attributes #3 = { alwaysinline \"target-features\"=\"+avx2,+bmi2,+popcnt,+aes\" }"
            .to_owned(),
    );
    for meta in &module.meta {
        output.push(meta.clone());
    }
    output.push(String::new());
    Ok(output.join("\n"))
}

fn reachable_functions(program: &MirProgram) -> HashSet<FunctionId> {
    let Some(entry) = find_entry(program) else {
        return HashSet::new();
    };
    let ids: HashSet<FunctionId> = program
        .functions
        .iter()
        .map(|function| function.id)
        .collect();
    let mut reachable = HashSet::new();
    let mut stack = vec![entry.id];
    while let Some(id) = stack.pop() {
        if !reachable.insert(id) {
            continue;
        }
        let Some(function) = program.functions.iter().find(|function| function.id == id) else {
            continue;
        };
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::FuncAddr { function, .. } = instr
                    && ids.contains(function)
                    && !reachable.contains(function)
                {
                    stack.push(*function);
                }
            }
        }
    }
    reachable
}

fn emit_main(
    module: &mut Module,
    program: &MirProgram,
    windows_release: bool,
) -> Result<String, LlvmError> {
    let entry = find_entry(program)
        .ok_or_else(|| LlvmError::new("LLVM backend found no `main` entry point"))?;
    let signature = module
        .signature(entry.id)
        .cloned()
        .ok_or_else(|| LlvmError::new("missing entry signature"))?;
    if !entry.params.is_empty() || signature.sret || !signature.params.is_empty() {
        return Err(LlvmError::new(
            "LLVM backend requires an entry point without parameters or aggregate result",
        ));
    }
    let name = crate::context::function_name(entry.id);
    let cc = if module.is_fast(entry.id) {
        "fastcc "
    } else {
        ""
    };
    let mut lines = vec!["define i32 @main() #0 {".to_owned(), "entry:".to_owned()];
    if signature.ret == VOID {
        lines.push(format!("  call {cc}void {name}()"));
    } else {
        lines.push(format!("  %result = call {cc}{} {name}()", signature.ret));
    }
    if module.profile_enabled {
        lines.push("  call void @bpc_pgo_flush()".to_owned());
    }
    lines.push("  ret i32 0".to_owned());
    lines.push("}".to_owned());
    if windows_release {
        module.require_extern("ExitProcess", "declare void @ExitProcess(i32) noreturn");
        lines.push(String::new());
        lines.push("define void @_start() #0 {".to_owned());
        lines.push("entry:".to_owned());
        lines.push("  %status = call i32 @main()".to_owned());
        lines.push("  call void @ExitProcess(i32 %status)".to_owned());
        lines.push("  unreachable".to_owned());
        lines.push("}".to_owned());
    }
    Ok(lines.join("\n"))
}

fn find_entry(program: &MirProgram) -> Option<&MirFunction> {
    program
        .functions
        .iter()
        .find(|function| function.name == "__bpc_main")
        .or_else(|| {
            program
                .functions
                .iter()
                .find(|function| function.name == "main")
        })
}
