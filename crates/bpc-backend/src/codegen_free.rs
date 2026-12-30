use crate::codegen::patch;
use crate::elf;
use crate::emit::Emitter;
use crate::error::BackendError;
use crate::layout::Layout;
use crate::runtime;
use crate::x64::Assembler;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirInstr, MirProgram};
use std::collections::{BTreeMap, BTreeSet};

pub const DEFAULT_BASE: u64 = 0x10_0000;
const PAGE: u64 = 0x1000;

#[derive(Clone, Copy, Debug, Default)]
pub struct FreestandingOptions<'a> {
    pub flat: bool,
    pub base: Option<u64>,
    pub entry: Option<&'a str>,
}

pub fn compile(
    program: &MirProgram,
    options: &FreestandingOptions<'_>,
) -> Result<Vec<u8>, BackendError> {
    let base = options.base.unwrap_or(DEFAULT_BASE);
    if !options.flat && !base.is_multiple_of(PAGE) {
        return Err(BackendError::new(
            "freestanding ELF load address must be page-aligned",
        ));
    }
    let used = scan(program)?;
    let mut asm = Assembler::new();
    let mut layout = Layout::new(program, &mut asm);
    emit_start(&mut asm, &layout, program, options.entry)?;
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
        if !used.contains(id) {
            continue;
        }
        let label = layout
            .builtin_label(*id)
            .ok_or_else(|| BackendError::new("missing builtin label"))?;
        asm.bind(label);
        if *kind == BuiltinFunction::CsprngFill {
            crate::csprng_runtime::csprng_fill_rdrand(&mut asm);
        } else {
            runtime::emit(&mut asm, *kind, &mut layout);
        }
    }
    emit_trap(&mut asm, layout.abort());
    emit_trap(&mut asm, layout.arith());
    layout.bind_freestanding_data(&mut asm, program);
    let start = layout.start();
    let mut code = asm.finish();
    let load = if options.flat {
        base
    } else {
        base.checked_add(u64::try_from(elf::CODE_OFFSET).unwrap_or(0))
            .ok_or_else(|| BackendError::new("image base overflow"))?
    };
    patch(&mut code, load)?;
    let entry = code
        .labels
        .get(start)
        .copied()
        .ok_or_else(|| BackendError::new("missing entry label"))?;
    if options.flat {
        return Ok(code.bytes);
    }
    elf::image_at(&code.bytes, entry, base)
        .ok_or_else(|| BackendError::new("freestanding image layout overflow"))
}

