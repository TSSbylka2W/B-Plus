use crate::error::VmError;
use crate::exec::Vm;
use crate::value::{reg, set};
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::{Ty, VectorElement};

fn decode_lane(bytes: &[u8], start: usize, width: usize) -> u64 {
    let mut buffer = [0_u8; 8];
    let end = start.saturating_add(width).min(bytes.len());
    if let Some(slice) = bytes.get(start..end) {
        buffer[..slice.len()].copy_from_slice(slice);
    }
    u64::from_le_bytes(buffer)
}

fn galois(op: VectorSimdKind, left: u64, right: u64) -> u64 {
    let (Ok(left), Ok(right)) = (u32::try_from(left), u32::try_from(right)) else {
        return 0;
    };
    let raw = if op == VectorSimdKind::GaloisAdd {
        left.wrapping_add(right)
    } else {
        left.wrapping_sub(right)
    };
    let folded = (raw & 0x7fff_ffff) + (raw >> 31);
    u64::from(folded)
}

fn max_lane(element: VectorElement, left: u64, right: u64) -> u64 {
    let signed = element.int_kind().is_some_and(|kind| kind.is_signed());
    let (Ok(left), Ok(right)) = (u32::try_from(left), u32::try_from(right)) else {
        return 0;
    };
    if signed {
        let left = left.cast_signed();
        let right = right.cast_signed();
        u64::from(left.max(right).cast_unsigned())
    } else {
        u64::from(left.max(right))
    }
}

fn lane_result(
    kind: VectorSimdKind,
    element: VectorElement,
    left: u64,
    right: u64,
) -> Result<u64, VmError> {
    match kind {
        VectorSimdKind::Max => Ok(max_lane(element, left, right)),
        VectorSimdKind::SaturatingAdd => {
            let left = u8::try_from(left).map_err(|_| VmError::new("u8 lane width"))?;
            let right = u8::try_from(right).map_err(|_| VmError::new("u8 lane width"))?;
            Ok(u64::from(left.saturating_add(right)))
        }
        VectorSimdKind::SaturatingSubtract => {
            let left = u8::try_from(left).map_err(|_| VmError::new("u8 lane width"))?;
            let right = u8::try_from(right).map_err(|_| VmError::new("u8 lane width"))?;
            Ok(u64::from(left.saturating_sub(right)))
        }
        VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => Ok(galois(kind, left, right)),
    }
}

impl Vm<'_> {
    pub fn exec_vector_simd(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
        regs: &mut [u64],
    ) -> Result<(), VmError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(VmError::new("simd operation on non-vector type"));
        };
        let width = usize::try_from(element.size()).map_err(|_| VmError::new("vector width"))?;
        let total = width
            .checked_mul(usize::from(lanes))
            .ok_or_else(|| VmError::new("vector size overflow"))?;
        let destination = reg(regs, dest)?;
        let left_bytes = self.memory.read_bytes(reg(regs, left)?, total)?;
        let right_bytes = self.memory.read_bytes(reg(regs, right)?, total)?;
        let mut output = vec![0_u8; total];
        for lane in 0..usize::from(lanes) {
            let start = lane.saturating_mul(width);
            let left_bits = decode_lane(&left_bytes, start, width);
            let right_bits = decode_lane(&right_bytes, start, width);
            let result = lane_result(kind, element, left_bits, right_bits)?;
            let bytes = result.to_le_bytes();
            if let Some(slot) = output.get_mut(start..start.saturating_add(width)) {
                slot.copy_from_slice(&bytes[..width]);
            }
        }
        self.memory.write_bytes(destination, &output)?;
        set(regs, dest, destination)
    }
}
