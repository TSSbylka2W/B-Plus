use super::Checker;
use crate::ty::{IntKind, Ty};

impl Checker<'_> {
    pub(super) fn declare_hardware_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        for name in ["cli", "sti", "hlt", "iretq"] {
            self.bind_fn(name, Vec::new(), Ty::Void);
        }
        self.bind_fn("inb", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("outb", vec![i64_ty.clone(), i64_ty.clone()], Ty::Void);
        self.bind_same(&["lgdt", "lidt"], vec![i64_ty.clone()], Ty::Void);
        for name in ["read_cr0", "read_cr3", "read_cr4"] {
            self.bind_fn(name, Vec::new(), i64_ty.clone());
        }
        for name in ["write_cr0", "write_cr3", "write_cr4"] {
            self.bind_fn(name, vec![i64_ty.clone()], Ty::Void);
        }
        for name in [
            "mmio_read_u8",
            "mmio_read_u16",
            "mmio_read_u32",
            "mmio_read_u64",
        ] {
            self.bind_fn(name, vec![i64_ty.clone()], i64_ty.clone());
        }
        for name in [
            "mmio_write_u8",
            "mmio_write_u16",
            "mmio_write_u32",
            "mmio_write_u64",
        ] {
            self.bind_fn(name, vec![i64_ty.clone(), i64_ty.clone()], Ty::Void);
        }
    }
}
