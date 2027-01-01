use crate::abi;
use crate::emit::Emitter;
use crate::error::BackendError;
use crate::event;
use crate::imports::{self, Imports};
use crate::layout::Layout;
use crate::pe::{self, Import};
use crate::runtime;
use crate::win_runtime;
use crate::x64::{AluOp, Assembler, Code, Reg};
use bpc_mir::MirProgram;

pub fn compile_pe(program: &MirProgram) -> Result<Vec<u8>, BackendError> {
    compile_pe_inner(program, StartMode::Program)
}

pub fn compile_pe_bench(
    program: &MirProgram,
    entry: Option<&str>,
    warmup: u32,
) -> Result<Vec<u8>, BackendError> {
    let spec = crate::codegen_pe_bench::BenchSpec { entry, warmup };
    compile_pe_inner(program, StartMode::Bench(&spec))
}

pub enum StartMode<'a> {
    Program,
    Bench(&'a crate::codegen_pe_bench::BenchSpec<'a>),
    JitBench(&'a crate::codegen_pe_bench::BenchSpec<'a>),
}

pub struct Assembled {
    pub code: Code,
    pub entry: usize,
    pub descriptor: usize,
    pub iat: usize,
    pub data_offset: usize,
    pub slots: Vec<(usize, &'static str, &'static str)>,
}

fn compile_pe_inner(program: &MirProgram, mode: StartMode<'_>) -> Result<Vec<u8>, BackendError> {
    let mut assembled = assemble(program, mode)?;
    patch(&mut assembled.code)?;
    let import = Import {
        rva: rva(assembled.descriptor)?,
        size: imports::DESCRIPTOR_SIZE,
    };
    let table = Import {
        rva: rva(assembled.iat)?,
        size: imports::IAT_SIZE,
    };
    pe::image(&assembled.code.bytes, assembled.entry, import, table)
        .ok_or_else(|| BackendError::new("image layout overflow"))
}

pub fn assemble(program: &MirProgram, mode: StartMode<'_>) -> Result<Assembled, BackendError> {
    let mut asm = Assembler::new();
    let mut layout = Layout::new(program, &mut asm);
    let imports = Imports::new(&mut asm);
    let network = imports::uses_network(program);
    let helper = asm.label();
    match &mode {
        StartMode::Program => emit_start(&mut asm, &layout, program, &imports, network)?,
        StartMode::Bench(spec) => crate::codegen_pe_bench::emit_start_bench(
            &mut asm,
            &layout,
            program,
            &imports,
            network,
            spec,
        )?,
        StartMode::JitBench(spec) => crate::codegen_pe_bench::emit_start_bench_jit(
            &mut asm,
            &layout,
            program,
            &imports,
            network,
            spec,
        )?,
    }
    for function in &program.functions {
        let label = layout
            .code_label(function.id)
            .ok_or_else(|| BackendError::new("missing function label"))?;
        asm.align_code();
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
    let jit = matches!(mode, StartMode::JitBench(_));
    let data_offset = if jit {
        let remainder = asm.len() % 4096;
        let pad = if remainder == 0 { 0 } else { 4096 - remainder };
        asm.data(&vec![0; pad]);
        asm.len()
    } else {
        0
    };
    layout.bind_data(&mut asm, program);
    let padding = 0_usize.wrapping_sub(asm.len()) & 7;
    asm.data(&vec![0; padding]);
    if jit {
        imports.emit_jit(&mut asm);
    } else {
        imports.emit(&mut asm, network);
    }
    let start = layout.start();
    let descriptor = imports.descriptor;
    let iat = imports.get_std_handle;
    let slots = imports.slot_bindings();
    let code = asm.finish();
    let mut resolved = Vec::new();
    for (slot, module, symbol) in slots {
        if let Some(offset) = code.labels.get(slot).copied() {
            resolved.push((offset, module, symbol));
        }
    }
    Ok(Assembled {
        entry: label_offset(&code, start)?,
        descriptor: label_offset(&code, descriptor)?,
        iat: label_offset(&code, iat)?,
        data_offset,
        slots: resolved,
        code,
    })
}

fn emit_start(
    asm: &mut Assembler,
    layout: &Layout,
    program: &MirProgram,
    imports: &Imports,
    network: bool,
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
    asm.alu_imm32(AluOp::And, Reg::Rsp, -16);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 544);
    asm.mov_imm64(Reg::Rcx, 65001);
    asm.call_import(imports.set_console_output_cp);
    if network {
        asm.mov_imm64(Reg::Rcx, 0x0202);
        asm.lea(Reg::Rdx, crate::x64::Mem::new(Reg::Rsp, 32));
        asm.call_import(imports.wsa_startup);
    }
    asm.call_label(label);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.call_import(imports.exit_process);
    Ok(())
}

pub fn patch(code: &mut Code) -> Result<(), BackendError> {
    let fixups = std::mem::take(&mut code.abs32);
    for (position, label) in fixups {
        let offset = label_offset(code, label)?;
        let value = rva(offset)?;
        let end = position
            .checked_add(4)
            .ok_or_else(|| BackendError::new("fixup overflow"))?;
        let slot = code
            .bytes
            .get_mut(position..end)
            .ok_or_else(|| BackendError::new("fixup out of range"))?;
        slot.copy_from_slice(&value.to_le_bytes());
    }
    let pointers = std::mem::take(&mut code.abs64);
    for (position, label) in pointers {
        let offset = label_offset(code, label)?;
        let value = pe::BASE
            .checked_add(u64::from(rva(offset)?))
            .ok_or_else(|| BackendError::new("pointer overflow"))?;
        let end = position
            .checked_add(8)
            .ok_or_else(|| BackendError::new("pointer overflow"))?;
        let slot = code
            .bytes
            .get_mut(position..end)
            .ok_or_else(|| BackendError::new("pointer out of range"))?;
        slot.copy_from_slice(&value.to_le_bytes());
    }
    Ok(())
}

pub fn label_offset(code: &Code, label: usize) -> Result<usize, BackendError> {
    code.labels
        .get(label)
        .copied()
        .ok_or_else(|| BackendError::new("unknown label"))
}

pub fn rva(offset: usize) -> Result<u32, BackendError> {
    let offset = u32::try_from(offset).map_err(|_| BackendError::new("image offset overflow"))?;
    pe::SECTION_RVA
        .checked_add(offset)
        .ok_or_else(|| BackendError::new("section address overflow"))
}
