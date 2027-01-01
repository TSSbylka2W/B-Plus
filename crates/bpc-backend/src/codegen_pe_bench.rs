use crate::error::BackendError;
use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};
use bpc_hir::BuiltinFunction;
use bpc_mir::{MirFunction, MirProgram};

const ARRAY_OFFSET: i32 = 32;
const RUN_COUNT: i32 = 9;
const RUN_LAST: i32 = 8;
const LFENCE: [u8; 3] = [0x0F, 0xAE, 0xE8];
const RDTSCP: [u8; 3] = [0x0F, 0x01, 0xF9];
const CALLEE_SAVE: [Reg; 8] = [
    Reg::Rbx,
    Reg::Rbp,
    Reg::Rdi,
    Reg::Rsi,
    Reg::R12,
    Reg::R13,
    Reg::R14,
    Reg::R15,
];

pub struct BenchSpec<'a> {
    pub entry: Option<&'a str>,
    pub warmup: u32,
}

fn is_entry_name(name: &str) -> bool {
    name == "__bpc_main" || name == "main"
}

fn pick_target<'a>(program: &'a MirProgram, entry: Option<&str>) -> Option<&'a MirFunction> {
    if let Some(name) = entry {
        return program
            .functions
            .iter()
            .find(|function| function.name == name);
    }
    program
        .functions
        .iter()
        .find(|function| !is_entry_name(function.name.as_str()))
        .or_else(|| {
            program
                .functions
                .iter()
                .find(|function| function.name == "__bpc_main")
        })
        .or_else(|| {
            program
                .functions
                .iter()
                .find(|function| function.name == "main")
        })
}

fn printer_label(program: &MirProgram, layout: &Layout) -> Option<usize> {
    program
        .builtins
        .iter()
        .find(|(_, kind)| matches!(kind, BuiltinFunction::PrintI64))
        .and_then(|(id, _)| layout.builtin_label(*id))
}

fn emit_args(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rcx, 5);
    asm.mov_imm64(Reg::Rdx, 9);
    asm.mov_imm64(Reg::R8, 1);
    asm.mov_imm64(Reg::R9, 1);
}

fn emit_tsc(asm: &mut Assembler) {
    asm.data(&LFENCE);
    asm.data(&RDTSCP);
    asm.data(&LFENCE);
    asm.shift_imm8(Shift::Left, Reg::Rdx, 32);
    asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rdx);
}

fn emit_warmup(asm: &mut Assembler, target: usize, warmup: u32) {
    let loop_label = asm.label();
    asm.mov_imm64(Reg::Rbx, u64::from(warmup.max(1)));
    asm.bind(loop_label);
    emit_args(asm);
    asm.call_label(target);
    asm.dec(Reg::Rbx);
    asm.jump_if(Cond::NotEqual, loop_label);
}

fn emit_measure(asm: &mut Assembler, target: usize) {
    let loop_label = asm.label();
    asm.mov_imm64(Reg::Rbx, 0);
    asm.bind(loop_label);
    emit_tsc(asm);
    asm.mov_reg(Reg::R14, Reg::Rax);
    emit_args(asm);
    asm.call_label(target);
    emit_tsc(asm);
    asm.mov_reg(Reg::R15, Reg::Rax);
    asm.alu_reg(AluOp::Subtract, Reg::R15, Reg::R14);
    let slot = Mem::with_scaled_index(Reg::R12, Reg::Rbx, ARRAY_OFFSET, 8);
    asm.mov_mem_reg(slot, Reg::R15);
    asm.add_imm8(Reg::Rbx, 1);
    asm.alu_imm32(AluOp::Compare, Reg::Rbx, RUN_COUNT);
    asm.jump_if(Cond::Below, loop_label);
}

