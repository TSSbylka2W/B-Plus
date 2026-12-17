#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rbx = 3,
    Rsp = 4,
    Rbp = 5,
    Rsi = 6,
    Rdi = 7,
    R8 = 8,
    R9 = 9,
    R10 = 10,
    R11 = 11,
    R12 = 12,
    R13 = 13,
    R14 = 14,
    R15 = 15,
}

impl Reg {
    pub const fn code(self) -> usize {
        self as usize
    }

    pub const fn high(self) -> bool {
        self.code() >= 8
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mem {
    pub base: Reg,
    pub disp: i32,
    pub index: Option<Reg>,
    pub scale: u8,
    pub rip: Option<usize>,
}

impl Mem {
    pub const fn new(base: Reg, disp: i32) -> Self {
        Self {
            base,
            disp,
            index: None,
            scale: 1,
            rip: None,
        }
    }

    pub const fn rip(label: usize, disp: i32) -> Self {
        Self {
            base: Reg::Rax,
            disp,
            index: None,
            scale: 1,
            rip: Some(label),
        }
    }

    pub const fn with_index(base: Reg, index: Reg, disp: i32) -> Self {
        Self {
            base,
            disp,
            index: Some(index),
            scale: 1,
            rip: None,
        }
    }

    pub const fn with_scaled_index(base: Reg, index: Reg, disp: i32, scale: u8) -> Self {
        Self {
            base,
            disp,
            index: Some(index),
            scale,
            rip: None,
        }
    }

    pub const fn index_code(self) -> usize {
        match self.index {
            Some(index) => index.code(),
            None => 0,
        }
    }
}
