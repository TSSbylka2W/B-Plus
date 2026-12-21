use super::{Lowerer, Storage};
use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr};
use bpc_bir::{Place, RegId};
use bpc_diagnostics::ByteSpan;
use bpc_typecheck::{IntKind, Ty};

impl Lowerer<'_> {
    pub fn lower_slice(&mut self, dest: RegId, place: &Place, length: u64) {
        let Some((source, _)) = self.place_address(place) else {
            return;
        };
        let Storage::Slot(slot) = self.storage(dest) else {
            return;
        };
        let base = self.slot_address(slot);
        self.store_word(base, source);
        let len = self.const_value(length);
        let length_address = self.offset_address(base, 8);
        self.store_word(length_address, len);
    }

    fn const_value(&mut self, value: u64) -> MirVReg {
        let dest = self.alloc_vreg(Ty::Int(IntKind::U64));
        self.emit(MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        });
        dest
    }

    pub fn index_address(
        &mut self,
        ty: &Ty,
        address: MirVReg,
        index_reg: RegId,
        proven: bool,
    ) -> Option<(MirVReg, Ty)> {
        let (element, array_length) = match ty {
            Ty::Array { length, element } => ((**element).clone(), Some(*length)),
            Ty::Ptr(element) => ((**element).clone(), None),
            _ => {
                self.error(
                    "E0701",
                    "index projection applied to a non-array value".to_owned(),
                    ByteSpan::saturating_new(0, 0),
                );
                return None;
            }
        };
        let scale = u32::try_from(self.layouts.size_of(&element)).unwrap_or(u32::MAX);
        let index = self.reg_vreg(index_reg);
        let Some(length) = array_length else {
            let address = self.indexed_address(address, index, scale);
            return Some((address, element));
        };
        let (base, bound) = if let Some(bound) = length {
            (address, self.const_value(bound))
        } else {
            let pointer = self.load_word(address);
            let length_address = self.offset_address(address, 8);
            let bound = self.load_word(length_address);
            (pointer, bound)
        };
        let proven = proven
            || self.bounded_addr.get(&address).copied().is_some_and(|min| {
                self.const_vregs
                    .get(&index)
                    .is_some_and(|value| *value < min)
            });
        if !proven {
            self.emit(MirInstr::BoundsCheck {
                index,
                length: bound,
            });
        }
        let address = self.indexed_address(base, index, scale);
        Some((address, element))
    }
}
