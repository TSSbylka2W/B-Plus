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
            MirInstr::VectorSimd {
                dest,
                kind,
                left,
                right,
                ty,
            } => self.exec_vector_simd(*dest, *kind, *left, *right, ty, regs),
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
            let result = if element.is_float() {
                apply_float(op, left_bits, right_bits, element)?
            } else {
                apply(op, left_bits, right_bits)?
            };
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
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(VmError::new("vector operation on non-vector type"));
        };
        let total = vector_bytes(ty)?;
        let dest = reg(regs, dest)?;
        let source = self.memory.read_bytes(reg(regs, operand)?, total)?;
        let output: Vec<u8> = match (op, element.is_float()) {
            (UnaryOp::BitNot, false) => source.into_iter().map(|byte| !byte).collect(),
            (UnaryOp::Negate, true) => flip_sign_bits(&source, element, usize::from(lanes))?,
            _ => return Err(VmError::new("unsupported vector unary operator")),
        };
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
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(VmError::new("vector operation on non-vector type"));
        };
        let total = vector_bytes(ty)?;
        let width = usize::try_from(element.size()).map_err(|_| VmError::new("vector width"))?;
        let left_bytes = self.memory.read_bytes(reg(regs, left)?, total)?;
        let right_bytes = self.memory.read_bytes(reg(regs, right)?, total)?;
        let all_lanes = |predicate: fn(Option<std::cmp::Ordering>) -> bool| {
            (0..usize::from(lanes)).all(|lane| {
                let start = lane.saturating_mul(width);
                let left_bits = decode_lane(&left_bytes, start, width);
                let right_bits = decode_lane(&right_bytes, start, width);
                predicate(compare_lane(element, left_bits, right_bits))
            })
        };
        let equal = || all_lanes(|ordering| ordering == Some(std::cmp::Ordering::Equal));
        let value = match op {
            BinaryOp::Equal => equal(),
            BinaryOp::NotEqual => !equal(),
            BinaryOp::Less => all_lanes(|ordering| ordering == Some(std::cmp::Ordering::Less)),
            BinaryOp::LessEqual => all_lanes(|ordering| {
                matches!(
                    ordering,
                    Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
                )
            }),
            BinaryOp::Greater => {
                all_lanes(|ordering| ordering == Some(std::cmp::Ordering::Greater))
            }
            BinaryOp::GreaterEqual => all_lanes(|ordering| {
                matches!(
                    ordering,
                    Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
                )
            }),
            _ => return Err(VmError::new("unsupported vector comparison operator")),
        };
        set(regs, dest, u64::from(value))
    }
}

fn compare_lane(
    element: bpc_typecheck::VectorElement,
    left: u64,
    right: u64,
) -> Option<std::cmp::Ordering> {
    use crate::exec_simd::{lane_bits, low_u32, signed_value};
    use bpc_typecheck::VectorElement;
    match element {
        VectorElement::F32 => {
            let left = f32::from_bits(low_u32(left));
            let right = f32::from_bits(low_u32(right));
            left.partial_cmp(&right)
        }
        VectorElement::F64 => f64::from_bits(left).partial_cmp(&f64::from_bits(right)),
        VectorElement::Int(kind) => {
            let bits = lane_bits(element);
            if kind.is_signed() {
                Some(signed_value(left, bits).cmp(&signed_value(right, bits)))
            } else {
                let mask = if bits >= 64 {
                    u64::MAX
                } else {
                    (1_u64 << bits) - 1
                };
                Some((left & mask).cmp(&(right & mask)))
            }
        }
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

fn apply_float(
    op: BinaryOp,
    left: u64,
    right: u64,
    element: bpc_typecheck::VectorElement,
) -> Result<u64, VmError> {
    match element {
        bpc_typecheck::VectorElement::F32 => {
            let a = f32::from_bits(
                u32::try_from(left).map_err(|_| VmError::new("f32 vector lane width"))?,
            );
            let b = f32::from_bits(
                u32::try_from(right).map_err(|_| VmError::new("f32 vector lane width"))?,
            );
            let result = match op {
                BinaryOp::Add => a + b,
                BinaryOp::Subtract => a - b,
                BinaryOp::Multiply => a * b,
                BinaryOp::Divide => a / b,
                _ => return Err(VmError::new("unsupported vector operator")),
            };
            Ok(u64::from(result.to_bits()))
        }
        bpc_typecheck::VectorElement::F64 => {
            let a = f64::from_bits(left);
            let b = f64::from_bits(right);
            let result = match op {
                BinaryOp::Add => a + b,
                BinaryOp::Subtract => a - b,
                BinaryOp::Multiply => a * b,
                BinaryOp::Divide => a / b,
                _ => return Err(VmError::new("unsupported vector operator")),
            };
            Ok(result.to_bits())
        }
        bpc_typecheck::VectorElement::Int(_) => Err(VmError::new("integer vector float operation")),
    }
}

fn flip_sign_bits(
    source: &[u8],
    element: bpc_typecheck::VectorElement,
    lanes: usize,
) -> Result<Vec<u8>, VmError> {
    let width = usize::try_from(element.size()).map_err(|_| VmError::new("vector width"))?;
    let sign_mask: u64 = match element {
        bpc_typecheck::VectorElement::F32 => 0x8000_0000,
        bpc_typecheck::VectorElement::F64 => 0x8000_0000_0000_0000,
        bpc_typecheck::VectorElement::Int(_) => {
            return Err(VmError::new("unsupported vector unary operator"));
        }
    };
    let mut output = source.to_vec();
    for lane in 0..lanes {
        let start = lane.saturating_mul(width);
        let bits = decode_lane(source, start, width) ^ sign_mask;
        let bytes = bits.to_le_bytes();
        if let Some(slot) = output.get_mut(start..start.saturating_add(width)) {
            slot.copy_from_slice(&bytes[..width]);
        }
    }
    Ok(output)
}
