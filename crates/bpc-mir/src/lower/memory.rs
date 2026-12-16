use super::{Lowerer, Storage};
use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirConst, MirInstr};
use bpc_bir::{Place, PlaceRoot, Projection, RegId};
use bpc_diagnostics::ByteSpan;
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

    pub fn zero_at(&mut self, address: MirVReg, words: u32) {
        if words == 0 {
            return;
        }
        let zero = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::Const {
            dest: zero,
            value: MirConst::Int(0),
        });
        for word in 0..words {
            let offset = i64::from(word) * 8;
            let dest = self.offset_address(address, offset);
            self.store_word(dest, zero);
        }
    }

    pub fn load_word(&mut self, address: MirVReg) -> MirVReg {
        let dest = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::Load { dest, address });
        dest
    }

    pub fn store_word(&mut self, address: MirVReg, value: MirVReg) {
        self.emit(MirInstr::Store { address, value });
    }

    pub fn storage_vreg(&mut self, storage: Storage) -> MirVReg {
        match storage {
            Storage::Reg(vreg) => vreg,
            Storage::Slot(slot) => {
                let address = self.slot_address(slot);
                self.load_word(address)
            }
        }
    }

    pub fn zero_slots(&mut self) {
        let count = self.slots.len();
        for index in 0..count {
            let words = self.slots.get(index).map_or(0, |slot| slot.words);
            let address = self.slot_address(MirSlotId::new(index));
            self.zero_at(address, words);
        }
    }

    pub fn emit_into(&mut self, dest: RegId, build: impl FnOnce(&mut Self, MirVReg)) {
        let storage = self.storage(dest);
        match storage {
            Storage::Reg(vreg) => build(self, vreg),
            Storage::Slot(slot) => {
                let ty = self.reg_type(dest);
                let temp = self.alloc_vreg(ty);
                build(self, temp);
                let address = self.slot_address(slot);
                self.emit(MirInstr::Store {
                    address,
                    value: temp,
                });
            }
        }
    }

    pub fn copy_from_address(&mut self, dest: Storage, address: MirVReg, words: u32) {
        match dest {
            Storage::Reg(vreg) => {
                self.emit(MirInstr::Load {
                    dest: vreg,
                    address,
                });
            }
            Storage::Slot(slot) => {
                let dest_address = self.slot_address(slot);
                for word in 0..words {
                    let offset = i64::from(word) * 8;
                    let source = self.offset_address(address, offset);
                    let dest_offset = self.offset_address(dest_address, offset);
                    let value = self.load_word(source);
                    self.store_word(dest_offset, value);
                }
            }
        }
    }

    pub fn store_value_at(&mut self, address: MirVReg, value: Storage, words: u32) {
        match value {
            Storage::Reg(vreg) => {
                self.store_word(address, vreg);
            }
            Storage::Slot(slot) => {
                let source_address = self.slot_address(slot);
                for word in 0..words {
                    let offset = i64::from(word) * 8;
                    let source = self.offset_address(source_address, offset);
                    let dest = self.offset_address(address, offset);
                    let value = self.load_word(source);
                    self.store_word(dest, value);
                }
            }
        }
    }

    pub fn copy_storage(&mut self, dest: Storage, source: Storage, ty: &Ty) {
        let words = self.layouts.words_of(ty);
        if self.layouts.is_aggregate(ty) {
            let source_address = match source {
                Storage::Slot(slot) => self.slot_address(slot),
                Storage::Reg(vreg) => vreg,
            };
            self.copy_from_address(dest, source_address, words);
            return;
        }
        let source = self.storage_vreg(source);
        match dest {
            Storage::Reg(vreg) => {
                self.emit(MirInstr::Copy { dest: vreg, source });
            }
            Storage::Slot(slot) => {
                let address = self.slot_address(slot);
                self.store_value_at(address, Storage::Reg(source), words);
            }
        }
    }

    pub fn place_address(&mut self, place: &Place) -> Option<(MirVReg, Ty)> {
        let (mut address, mut ty) = match place.root {
            PlaceRoot::Reg(reg) => {
                let ty = self.reg_type(reg);
                let storage = self.storage(reg);
                match storage {
                    Storage::Slot(slot) => (self.slot_address(slot), ty),
                    Storage::Reg(_) if place.path.is_empty() => {
                        self.error(
                            "E0701",
                            "scalar placeholder has no address".to_owned(),
                            ByteSpan::saturating_new(0, 0),
                        );
                        return None;
                    }
                    Storage::Reg(vreg) => (vreg, ty),
                }
            }
            PlaceRoot::Deref(reg) => {
                let ty = self.reg_type(reg);
                let inner = match ty {
                    Ty::Ref(inner) | Ty::MutRef(inner) => *inner,
                    _ => Ty::Any,
                };
                (self.reg_vreg(reg), inner)
            }
            PlaceRoot::Global(global) => {
                let ty = self.global_types.get(&global).cloned().unwrap_or(Ty::Any);
                (self.global_address(global), ty)
            }
        };
        for projection in &place.path {
            match projection {
                Projection::Field(index) => {
                    let Ty::Named(def) = ty.clone() else {
                        self.error(
                            "E0701",
                            "field projection applied to a non-struct value".to_owned(),
                            ByteSpan::saturating_new(0, 0),
                        );
                        return None;
                    };
                    let layout = self.layouts.field(def, *index).cloned()?;
                    address = self.offset_address(address, i64::from(layout.offset_words) * 8);
                    ty = layout.ty;
                }
                Projection::Index(index_reg) => {
                    let (next, element) = self.index_address(&ty, address, *index_reg)?;
                    address = next;
                    ty = element;
                }
            }
        }
        Some((address, ty))
    }

    pub fn lower_load_place(&mut self, place: &Place, dest: RegId) {
        if let PlaceRoot::Reg(reg) = place.root
            && place.path.is_empty()
            && let Storage::Reg(source) = self.storage(reg)
        {
            let dest_reg = self.reg_vreg(dest);
            self.emit(MirInstr::Copy {
                dest: dest_reg,
                source,
            });
            return;
        }
        let Some((address, ty)) = self.place_address(place) else {
            return;
        };
        let dest_storage = self.storage(dest);
        let words = self.layouts.words_of(&ty);
        self.copy_from_address(dest_storage, address, words);
    }

    pub fn lower_store_place(&mut self, place: &Place, value: RegId) {
        if let PlaceRoot::Reg(reg) = place.root
            && place.path.is_empty()
            && let Storage::Reg(dest) = self.storage(reg)
        {
            let source = self.storage_vreg(self.storage(value));
            self.emit(MirInstr::Copy { dest, source });
            return;
        }
        let Some((address, _ty)) = self.place_address(place) else {
            return;
        };
        let value_ty = self.reg_type(value);
        let words = self.layouts.words_of(&value_ty);
        let storage = self.storage(value);
        self.store_value_at(address, storage, words);
    }

    pub fn lower_load_global(&mut self, global: GlobalId, dest: RegId) {
        let address = self.global_address(global);
        let ty = self.global_types.get(&global).cloned().unwrap_or(Ty::Any);
        let words = self.layouts.words_of(&ty);
        let storage = self.storage(dest);
        self.copy_from_address(storage, address, words);
    }

    pub fn lower_store_global(&mut self, global: GlobalId, value: RegId) {
        let address = self.global_address(global);
        let ty = self.reg_type(value);
        let words = self.layouts.words_of(&ty);
        let storage = self.storage(value);
        self.store_value_at(address, storage, words);
    }
}
