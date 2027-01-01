use super::{Lowerer, MirInstr, RegId, Storage};
impl Lowerer<'_> {
    pub(crate) fn lower_call(&mut self, dest: RegId, callee: RegId, args: &[RegId]) {
        if let Some(function) = self.simd_builtin_of(callee)
            && self.lower_simd_builtin(function, dest, args)
        {
            return;
        }
        if let Some(function) = self.scan_builtin_of(callee)
            && self.lower_scan_builtin(function, dest, args)
        {
            return;
        }
        let callee_vreg = self.reg_vreg(callee);
        let mut lowered_args = Vec::with_capacity(args.len());
        for arg in args {
            let ty = self.reg_type(*arg);
            let vreg = if self.layouts.is_aggregate(&ty) {
                match self.storage(*arg) {
                    Storage::Reg(vreg) => vreg,
                    Storage::Slot(slot) => self.slot_address(slot),
                }
            } else {
                self.reg_vreg(*arg)
            };
            lowered_args.push(vreg);
        }
        let dest_ty = self.reg_type(dest);
        if self.layouts.is_aggregate(&dest_ty) {
            let sret = match self.storage(dest) {
                Storage::Reg(vreg) => Some(vreg),
                Storage::Slot(slot) => Some(self.slot_address(slot)),
            };
            self.emit(MirInstr::Call {
                dest: None,
                callee: callee_vreg,
                args: lowered_args,
                sret,
            });
            return;
        }
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Call {
                dest: Some(dest),
                callee: callee_vreg,
                args: lowered_args,
                sret: None,
            });
        });
    }
}
