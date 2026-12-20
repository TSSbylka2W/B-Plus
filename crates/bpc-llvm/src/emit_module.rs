use crate::context::Module;
use crate::emit_fn::emit_function;
use crate::error::LlvmError;
use crate::support::VOID;
use bpc_mir::{MirFunction, MirProgram};

pub fn emit(program: &MirProgram, triple: &str) -> Result<String, LlvmError> {
    let mut module = Module::new(program);
    let mut functions = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        functions.push(emit_function(&mut module, program, function)?);
    }
    let main = emit_main(&module, program)?;
    let mut runtime = Vec::new();
    let needed = module.runtime_needed.clone();
    for kind in needed {
        runtime.push(crate::runtime::define(kind, &mut module)?);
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
    output.push("attributes #0 = { nounwind willreturn }".to_owned());
    output.push("attributes #1 = { nounwind willreturn optnone noinline }".to_owned());
    for meta in &module.meta {
        output.push(meta.clone());
    }
    output.push(String::new());
    Ok(output.join("\n"))
}

fn emit_main(module: &Module, program: &MirProgram) -> Result<String, LlvmError> {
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
    let mut lines = vec!["define i32 @main() {".to_owned(), "entry:".to_owned()];
    if signature.ret == VOID {
        lines.push(format!("  call void {name}()"));
    } else {
        lines.push(format!("  %result = call {} {name}()", signature.ret));
    }
    lines.push("  ret i32 0".to_owned());
    lines.push("}".to_owned());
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
