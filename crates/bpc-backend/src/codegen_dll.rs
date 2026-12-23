use crate::abi;
use crate::codegen_pe::{label_offset, patch, rva};
use crate::emit::Emitter;
use crate::error::BackendError;
use crate::event;
use crate::exports;
use crate::imports::{self, Imports};
use crate::layout::Layout;
use crate::pe::{self, Import};
use crate::runtime;
use crate::win_runtime;
use crate::x64::{Assembler, Reg};
use bpc_mir::MirProgram;
use std::collections::BTreeSet;

pub fn compile_dll(
    program: &MirProgram,
    exports: &[String],
    module: &str,
) -> Result<Vec<u8>, BackendError> {
    let mut asm = Assembler::new();
    let mut layout = Layout::new(program, &mut asm);
    let imports = Imports::new(&mut asm);
    let helper = asm.label();
    emit_dll_main(&mut asm, &layout);
    for function in &program.functions {
        let label = layout
            .code_label(function.id)
            .ok_or_else(|| BackendError::new("missing function label"))?;
        asm.bind(label);
        let mut emitter = Emitter::new(
            &mut asm,
            &mut layout,
            function,
            abi::WIN64,
            &program.builtins,
        )?;
        emitter.emit()?;
    }
    for (id, kind) in &program.builtins {
        let label = layout
            .builtin_label(*id)
            .ok_or_else(|| BackendError::new("missing builtin label"))?;
        asm.bind(label);
        win_runtime::emit(&mut asm, *kind, helper, &mut layout, &imports);
    }
    win_runtime::emit_helper(&mut asm, &imports, helper);
    win_runtime::emit_alloc(&mut asm, &imports, layout.alloc());
    win_runtime::emit_read_byte(&mut asm, &imports, layout.read_byte());
    let abort_message = layout.string_label(&mut asm, runtime::BOUNDS_MESSAGE);
    let abort_len = u64::try_from(runtime::BOUNDS_MESSAGE.len()).unwrap_or(0);
    win_runtime::emit_abort(&mut asm, &imports, layout.abort(), abort_message, abort_len);
    let arith_message = layout.string_label(&mut asm, runtime::ARITH_MESSAGE);
    let arith_len = u64::try_from(runtime::ARITH_MESSAGE.len()).unwrap_or(0);
    win_runtime::emit_abort(&mut asm, &imports, layout.arith(), arith_message, arith_len);
    event::emit(
        &mut asm,
        layout.read_event(),
        layout.read_line(),
        layout.read_byte(),
        layout.line_buffer(),
        Reg::Rcx,
    );
    layout.bind_data(&mut asm, program);
    let entries = export_entries(program, &layout, exports)?;
    let (export_label, export_size) = exports::emit(&mut asm, &entries, module);
    let padding = 0_usize.wrapping_sub(asm.len()) & 7;
    asm.data(&vec![0; padding]);
    imports.emit(&mut asm, imports::uses_network(program));
    let start = layout.start();
    let mut code = asm.finish();
    patch(&mut code)?;
    let entry = label_offset(&code, start)?;
    let descriptor = label_offset(&code, imports.descriptor)?;
    let iat = label_offset(&code, imports.get_std_handle)?;
    let import = Import {
        rva: rva(descriptor)?,
        size: imports::DESCRIPTOR_SIZE,
    };
    let table = Import {
        rva: rva(iat)?,
        size: imports::IAT_SIZE,
    };
    let export_label = label_offset(&code, export_label)?;
    let export = Import {
        rva: rva(export_label)?,
        size: export_size,
    };
    pe::dll_image(&code.bytes, entry, import, table, export)
        .ok_or_else(|| BackendError::new("image layout overflow"))
}

fn emit_dll_main(asm: &mut Assembler, layout: &Layout) {
    asm.bind(layout.start());
    crate::cpu_features::emit_detect(asm, layout.cpu_features());
    asm.mov_imm64(Reg::Rax, 1);
    asm.ret();
}

fn export_entries(
    program: &MirProgram,
    layout: &Layout,
    names: &[String],
) -> Result<Vec<(String, usize)>, BackendError> {
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for name in names {
        if !seen.insert(name.as_str()) {
            continue;
        }
        let function = program
            .functions
            .iter()
            .find(|function| function.name == *name)
            .ok_or_else(|| BackendError::new(format!("cannot export unknown function `{name}`")))?;
        let label = layout
            .code_label(function.id)
            .ok_or_else(|| BackendError::new("missing exported function label"))?;
        entries.push((name.clone(), label));
    }
    Ok(entries)
}
