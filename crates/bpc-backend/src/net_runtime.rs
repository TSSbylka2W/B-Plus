use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 32;

pub fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

pub fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

pub fn fail(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
}

pub fn normalize(asm: &mut Assembler) {
    let ok = asm.label();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, ok);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.bind(ok);
}

pub fn check_negative(asm: &mut Assembler, fail_label: usize) {
    let ok = asm.label();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, ok);
    asm.jump(fail_label);
    asm.bind(ok);
}

pub fn check_port(asm: &mut Assembler, reg: Reg, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, reg, 65535);
    asm.jump_if(Cond::Above, fail_label);
}

pub fn build_sockaddr(asm: &mut Assembler, port_reg: Reg) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -16), 2);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -8), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -12), 0x0100_007F);
    asm.mov_reg(Reg::Rax, port_reg);
    asm.rol16_8(Reg::Rax);
    asm.mov_mem_reg16(Mem::new(Reg::Rbp, -14), Reg::Rax);
}

pub fn set_nodelay(asm: &mut Assembler) {
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -32), 1);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.mov_imm64(Reg::Rsi, 6);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.lea(Reg::R10, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::R8, 4);
    asm.mov_imm64(Reg::Rax, 54);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
}

pub fn socket_fd(asm: &mut Assembler, ty: u64, protocol: u64, fail_label: usize) {
    asm.mov_imm64(Reg::Rdi, 2);
    asm.mov_imm64(Reg::Rsi, ty);
    asm.mov_imm64(Reg::Rdx, protocol);
    asm.mov_imm64(Reg::Rax, 41);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg(Reg::R8, Reg::Rax);
}

fn bind_fd(asm: &mut Assembler, fail_label: usize) {
    asm.mov_reg(Reg::Rdi, Reg::R8);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rdx, 16);
    asm.mov_imm64(Reg::Rax, 49);
    asm.syscall();
    check_negative(asm, fail_label);
}

pub fn tcp_listen(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rdi, fail_label);
    build_sockaddr(asm, Reg::Rdi);
    socket_fd(asm, 1, 6, fail_label);
    bind_fd(asm, fail_label);
    asm.mov_reg(Reg::Rdi, Reg::R8);
    asm.mov_imm64(Reg::Rsi, 128);
    asm.mov_imm64(Reg::Rax, 50);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg(Reg::Rax, Reg::R8);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn tcp_connect(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rdi, fail_label);
    build_sockaddr(asm, Reg::Rdi);
    socket_fd(asm, 1, 6, fail_label);
    asm.mov_reg(Reg::Rdi, Reg::R8);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rdx, 16);
    asm.mov_imm64(Reg::Rax, 42);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg(Reg::Rax, Reg::R8);
    set_nodelay(asm);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn tcp_accept(asm: &mut Assembler) {
    crate::net_timeout::tcp_accept(asm);
}

pub fn tcp_send(asm: &mut Assembler) {
    prologue(asm);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, 44);
    asm.syscall();
    normalize(asm);
    epilogue(asm);
}

pub fn tcp_recv(asm: &mut Assembler) {
    let timeout = asm.label();
    let done = asm.label();
    prologue(asm);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, 45);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, done);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -11);
    asm.jump_if(Cond::Equal, timeout);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -110);
    asm.jump_if(Cond::Equal, timeout);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.jump(done);
    asm.bind(timeout);
    asm.mov_imm64(Reg::Rax, (-2_i64).cast_unsigned());
    asm.bind(done);
    epilogue(asm);
}

pub fn close(asm: &mut Assembler) {
    prologue(asm);
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    normalize(asm);
    epilogue(asm);
}

pub fn local_port(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -24), 16);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::Rax, 51);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.movzx16_mem(Reg::Rax, Mem::new(Reg::Rbp, -14));
    asm.rol16_8(Reg::Rax);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn set_nonblocking(asm: &mut Assembler) {
    let fail_label = asm.label();
    let disabled = asm.label();
    let ready = asm.label();
    prologue(asm);
    asm.mov_reg(Reg::R9, Reg::Rsi);
    asm.mov_imm64(Reg::Rsi, 3);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rax, 72);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::Equal, disabled);
    asm.alu_imm32(AluOp::Or, Reg::R8, 0x800);
    asm.jump(ready);
    asm.bind(disabled);
    asm.mov_imm64(Reg::R10, 0x800);
    asm.not(Reg::R10);
    asm.alu_reg(AluOp::And, Reg::R8, Reg::R10);
    asm.bind(ready);
    asm.mov_imm64(Reg::Rsi, 4);
    asm.mov_reg(Reg::Rdx, Reg::R8);
    asm.mov_imm64(Reg::Rax, 72);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn tcp_connect_timeout(asm: &mut Assembler) {
    crate::net_timeout::tcp_connect(asm);
}

pub fn set_timeout(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rdi);
    asm.mov_reg(Reg::Rax, Reg::Rsi);
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.div(Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.imul(Reg::Rax, Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    for optname in [21_u64, 20_u64] {
        asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
        asm.mov_imm64(Reg::Rsi, 1);
        asm.mov_imm64(Reg::Rdx, optname);
        asm.lea(Reg::R10, Mem::new(Reg::Rbp, -16));
        asm.mov_imm64(Reg::R8, 16);
        asm.mov_imm64(Reg::Rax, 54);
        asm.syscall();
        check_negative(asm, fail_label);
    }
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
    fail(asm, fail_label);
}
