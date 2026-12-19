use crate::x64::Reg;

#[derive(Clone, Copy)]
pub struct Abi {
    pub param_regs: &'static [Reg],
    pub shadow: bool,
}

pub const SYSV: Abi = Abi {
    param_regs: &[Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9],
    shadow: false,
};

pub const WIN64: Abi = Abi {
    param_regs: &[Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9],
    shadow: true,
};
