use crate::codegen_pe::{self, StartMode};
use crate::codegen_pe_bench::BenchSpec;
use crate::error::BackendError;
use bpc_mir::MirProgram;
use bpc_rt::ExecutablePage;

pub fn compile_bench_jit(
    program: &MirProgram,
    entry: Option<&str>,
    warmup: u32,
) -> Result<ExecutablePage, BackendError> {
    let spec = BenchSpec { entry, warmup };
    let mut assembled = codegen_pe::assemble(program, StartMode::JitBench(&spec))?;
    if !assembled.code.abs32.is_empty() {
        return Err(BackendError::new("jit image has absolute 32-bit fixups"));
    }
    let mut pointers = Vec::with_capacity(assembled.code.abs64.len());
    for (position, label) in std::mem::take(&mut assembled.code.abs64) {
        let target = codegen_pe::label_offset(&assembled.code, label)?;
        pointers.push((position, target));
    }
    let mut slots = Vec::with_capacity(assembled.slots.len());
    for (offset, module, symbol) in assembled.slots {
        let address = bpc_rt::resolve_export(module, symbol)
            .ok_or_else(|| BackendError::new(format!("missing export {module}!{symbol}")))?;
        slots.push((offset, address));
    }
    ExecutablePage::from_code_reloc(
        &assembled.code.bytes,
        &pointers,
        &slots,
        assembled.data_offset,
    )
    .map_err(|error| BackendError::new(format!("jit_alloc: {error}")))
}

pub fn bench_median_tsc(
    program: &MirProgram,
    entry: Option<&str>,
    warmup: u32,
) -> Result<u64, BackendError> {
    let page = compile_bench_jit(program, entry, warmup)?;
    Ok(page.call_u64())
}