fn scan(program: &MirProgram) -> Result<BTreeSet<FunctionId>, BackendError> {
    let kinds: BTreeMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let mut used = BTreeSet::new();
    for function in &program.functions {
        for block in &function.blocks {
            for instr in &block.instrs {
                match instr {
                    MirInstr::FuncAddr {
                        function: id,
                        dest: _,
                    } => {
                        if let Some(kind) = kinds.get(id) {
                            if !available(*kind) {
                                return Err(BackendError::new(format!(
                                    "builtin `{}` is not available in freestanding mode",
                                    kind.name()
                                )));
                            }
                            used.insert(*id);
                        }
                    }
                    MirInstr::ReadEvent { .. } => {
                        return Err(BackendError::new(
                            "event input is not available in freestanding mode",
                        ));
                    }
                    MirInstr::Opaque { name, .. } => {
                        return Err(BackendError::new(format!(
                            "opaque operation `{name}` is not available in freestanding mode"
                        )));
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(used)
}

fn available(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::Len
            | BuiltinFunction::Strlen
            | BuiltinFunction::Strcmp
            | BuiltinFunction::AbsI64
            | BuiltinFunction::CtzI64
            | BuiltinFunction::MinI64
            | BuiltinFunction::MaxI64
            | BuiltinFunction::ArenaAlloc
            | BuiltinFunction::MemFree
            | BuiltinFunction::MemFreeSecret
            | BuiltinFunction::MemMarkSecret
            | BuiltinFunction::MemConstEq
            | BuiltinFunction::SecretEqCt
            | BuiltinFunction::MemCopy
            | BuiltinFunction::MemSet
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::MemFindHeaderEnd
            | BuiltinFunction::TaintSliceChecked
            | BuiltinFunction::NonceConsume
            | BuiltinFunction::MemFindPattern
            | BuiltinFunction::StrFindByte
            | BuiltinFunction::CheckedAddI64
            | BuiltinFunction::CheckedAddI64Ok
            | BuiltinFunction::CheckedMulI64
            | BuiltinFunction::CheckedMulI64Ok
            | BuiltinFunction::SaturatingAddI64
            | BuiltinFunction::SaturatingMulI64
            | BuiltinFunction::MemChecksum32
            | BuiltinFunction::PinCurrentThread
            | BuiltinFunction::CsprngFill
            | BuiltinFunction::SanitizeString
            | BuiltinFunction::SanitizeI64
            | BuiltinFunction::FuncAddr
            | BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
            | BuiltinFunction::CpuPause
            | BuiltinFunction::MutexLock
            | BuiltinFunction::MutexUnlock
            | BuiltinFunction::MutexRank
            | BuiltinFunction::FutexWait
            | BuiltinFunction::FutexWake
            | BuiltinFunction::CapNet
            | BuiltinFunction::CapNetRaw
            | BuiltinFunction::CapNetLocal
            | BuiltinFunction::CapFs
            | BuiltinFunction::CapGlobal
            | BuiltinFunction::CapFfi
            | BuiltinFunction::CapProc
            | BuiltinFunction::Cli
            | BuiltinFunction::Sti
            | BuiltinFunction::Hlt
            | BuiltinFunction::Iretq
            | BuiltinFunction::Inb
            | BuiltinFunction::Outb
            | BuiltinFunction::Lgdt
            | BuiltinFunction::Lidt
            | BuiltinFunction::ReadCr0
            | BuiltinFunction::ReadCr3
            | BuiltinFunction::ReadCr4
            | BuiltinFunction::WriteCr0
            | BuiltinFunction::WriteCr3
            | BuiltinFunction::WriteCr4
            | BuiltinFunction::MmioReadU8
            | BuiltinFunction::MmioReadU16
            | BuiltinFunction::MmioReadU32
            | BuiltinFunction::MmioReadU64
            | BuiltinFunction::MmioWriteU8
            | BuiltinFunction::MmioWriteU16
            | BuiltinFunction::MmioWriteU32
            | BuiltinFunction::MmioWriteU64
    )
}

fn emit_start(
    asm: &mut Assembler,
    layout: &Layout,
    program: &MirProgram,
    requested: Option<&str>,
) -> Result<(), BackendError> {
    let entry = match requested {
        Some(name) => program
            .functions
            .iter()
            .find(|function| function.name == name)
            .ok_or_else(|| {
                BackendError::new(format!(
                    "freestanding entry function `{name}` was not found"
                ))
            })?,
        None => ["_start", "__bpc_main", "main"]
            .iter()
            .find_map(|name| {
                program
                    .functions
                    .iter()
                    .find(|function| function.name == *name)
            })
            .ok_or_else(|| BackendError::new("program has no `_start` or `main` entry function"))?,
    };
    let label = layout
        .code_label(entry.id)
        .ok_or_else(|| BackendError::new("missing entry function label"))?;
    asm.bind(layout.start());
    crate::cpu_features::emit_detect(asm, layout.cpu_features());
    asm.call_label(label);
    let spin = asm.label();
    asm.cli();
    asm.bind(spin);
    asm.hlt();
    asm.jump(spin);
    Ok(())
}

fn emit_trap(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.ud2();
    let spin = asm.label();
    asm.bind(spin);
    asm.jump(spin);
}
