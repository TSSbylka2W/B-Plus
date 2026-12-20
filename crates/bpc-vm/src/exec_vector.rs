use crate::error::VmError;
use crate::exec::Vm;
use crate::value::reg;
use bpc_mir::MirInstr;
use bpc_parser::ast::BinaryOp;

impl Vm<'_> {
    pub fn exec_vector(&mut self, instr: &MirInstr, regs: &[u64]) -> Result<(), VmError> {
        let MirInstr::VectorBinary {
            dest,
            op,
            left,
            right,
            ty,
        } = instr
        else {
            return Err(VmError::new("non-vector instruction in vector executor"));
        };
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(VmError::new("vector operation on non-vector type"));
        };
        let dest = reg(regs, *dest)?;
        let left = reg(regs, *left)?;
        let right = reg(regs, *right)?;
        let width = usize::try_from(element.size()).map_err(|_| VmError::new("vector width"))?;
        let lanes = usize::from(lanes);
        let total = width
            .checked_mul(lanes)
            .ok_or_else(|| VmError::new("vector size overflow"))?;
        let left_bytes = self.memory.read_bytes(left, total)?;
        let right_bytes = self.memory.read_bytes(right, total)?;
        let mut output = vec![0_u8; total];
        for lane in 0..lanes {
            let start = lane.saturating_mul(width);
            let left_bits = decode_lane(&left_bytes, start, width);
            let right_bits = decode_lane(&right_bytes, start, width);
            let result = apply(*op, left_bits, right_bits)?;
            let bytes = result.to_le_bytes();
            if let Some(slot) = output.get_mut(start..start.saturating_add(width)) {
                slot.copy_from_slice(&bytes[..width]);
            }
        }
        self.memory.write_bytes(dest, &output)
    }
}

fn decode_lane(bytes: &[u8], start: usize, width: usize) -> u64 {
    let mut buffer = [0_u8; 8];
    let end = start.saturating_add(width).min(bytes.len());
    if let Some(slice) = bytes.get(start..end) {
        buffer[..slice.len()].copy_from_slice(slice);
    }
    u64::from_le_bytes(buffer)
}

fn apply(op: BinaryOp, left: u64, right: u64) -> Result<u64, VmError> {
    match op {
        BinaryOp::Add => Ok(left.wrapping_add(right)),
        BinaryOp::Subtract => Ok(left.wrapping_sub(right)),
        BinaryOp::BitAnd => Ok(left & right),
        BinaryOp::BitOr => Ok(left | right),
        BinaryOp::BitXor => Ok(left ^ right),
        _ => Err(VmError::new("unsupported vector operator")),
    }
}
