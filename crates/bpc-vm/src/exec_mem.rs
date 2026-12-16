use crate::error::VmError;
use crate::exec::Vm;
use crate::value::{reg, set};
use bpc_hir::FunctionId;
use bpc_mir::{MirInstr, MirVReg};
use bpc_typecheck::Ty;

impl Vm<'_> {
    pub fn call_instr(
        &mut self,
        regs: &mut [u64],
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) -> Result<(), VmError> {
        let callee = reg(regs, callee)?;
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(reg(regs, *arg)?);
        }
        let sret = sret.map(|item| reg(regs, item)).transpose()?;
        let id = FunctionId::new(usize::try_from(callee).unwrap_or(usize::MAX));
        if let Some(result) = self.builtin(id, &values)? {
            if let Some(dest) = dest {
                set(regs, dest, result)?;
            }
        } else {
            let result = self.call(id, &values, sret)?;
            if let (Some(dest), Some(value)) = (dest, result) {
                set(regs, dest, value)?;
            }
        }
        Ok(())
    }

    pub fn exec_memory(&mut self, instr: &MirInstr, regs: &mut [u64]) -> Result<(), VmError> {
        match instr {
            MirInstr::Load { dest, address, ty } => {
                let address = reg(regs, *address)?;
                let value = self.memory.load_typed(address, ty, false)?;
                set(regs, *dest, value)
            }
            MirInstr::LoadBe {
                dest,
                address,
                kind,
            } => {
                let address = reg(regs, *address)?;
                let value = self.memory.load_typed(address, &Ty::Int(*kind), true)?;
                set(regs, *dest, value)
            }
            MirInstr::Store { address, value, ty } => {
                let address = reg(regs, *address)?;
                let value = reg(regs, *value)?;
                self.memory.store_typed(address, value, ty, false)
            }
            MirInstr::StoreBe {
                address,
                value,
                kind,
            } => {
                let address = reg(regs, *address)?;
                let value = reg(regs, *value)?;
                self.memory
                    .store_typed(address, value, &Ty::Int(*kind), true)
            }
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => {
                let dest = reg(regs, *dest)?;
                let source = reg(regs, *source)?;
                let count =
                    usize::try_from(*bytes).map_err(|_| VmError::new("copy size overflow"))?;
                self.memory.copy_bytes(dest, source, count)
            }
            MirInstr::Zero { address, bytes } => {
                let address = reg(regs, *address)?;
                let count =
                    usize::try_from(*bytes).map_err(|_| VmError::new("zero size overflow"))?;
                self.memory.zero_bytes(address, count)
            }
            _ => Err(VmError::new("non-memory instruction in memory executor")),
        }
    }
}