fn emit_median(asm: &mut Assembler) {
    let outer = asm.label();
    let inner = asm.label();
    let skip = asm.label();
    let swap_done = asm.label();
    let advance = asm.label();
    let done = asm.label();
    asm.mov_imm64(Reg::Rbx, 0);
    asm.bind(outer);
    asm.alu_imm32(AluOp::Compare, Reg::Rbx, RUN_LAST);
    asm.jump_if(Cond::AboveEqual, done);
    asm.mov_reg(Reg::Rsi, Reg::Rbx);
    asm.mov_reg(Reg::Rdi, Reg::Rbx);
    asm.add_imm8(Reg::Rdi, 1);
    asm.bind(inner);
    asm.alu_imm32(AluOp::Compare, Reg::Rdi, RUN_COUNT);
    asm.jump_if(Cond::AboveEqual, swap_done);
    let mem_j = Mem::with_scaled_index(Reg::R12, Reg::Rdi, ARRAY_OFFSET, 8);
    let mem_min = Mem::with_scaled_index(Reg::R12, Reg::Rsi, ARRAY_OFFSET, 8);
    asm.mov_reg_mem(Reg::R8, mem_j);
    asm.mov_reg_mem(Reg::R9, mem_min);
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::AboveEqual, skip);
    asm.mov_reg(Reg::Rsi, Reg::Rdi);
    asm.bind(skip);
    asm.add_imm8(Reg::Rdi, 1);
    asm.jump(inner);
    asm.bind(swap_done);
    asm.alu_reg(AluOp::Compare, Reg::Rsi, Reg::Rbx);
    asm.jump_if(Cond::Equal, advance);
    let mem_i = Mem::with_scaled_index(Reg::R12, Reg::Rbx, ARRAY_OFFSET, 8);
    let mem_best = Mem::with_scaled_index(Reg::R12, Reg::Rsi, ARRAY_OFFSET, 8);
    asm.mov_reg_mem(Reg::R8, mem_i);
    asm.mov_reg_mem(Reg::R9, mem_best);
    asm.mov_mem_reg(mem_i, Reg::R9);
    asm.mov_mem_reg(mem_best, Reg::R8);
    asm.bind(advance);
    asm.add_imm8(Reg::Rbx, 1);
    asm.jump(outer);
    asm.bind(done);
}

fn emit_save_callee(asm: &mut Assembler) {
    for register in CALLEE_SAVE {
        asm.push(register);
    }
}

fn emit_restore_callee(asm: &mut Assembler) {
    for register in CALLEE_SAVE.iter().rev().copied() {
        asm.pop(register);
    }
}

fn emit_net_start(asm: &mut Assembler, imports: &Imports, network: bool) {
    asm.mov_imm64(Reg::Rcx, 65001);
    asm.call_import(imports.set_console_output_cp);
    if network {
        asm.mov_imm64(Reg::Rcx, 0x0202);
        asm.lea(Reg::Rdx, Mem::new(Reg::Rsp, 32));
        asm.call_import(imports.wsa_startup);
    }
}

pub fn emit_start_bench_jit(
    asm: &mut Assembler,
    layout: &Layout,
    program: &MirProgram,
    imports: &Imports,
    network: bool,
    spec: &BenchSpec<'_>,
) -> Result<(), BackendError> {
    let target = pick_target(program, spec.entry)
        .ok_or_else(|| BackendError::new("program has no benchmark target"))?;
    let target_label = layout
        .code_label(target.id)
        .ok_or_else(|| BackendError::new("missing benchmark target label"))?;
    asm.bind(layout.start());
    emit_save_callee(asm);
    crate::cpu_features::emit_detect(asm, layout.cpu_features());
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 264);
    emit_net_start(asm, imports, network);
    asm.mov_reg(Reg::R12, Reg::Rsp);
    if let Some(init) = program
        .functions
        .iter()
        .find(|function| function.name == "__bpc_main")
        .and_then(|function| layout.code_label(function.id))
    {
        asm.call_label(init);
    }
    emit_warmup(asm, target_label, spec.warmup);
    emit_measure(asm, target_label);
    emit_median(asm);
    let median = Mem::new(Reg::R12, ARRAY_OFFSET + 4 * 8);
    asm.mov_reg_mem(Reg::Rax, median);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 264);
    emit_restore_callee(asm);
    asm.ret();
    Ok(())
}

pub fn emit_start_bench(
    asm: &mut Assembler,
    layout: &Layout,
    program: &MirProgram,
    imports: &Imports,
    network: bool,
    spec: &BenchSpec<'_>,
) -> Result<(), BackendError> {
    let target = pick_target(program, spec.entry)
        .ok_or_else(|| BackendError::new("program has no benchmark target"))?;
    let target_label = layout
        .code_label(target.id)
        .ok_or_else(|| BackendError::new("missing benchmark target label"))?;
    let printer = printer_label(program, layout)
        .ok_or_else(|| BackendError::new("bench program has no print_i64 builtin"))?;
    asm.bind(layout.start());
    crate::cpu_features::emit_detect(asm, layout.cpu_features());
    asm.alu_imm32(AluOp::And, Reg::Rsp, -16);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 256);
    emit_net_start(asm, imports, network);
    asm.mov_reg(Reg::R12, Reg::Rsp);
    emit_warmup(asm, target_label, spec.warmup);
    emit_measure(asm, target_label);
    emit_median(asm);
    let median = Mem::new(Reg::R12, ARRAY_OFFSET + 4 * 8);
    asm.mov_reg_mem(Reg::Rcx, median);
    asm.call_label(printer);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.call_import(imports.exit_process);
    Ok(())
}
