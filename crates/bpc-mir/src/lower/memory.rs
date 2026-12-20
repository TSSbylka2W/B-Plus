use super::{Lowerer, Storage};
use crate::ids::{MirSlotId, MirVReg};
use crate::ir::MirInstr;
use bpc_bir::RegId;
use bpc_hir::GlobalId;
use bpc_typecheck::{IntKind, Ty};

impl Lowerer<'_> {
    pub fn slot_address(&mut self, slot: MirSlotId) -> MirVReg {
        let dest = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::SlotAddr { dest, slot });
        dest
    }

    pub fn global_address(&mut self, global: GlobalId) -> MirVReg {
        let dest = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::GlobalAddr { dest, global });
        dest
    }

    pub fn offset_address(&mut self, base: MirVReg, bytes: i64) -> MirVReg {
        if bytes == 0 {
            return base;
        }
        let dest = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::Offset { dest, base, bytes });
        dest
    }

    pub fn indexed_address(&mut self, base: MirVReg, index: MirVReg, scale: u32) -> MirVReg {
        let dest = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::Index {
            dest,
            base,
            index,
            scale,
        });
        dest
    }

    pub fn zero_at(&mut self, address: MirVReg, bytes: u64) {
        if bytes == 0 {
            return;
        }
        self.emit(MirInstr::Zero { address, bytes });
    }

    pub fn load_word(&mut self, address: MirVReg) -> MirVReg {
        self.load_value(address, &Ty::Int(IntKind::U64))
    }

    pub fn store_word(&mut self, address: MirVReg, value: MirVReg) {
        self.store_value(address, value, &Ty::Int(IntKind::U64));
    }

    pub fn load_value(&mut self, address: MirVReg, ty: &Ty) -> MirVReg {
        let dest = self.alloc_vreg(ty.clone());
        self.emit_load(dest, address, ty);
        dest
    }

    fn emit_load(&mut self, dest: MirVReg, address: MirVReg, ty: &Ty) {
        match ty {
            Ty::Int(kind) if kind.is_big_endian() => self.emit(MirInstr::LoadBe {
                dest,
                address,
                kind: *kind,
            }),
            _ => self.emit(MirInstr::Load {
                dest,
                address,
                ty: ty.clone(),
            }),
        }
    }

    pub fn store_value(&mut self, address: MirVReg, value: MirVReg, ty: &Ty) {
        match ty {
            Ty::Int(kind) if kind.is_big_endian() => self.emit(MirInstr::StoreBe {
                address,
                value,
                kind: *kind,
            }),
            _ => self.emit(MirInstr::Store {
                address,
                value,
                ty: ty.clone(),
            }),
        }
    }

    pub fn storage_vreg(&mut self, storage: Storage, ty: &Ty) -> MirVReg {
        match storage {
            Storage::Reg(vreg) => vreg,
            Storage::Slot(slot) => {
                let address = self.slot_address(slot);
                self.load_value(address, ty)
            }
        }
    }

    pub fn storage_address(&mut self, storage: Storage) -> MirVReg {
        match storage {
            Storage::Slot(slot) => self.slot_address(slot),
            Storage::Reg(vreg) => vreg,
        }
    }

    pub fn zero_slots(&mut self) {
        let count = self.slots.len();
        for index in 0..count {
            let bytes = self.slots.get(index).map_or(0, |slot| slot.bytes);
            let address = self.slot_address(MirSlotId::new(index));
            self.zero_at(address, u64::from(bytes));
        }
    }

    pub fn emit_into(&mut self, dest: RegId, build: impl FnOnce(&mut Self, MirVReg)) {
        let storage = self.storage(dest);
        match storage {
            Storage::Reg(vreg) => build(self, vreg),
            Storage::Slot(slot) => {
                let ty = self.reg_type(dest);
                let temp = self.alloc_vreg(ty.clone());
                build(self, temp);
                let address = self.slot_address(slot);
                self.store_value(address, temp, &ty);
            }
        }
    }

    pub fn copy_from_address(&mut self, dest: Storage, address: MirVReg, ty: &Ty) {
        if self.layouts.is_aggregate(ty) {
            let bytes = self.layouts.size_of(ty);
            match dest {
                Storage::Slot(slot) => {
                    let dest = self.slot_address(slot);
                    self.emit(MirInstr::MemCopy {
                        dest,
                        source: address,
                        bytes,
                    });
                }
                Storage::Reg(vreg) => {
                    let value = self.load_value(address, ty);
                    self.emit(MirInstr::Copy {
                        dest: vreg,
                        source: value,
                    });
                }
            }
            return;
        }
        match dest {
            Storage::Reg(vreg) => self.emit_load(vreg, address, ty),
            Storage::Slot(slot) => {
                let value = self.load_value(address, ty);
                let dest = self.slot_address(slot);
                self.store_value(dest, value, ty);
            }
        }
    }

    pub fn store_value_at(&mut self, address: MirVReg, value: Storage, ty: &Ty) {
        if self.layouts.is_aggregate(ty) {
            let source = self.storage_address(value);
            let bytes = self.layouts.size_of(ty);
            self.emit(MirInstr::MemCopy {
                dest: address,
                source,
                bytes,
            });
            return;
        }
        let source = self.storage_vreg(value, ty);
        self.store_value(address, source, ty);
    }

    pub fn copy_storage(&mut self, dest: Storage, source: Storage, ty: &Ty) {
        if self.layouts.is_aggregate(ty) {
            let source_address = self.storage_address(source);
            let bytes = self.layouts.size_of(ty);
            match dest {
                Storage::Slot(slot) => {
                    let dest = self.slot_address(slot);
                    self.emit(MirInstr::MemCopy {
                        dest,
                        source: source_address,
                        bytes,
                    });
                }
                Storage::Reg(vreg) => {
                    let value = self.load_value(source_address, ty);
                    self.emit(MirInstr::Copy {
                        dest: vreg,
                        source: value,
                    });
                }
            }
            return;
        }
        let source = self.storage_vreg(source, ty);
        match dest {
            Storage::Reg(vreg) => self.emit(MirInstr::Copy { dest: vreg, source }),
            Storage::Slot(slot) => {
                let address = self.slot_address(slot);
                self.store_value(address, source, ty);
            }
        }
    }
}
