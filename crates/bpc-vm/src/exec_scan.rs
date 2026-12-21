use crate::error::VmError;
use crate::exec::Vm;
use crate::value::{reg, set};
use bpc_mir::MirInstr;
use bpc_typecheck::Ty;

fn scanner_bytes(ty: &Ty) -> Result<usize, VmError> {
    match ty.fixed_bytes() {
        Some(16) => Ok(16),
        Some(32) => Ok(32),
        _ => Err(VmError::new("scanner operation requires 16 or 32 bytes")),
    }
}

impl Vm<'_> {
    pub fn exec_simd(&mut self, instr: &MirInstr, regs: &mut [u64]) -> Result<(), VmError> {
        match instr {
            MirInstr::ScanEq { .. } | MirInstr::ShuffleLut { .. } => self.exec_scan(instr, regs),
            _ => self.exec_vector(instr, regs),
        }
    }

    pub fn exec_scan(&mut self, instr: &MirInstr, regs: &mut [u64]) -> Result<(), VmError> {
        match instr {
            MirInstr::ScanEq {
                dest,
                source,
                byte,
                ty,
            } => {
                let width = scanner_bytes(ty)?;
                let address = reg(regs, *source)?;
                let target = (reg(regs, *byte)? & 0xFF) as u8;
                let bytes = self.memory.read_bytes(address, width)?;
                let mut mask = 0_u64;
                for (index, value) in bytes.iter().enumerate() {
                    if *value == target {
                        mask |= 1_u64 << index;
                    }
                }
                set(regs, *dest, mask)
            }
            MirInstr::ShuffleLut {
                dest,
                data,
                table,
                ty,
            } => {
                let width = scanner_bytes(ty)?;
                let data_bytes = self.memory.read_bytes(reg(regs, *data)?, width)?;
                let table_bytes = self.memory.read_bytes(reg(regs, *table)?, width)?;
                let mut output = vec![0_u8; width];
                for (index, value) in data_bytes.iter().enumerate() {
                    let source = if value & 0x80 != 0 {
                        None
                    } else {
                        let lane = index & !0x0F;
                        table_bytes.get(lane | usize::from(value & 0x0F)).copied()
                    };
                    output[index] = source.unwrap_or(0);
                }
                self.memory.write_bytes(reg(regs, *dest)?, &output)
            }
            _ => Err(VmError::new("non-scanner instruction in scanner executor")),
        }
    }
}
