use crate::error::VmError;
use crate::exec::Vm;
use crate::value::{reg, set};
use bpc_mir::MirInstr;
use bpc_parser::ast::{BinaryOp, UnaryOp};

impl Vm<'_> {
    pub fn exec_vector(&mut self, instr: &MirInstr, regs: &mut [u64]) -> Result<(), VmError> {
        match instr {
            MirInstr::VectorBinary {
                dest,
                op,
                left,
                right,
                ty,
            } => self.exec_vector_binary(*dest, *op, *left, *right, ty, regs),
            MirInstr::VectorUnary {
                dest,
                op,
                operand,
                ty,
            } => self.exec_vector_unary(*dest, *op, *operand, ty, regs),
            MirInstr::VectorCompare {
                dest,
                op,
                left,
                right,
                ty,
            } => self.exec_vector_compare(*dest, *op, *left, *right, ty, regs),
            _ => Err(VmError::new("non-vector instruction in vector executor")),
        }
    }

    fn exec_vector_binary(
        &mut self,
        dest: bpc_mir::MirVReg,
        op: BinaryOp,
        left: bpc_mir::MirVReg,
        right: bpc_mir::MirVReg,
        ty: &bpc_typecheck::Ty,
        regs: &[u64],
    ) -> Result<(), VmError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(VmError::new("vector operation on non-vector type"));
        };
        let width = usize::try_from(element.size()).map_err(|_| VmError::new("vector width"))?;
        let lanes = usize::from(lanes);
        let total = width
            .checked_mul(lanes)
            .ok_or_else(|| VmError::new("vector size overflow"))?;
        let dest = reg(regs, dest)?;
        let left_bytes = self.memory.read_bytes(reg(regs, left)?, total)?;
        let right_bytes = self.memory.read_bytes(reg(regs, right)?, total)?;
        let mut output = vec![0_u8; total];
        for lane in 0..lanes {
            let start = lane.saturating_mul(width);
            let left_bits = decode_lane(&left_bytes, start, width);
            let right_bits = decode_lane(&right_bytes, start, width);
            let result = apply(op, left_bits, right_bits)?;
            let bytes = result.to_le_bytes();
            if let Some(slot) = output.get_mut(start..start.saturating_add(width)) {
                slot.copy_from_slice(&bytes[..width]);
            }
        }
        self.memory.write_bytes(dest, &output)
    }

    fn exec_vector_unary(
        &mut self,
        dest: bpc_mir::MirVReg,
        op: UnaryOp,
        operand: bpc_mir::MirVReg,
        ty: &bpc_typecheck::Ty,
        regs: &[u64],
    ) -> Result<(), VmError> {
        if op != UnaryOp::BitNot {
            return Err(VmError::new("unsupported vector unary operator"));
        }
        let total = vector_bytes(ty)?;
        let dest = reg(regs, dest)?;
        let source = self.memory.read_bytes(reg(regs, operand)?, total)?;
        let output: Vec<u8> = source.into_iter().map(|byte| !byte).collect();
        self.memory.write_bytes(dest, &output)
    }

    fn exec_vector_compare(
        &mut self,
        dest: bpc_mir::MirVReg,
        op: BinaryOp,
        left: bpc_mir::MirVReg,
        right: bpc_mir::MirVReg,
        ty: &bpc_typecheck::Ty,
        regs: &mut [u64],
    ) -> Result<(), VmError> {
        let total = vector_bytes(ty)?;
        let left_bytes = self.memory.read_bytes(reg(regs, left)?, total)?;
        let right_bytes = self.memory.read_bytes(reg(regs, right)?, total)?;
        let equal = left_bytes == right_bytes;
        let value = match op {
            BinaryOp::Equal => equal,
            BinaryOp::NotEqual => !equal,
            _ => return Err(VmError::new("unsupported vector comparison operator")),
        };
        set(regs, dest, u64::from(value))
    }
}

fn vector_bytes(ty: &bpc_typecheck::Ty) -> Result<usize, VmError> {
    let Some((element, lanes)) = ty.vector_parts() else {
        return Err(VmError::new("vector operation on non-vector type"));
    };
    let width = usize::try_from(element.size()).map_err(|_| VmError::new("vector width"))?;
    usize::from(lanes)
        .checked_mul(width)
        .ok_or_else(|| VmError::new("vector size overflow"))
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
