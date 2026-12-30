use crate::error::VmError;
use crate::exec::Vm;
use crate::value::{reg, set};
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::{Ty, VectorElement};

pub fn decode_lane(bytes: &[u8], start: usize, width: usize) -> u64 {
    let mut buffer = [0_u8; 8];
    let end = start.saturating_add(width).min(bytes.len());
    if let Some(slice) = bytes.get(start..end) {
        buffer[..slice.len()].copy_from_slice(slice);
    }
    u64::from_le_bytes(buffer)
}

pub fn store_lane(output: &mut [u8], start: usize, width: usize, value: u64) {
    let bytes = value.to_le_bytes();
    if let Some(slot) = output.get_mut(start..start.saturating_add(width)) {
        let count = slot.len().min(width).min(bytes.len());
        if let (Some(slot), Some(bytes)) = (slot.get_mut(..count), bytes.get(..count)) {
            slot.copy_from_slice(bytes);
        }
    }
}

fn lane_mask(bits: u32) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        (1_u64 << bits) - 1
    }
}

pub fn low_u32(raw: u64) -> u32 {
    u32::try_from(raw & 0xffff_ffff).unwrap_or(0)
}

pub fn signed_value(raw: u64, bits: u32) -> i64 {
    if bits >= 64 {
        raw.cast_signed()
    } else {
        let shift = 64 - bits;
        ((raw & lane_mask(bits)) << shift).cast_signed() >> shift
    }
}

pub fn lane_bits(element: VectorElement) -> u32 {
    u32::try_from(element.size().saturating_mul(8)).unwrap_or(64)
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

fn float_pair(element: VectorElement, left: u64, right: u64) -> (f64, f64) {
    match element {
        VectorElement::F32 => (
            f64::from(f32::from_bits(low_u32(left))),
            f64::from(f32::from_bits(low_u32(right))),
        ),
        _ => (f64::from_bits(left), f64::from_bits(right)),
    }
}

fn max_lane(element: VectorElement, left: u64, right: u64) -> u64 {
    let bits = lane_bits(element);
    match element {
        VectorElement::F32 | VectorElement::F64 => {
            let (left_float, right_float) = float_pair(element, left, right);
            if right_float > left_float {
                right
            } else {
                left
            }
        }
        VectorElement::Int(kind) if kind.is_signed() => {
            let left_value = signed_value(left, bits);
            let right_value = signed_value(right, bits);
            (left_value.max(right_value).cast_unsigned()) & lane_mask(bits)
        }
        VectorElement::Int(_) => {
            let left_value = left & lane_mask(bits);
            let right_value = right & lane_mask(bits);
            left_value.max(right_value) & lane_mask(bits)
        }
    }
}

fn equal_lane(element: VectorElement, left: u64, right: u64) -> bool {
    match element {
        VectorElement::F32 | VectorElement::F64 => {
            let (left_float, right_float) = float_pair(element, left, right);
            left_float.partial_cmp(&right_float) == Some(std::cmp::Ordering::Equal)
        }
        VectorElement::Int(_) => {
            let bits = lane_bits(element);
            (left & lane_mask(bits)) == (right & lane_mask(bits))
        }
    }
}

fn saturated(element: VectorElement, left: u64, right: u64, add: bool) -> u64 {
    let VectorElement::Int(kind) = element else {
        return 0;
    };
    let bits = lane_bits(element).max(1);
    let signed = kind.is_signed();
    let (low, high) = if signed {
        let half = 1_i128 << (bits - 1);
        (-half, half - 1)
    } else {
        (0, i128::from(lane_mask(bits)))
    };
    let left_value = if signed {
        i128::from(signed_value(left, bits))
    } else {
        i128::from(left & lane_mask(bits))
    };
    let right_value = if signed {
        i128::from(signed_value(right, bits))
    } else {
        i128::from(right & lane_mask(bits))
    };
    let raw = if add {
        left_value.saturating_add(right_value)
    } else {
        left_value.saturating_sub(right_value)
    };
    let clamped = raw.clamp(low, high);
    u64::try_from(clamped).unwrap_or(0) & lane_mask(bits)
}

fn lane_result(kind: VectorSimdKind, element: VectorElement, left: u64, right: u64) -> u64 {
    match kind {
        VectorSimdKind::Max | VectorSimdKind::ReduceMax => max_lane(element, left, right),
        VectorSimdKind::SaturatingAdd => saturated(element, left, right, true),
        VectorSimdKind::SaturatingSubtract => saturated(element, left, right, false),
        VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => galois(kind, left, right),
        VectorSimdKind::Cmpeq => {
            let bits = lane_bits(element);
            if equal_lane(element, left, right) {
                lane_mask(bits)
            } else {
                0
            }
        }
        VectorSimdKind::Movemask => (left >> (lane_bits(element).saturating_sub(1))) & 1,
    }
}

fn scalar_bits(element: VectorElement, raw: u64) -> u64 {
    match element {
        VectorElement::F32 => f64::from(f32::from_bits(low_u32(raw))).to_bits(),
        VectorElement::F64 => raw,
        VectorElement::Int(kind) if kind.is_signed() => {
            signed_value(raw, lane_bits(element)).cast_unsigned()
        }
        VectorElement::Int(_) => raw & lane_mask(lane_bits(element)),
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
        let count = usize::from(lanes);
        let total = width
            .checked_mul(count)
            .ok_or_else(|| VmError::new("vector size overflow"))?;
        let left_bytes = self.memory.read_bytes(reg(regs, left)?, total)?;
        if kind == VectorSimdKind::Movemask {
            let mut mask = 0_u64;
            for lane in 0..count {
                if lane >= 64 {
                    break;
                }
                let lane_value = decode_lane(&left_bytes, lane.saturating_mul(width), width);
                let bit = (lane_value >> (lane_bits(element).saturating_sub(1))) & 1;
                mask |= bit << lane;
            }
            return set(regs, dest, mask);
        }
        if kind == VectorSimdKind::ReduceMax {
            let mut best = decode_lane(&left_bytes, 0, width);
            for lane in 1..count {
                let bits = decode_lane(&left_bytes, lane.saturating_mul(width), width);
                best = max_lane(element, best, bits);
            }
            return set(regs, dest, scalar_bits(element, best));
        }
        let right_bytes = self.memory.read_bytes(reg(regs, right)?, total)?;
        let mut output = vec![0_u8; total];
        for lane in 0..count {
            let start = lane.saturating_mul(width);
            let left_bits = decode_lane(&left_bytes, start, width);
            let right_bits = decode_lane(&right_bytes, start, width);
            let result = lane_result(kind, element, left_bits, right_bits);
            store_lane(&mut output, start, width, result);
        }
        let destination = reg(regs, dest)?;
        self.memory.write_bytes(destination, &output)?;
        set(regs, dest, destination)
    }
}
