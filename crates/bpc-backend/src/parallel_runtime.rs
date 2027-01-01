use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};
mod win_batch;
use win_batch::win_batch;
use bpc_hir::BuiltinFunction;

const FRAME_SYS: i32 = 144;
const FRAME_PAR: i32 = 96;
const FRAME_WIN_SYS: i32 = 48;
const COUNT: i32 = -8;
const WORKERS: i32 = -16;
const SHARED: i32 = -24;
const SCRATCH: i32 = -32;
const STEP: i32 = -40;
const WORKER: i32 = -48;
const ITEM: i32 = -56;
const TOTAL: i32 = -64;
const END: i32 = -72;
const BASE: i32 = -80;
const ALIGNED: i32 = -88;

fn prologue(asm: &mut Assembler, frame: i32) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, frame);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn load(asm: &mut Assembler, register: Reg, offset: i32) {
    asm.mov_reg_mem(register, Mem::new(Reg::Rbp, offset));
}

fn store(asm: &mut Assembler, offset: i32, register: Reg) {
    asm.mov_mem_reg(Mem::new(Reg::Rbp, offset), register);
}

fn increment(asm: &mut Assembler, offset: i32) {
    load(asm, Reg::Rax, offset);
    asm.inc(Reg::Rax);
    store(asm, offset, Reg::Rax);
}

pub fn emit_posix(asm: &mut Assembler, kind: BuiltinFunction) -> bool {
    match kind {
        BuiltinFunction::AvailableParallelism => posix_parallelism(asm),
        BuiltinFunction::ParallelBatch => posix_batch(asm),
        BuiltinFunction::HybridStart => refuse_start(asm),
        BuiltinFunction::HybridFinish => refuse_finish(asm),
        _ => return false,
    }
    true
}

pub fn emit_win(
    asm: &mut Assembler,
    kind: BuiltinFunction,
    layout: &mut Layout,
    imports: &Imports,
) -> bool {
    match kind {
        BuiltinFunction::AvailableParallelism => win_parallelism(asm, layout, imports),
        BuiltinFunction::ParallelBatch => win_batch(asm),
        BuiltinFunction::HybridStart => refuse_start(asm),
        BuiltinFunction::HybridFinish => refuse_finish(asm),
        _ => return false,
    }
    true
}

fn refuse_start(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

fn refuse_finish(asm: &mut Assembler) {
    asm.zero_reg(Reg::Rax);
    asm.ret();
}

fn posix_parallelism(asm: &mut Assembler) {
    let loop_label = asm.label();
    let bits = asm.label();
    let next = asm.label();
    let result = asm.label();
    let fallback = asm.label();
    prologue(asm, FRAME_SYS);
    asm.mov_reg(Reg::Rdi, Reg::Rsp);
    asm.mov_imm64(Reg::Rcx, 128);
    asm.zero_reg(Reg::Rax);
    asm.rep_stosb();
    asm.mov_reg(Reg::Rdx, Reg::Rsp);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rsi, 128);
    asm.mov_imm64(Reg::Rax, 204);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fallback);
    asm.mov_reg(Reg::R10, Reg::Rsp);
    asm.lea(Reg::R11, Mem::new(Reg::Rsp, 128));
    asm.zero_reg(Reg::R9);
    asm.bind(loop_label);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::R11);
    asm.jump_if(Cond::AboveEqual, result);
    asm.movzx8_mem(Reg::R8, Mem::new(Reg::R10, 0));
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, next);
    asm.bind(bits);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.alu_imm32(AluOp::And, Reg::Rax, 1);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rax);
    asm.shift_imm8(Shift::RightLogical, Reg::R8, 1);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, bits);
    asm.bind(next);
    asm.inc(Reg::R10);
    asm.jump(loop_label);
    asm.bind(result);
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::Equal, fallback);
    asm.mov_reg(Reg::Rax, Reg::R9);
    epilogue(asm);
    asm.bind(fallback);
    asm.mov_imm64(Reg::Rax, 1);
    epilogue(asm);
}

