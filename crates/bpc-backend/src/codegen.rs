use crate::elf;
use crate::emit::Emitter;
use crate::error::BackendError;
use crate::event;
use crate::layout::Layout;
use crate::runtime;
use crate::x64::{Assembler, Code, Reg};
use bpc_mir::MirProgram;

pub fn compile_elf(program: &MirProgram) -> Result<Vec<u8>, BackendError> {
    let mut asm = Assembler::new();
    let mut layout = Layout::new(program, &mut asm);
    emit_start(&mut asm, &layout, program)?;
    for function in &program.functions {
        let label = layout
            .code_label(function.id)
            .ok_or_else(|| BackendError::new("missing function label"))?;
        asm.bind(label);
        let mut emitter = Emitter::new(
            &mut asm,
            &mut layout,
            function,
            crate::abi::SYSV,
            &program.builtins,
        )?;
        emitter.emit()?;
    }
    for (id, kind) in &program.builtins {
        let label = layout
            .builtin_label(*id)
            .ok_or_else(|| BackendError::new("missing builtin label"))?;
        asm.bind(label);
        runtime::emit(&mut asm, *kind, &mut layout);
    }
    runtime::emit_alloc(&mut asm, layout.alloc(), layout.heap_state());
    runtime::emit_read_byte(&mut asm, layout.read_byte());
    let abort_message = layout.string_label(&mut asm, runtime::BOUNDS_MESSAGE);
    let abort_len = u64::try_from(runtime::BOUNDS_MESSAGE.len()).unwrap_or(0);
    runtime::emit_abort(&mut asm, layout.abort(), abort_message, abort_len);
    let arith_message = layout.string_label(&mut asm, runtime::ARITH_MESSAGE);
    let arith_len = u64::try_from(runtime::ARITH_MESSAGE.len()).unwrap_or(0);
    runtime::emit_abort(&mut asm, layout.arith(), arith_message, arith_len);
    event::emit(
        &mut asm,
        layout.read_event(),
        layout.read_line(),
        layout.read_byte(),
        layout.line_buffer(),
        Reg::Rdi,
    );
    layout.bind_data(&mut asm, program);
    let start = layout.start();
    let mut code = asm.finish();
    let base = elf::BASE
        .checked_add(u64::try_from(elf::CODE_OFFSET).unwrap_or(0))
        .ok_or_else(|| BackendError::new("image base overflow"))?;
    patch(&mut code, base)?;
    let entry = code
        .labels
        .get(start)
        .copied()
        .ok_or_else(|| BackendError::new("missing entry label"))?;
    elf::image(&code.bytes, entry).ok_or_else(|| BackendError::new("image layout overflow"))
}

fn emit_start(
    asm: &mut Assembler,
    layout: &Layout,
    program: &MirProgram,
) -> Result<(), BackendError> {
    let entry = program
        .functions
        .iter()
        .find(|function| function.name == "__bpc_main")
        .or_else(|| {
            program
                .functions
                .iter()
                .find(|function| function.name == "main")
        })
        .ok_or_else(|| BackendError::new("program has no entry function"))?;
    let label = layout
        .code_label(entry.id)
        .ok_or_else(|| BackendError::new("missing entry function label"))?;
    asm.bind(layout.start());
    crate::cpu_features::emit_detect(asm, layout.cpu_features());
    asm.call_label(label);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rax, 60);
    asm.syscall();
    Ok(())
}

pub fn patch(code: &mut Code, base: u64) -> Result<(), BackendError> {
    let fixups = std::mem::take(&mut code.abs64);
    for (position, label) in fixups {
        let target = code
            .labels
            .get(label)
            .copied()
            .ok_or_else(|| BackendError::new("unknown label during patching"))?;
        let address = base
            .checked_add(u64::try_from(target).map_err(|_| BackendError::new("label overflow"))?)
            .ok_or_else(|| BackendError::new("absolute address overflow"))?;
        let end = position
            .checked_add(8)
            .ok_or_else(|| BackendError::new("fixup overflow"))?;
        let slot = code
            .bytes
            .get_mut(position..end)
            .ok_or_else(|| BackendError::new("fixup out of range"))?;
        slot.copy_from_slice(&address.to_le_bytes());
    }
    Ok(())
}
