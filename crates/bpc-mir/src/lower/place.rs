use super::{Lowerer, Storage};
use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirInstr, MirSlot, MirVRegInfo};
use bpc_bir::{BirReg, Place, PlaceRoot, Projection, RegId};
use bpc_diagnostics::ByteSpan;
use bpc_hir::GlobalId;
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn alloc_vreg(&mut self, ty: Ty) -> MirVReg {
        self.alloc_vreg_qualified(ty, false, false)
    }
    pub fn alloc_vreg_qualified(&mut self, ty: Ty, unique: bool, disjoint: bool) -> MirVReg {
        self.vregs.push(MirVRegInfo {
            ty,
            unique,
            disjoint,
        });
        MirVReg::new(self.vregs.len().saturating_sub(1))
    }
    pub fn alloc_slot_qualified(
        &mut self,
        bytes: u64,
        align: u64,
        unique: bool,
        disjoint: bool,
    ) -> MirSlotId {
        let bytes = u32::try_from(bytes.max(1)).unwrap_or(u32::MAX);
        let align = u32::try_from(align.max(1)).unwrap_or(1);
        let align = if bytes >= 32 { align.max(64) } else { align };
        self.slots.push(MirSlot {
            bytes,
            align,
            unique,
            disjoint,
        });
        MirSlotId::new(self.slots.len().saturating_sub(1))
    }
    pub(super) fn allocate_storage(&mut self, reg: &BirReg, promoted: bool) -> Storage {
        if self.layouts.is_aggregate(&reg.ty) || promoted {
            let bytes = self.layouts.size_of(&reg.ty);
            let align = self.layouts.align_of(&reg.ty).max(u64::from(reg.align));
            Storage::Slot(self.alloc_slot_qualified(bytes, align, reg.unique, reg.disjoint))
        } else {
            Storage::Reg(self.alloc_vreg_qualified(reg.ty.clone(), reg.unique, reg.disjoint))
        }
    }
    pub fn place_address(&mut self, place: &Place) -> Option<(MirVReg, Ty)> {
        let (mut address, mut ty) = self.place_root(place)?;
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
                    let offset = i64::try_from(layout.offset).unwrap_or(i64::MAX);
                    address = self.offset_address(address, offset);
                    ty = layout.ty;
                }
                Projection::EnumField { variant, field } => {
                    let Ty::Named(def) = ty.clone() else {
                        self.error(
                            "E0701",
                            "enum payload projection applied to a non-enum value".to_owned(),
                            ByteSpan::saturating_new(0, 0),
                        );
                        return None;
                    };
                    let Some(layout) = self.layouts.enum_field(def, *variant, *field).cloned()
                    else {
                        self.error(
                            "E0701",
                            "enum payload field has no layout".to_owned(),
                            ByteSpan::saturating_new(0, 0),
                        );
                        return None;
                    };
                    let offset = i64::try_from(layout.offset).unwrap_or(i64::MAX);
                    address = self.offset_address(address, offset);
                    ty = layout.ty;
                }
                Projection::Index { index, proven } => {
                    let (next, element) = self.index_address(&ty, address, *index, *proven)?;
                    address = next;
                    ty = element;
                }
            }
        }
        Some((address, ty))
    }

    fn place_root(&mut self, place: &Place) -> Option<(MirVReg, Ty)> {
        match place.root {
            PlaceRoot::Reg(reg) => {
                let ty = self.reg_type(reg);
                let storage = self.storage(reg);
                match storage {
                    Storage::Slot(slot) => {
                        let address = self.slot_address(slot);
                        if let Some(min) = self.bounded_slots.get(&slot).copied() {
                            self.bounded_addr.insert(address, min);
                        }
                        Some((address, ty))
                    }
                    Storage::Reg(_) if place.path.is_empty() => {
                        self.error(
                            "E0701",
                            "scalar placeholder has no address".to_owned(),
                            ByteSpan::saturating_new(0, 0),
                        );
                        None
                    }
                    Storage::Reg(vreg) => Some((vreg, ty)),
                }
            }
            PlaceRoot::Deref(reg) => {
                let ty = self.reg_type(reg);
                let inner = match ty {
                    Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => *inner,
                    _ => Ty::Any,
                };
                Some((self.reg_vreg(reg), inner))
            }
            PlaceRoot::Global(global) => {
                let ty = self.global_types.get(&global).cloned().unwrap_or(Ty::Any);
                Some((self.global_address(global), ty))
            }
        }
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
        self.copy_from_address(dest_storage, address, &ty);
    }

    pub fn lower_store_place(&mut self, place: &Place, value: RegId) {
        if let PlaceRoot::Reg(reg) = place.root
            && place.path.is_empty()
            && let Storage::Reg(dest) = self.storage(reg)
        {
            let ty = self.reg_type(value);
            let source = self.storage_vreg(self.storage(value), &ty);
            self.emit(MirInstr::Copy { dest, source });
            return;
        }
        let Some((address, _ty)) = self.place_address(place) else {
            return;
        };
        let value_ty = self.reg_type(value);
        let storage = self.storage(value);
        self.store_value_at(address, storage, &value_ty);
    }

    pub fn lower_load_global(&mut self, global: GlobalId, dest: RegId) {
        let address = self.global_address(global);
        let ty = self.global_types.get(&global).cloned().unwrap_or(Ty::Any);
        let storage = self.storage(dest);
        self.copy_from_address(storage, address, &ty);
    }

    pub fn lower_store_global(&mut self, global: GlobalId, value: RegId) {
        let address = self.global_address(global);
        let ty = self.reg_type(value);
        let storage = self.storage(value);
        self.store_value_at(address, storage, &ty);
    }
}