fn win_parallelism(asm: &mut Assembler, layout: &mut Layout, imports: &Imports) {
    let dll = layout.string_label(asm, b"kernel32.dll\0");
    let name = layout.string_label(asm, b"GetActiveProcessorCount\0");
    let fail = asm.label();
    prologue(asm, FRAME_WIN_SYS);
    asm.lea_rip(Reg::Rcx, dll);
    asm.call_import(imports.load_library);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea_rip(Reg::Rdx, name);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_imm64(Reg::R10, 0xFFFF);
    asm.mov_reg(Reg::Rcx, Reg::R10);
    asm.call_reg(Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, fail);
    epilogue(asm);
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, 1);
    epilogue(asm);
}

fn compute_bounds(asm: &mut Assembler) {
    load(asm, Reg::Rax, COUNT);
    load(asm, Reg::R10, WORKER);
    asm.imul(Reg::Rax, Reg::R10);
    asm.zero_reg(Reg::Rdx);
    load(asm, Reg::Rcx, WORKERS);
    asm.div(Reg::Rcx);
    store(asm, ITEM, Reg::Rax);
    load(asm, Reg::Rax, WORKER);
    asm.inc(Reg::Rax);
    load(asm, Reg::R10, COUNT);
    asm.imul(Reg::Rax, Reg::R10);
    asm.zero_reg(Reg::Rdx);
    load(asm, Reg::Rcx, WORKERS);
    asm.div(Reg::Rcx);
    store(asm, END, Reg::Rax);
}

fn clear_scratch(asm: &mut Assembler) {
    load(asm, Reg::Rdi, BASE);
    load(asm, Reg::Rcx, SCRATCH);
    asm.zero_reg(Reg::Rax);
    asm.rep_stosb();
    load(asm, Reg::R10, BASE);
    asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::R10);
}

fn posix_batch(asm: &mut Assembler) {
    let workers_ok = asm.label();
    let workers_keep = asm.label();
    let worker_loop = asm.label();
    let item_loop = asm.label();
    let next_worker = asm.label();
    let done = asm.label();
    let zero = asm.label();
    prologue(asm, FRAME_PAR);
    store(asm, COUNT, Reg::Rdi);
    store(asm, WORKERS, Reg::Rsi);
    store(asm, SHARED, Reg::Rdx);
    store(asm, SCRATCH, Reg::Rcx);
    store(asm, STEP, Reg::R8);
    load(asm, Reg::Rax, COUNT);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, zero);
    load(asm, Reg::Rax, SCRATCH);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 8);
    asm.jump_if(Cond::Less, zero);
    load(asm, Reg::Rax, WORKERS);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Greater, workers_ok);
    asm.mov_imm64(Reg::Rax, 1);
    asm.bind(workers_ok);
    load(asm, Reg::R10, COUNT);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::BelowEqual, workers_keep);
    asm.mov_reg(Reg::Rax, Reg::R10);
    asm.bind(workers_keep);
    store(asm, WORKERS, Reg::Rax);
    load(asm, Reg::Rax, SCRATCH);
    asm.alu_imm32(AluOp::Add, Reg::Rax, 15);
    asm.alu_imm32(AluOp::And, Reg::Rax, -16);
    store(asm, ALIGNED, Reg::Rax);
    asm.alu_reg(AluOp::Subtract, Reg::Rsp, Reg::Rax);
    asm.mov_reg(Reg::R10, Reg::Rsp);
    store(asm, BASE, Reg::R10);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, TOTAL), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, WORKER), 0);
    asm.bind(worker_loop);
    load(asm, Reg::Rax, WORKER);
    load(asm, Reg::R10, WORKERS);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::GreaterEqual, done);
    compute_bounds(asm);
    clear_scratch(asm);
    asm.bind(item_loop);
    load(asm, Reg::Rax, ITEM);
    load(asm, Reg::R10, END);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::GreaterEqual, next_worker);
    load(asm, Reg::Rdi, ITEM);
    load(asm, Reg::Rsi, SHARED);
    load(asm, Reg::Rdx, BASE);
    load(asm, Reg::R11, STEP);
    asm.call_reg(Reg::R11);
    load(asm, Reg::R10, TOTAL);
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    store(asm, TOTAL, Reg::R10);
    increment(asm, ITEM);
    asm.jump(item_loop);
    asm.bind(next_worker);
    increment(asm, WORKER);
    asm.jump(worker_loop);
    asm.bind(done);
    load(asm, Reg::Rax, TOTAL);
    epilogue(asm);
    asm.bind(zero);
    asm.zero_reg(Reg::Rax);
    epilogue(asm);
}
