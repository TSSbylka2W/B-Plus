use crate::error::VmError;
use bpc_parser::ast::BinaryOp;
use std::cmp::Ordering;

pub fn float_binary(op: BinaryOp, left: u64, right: u64) -> Result<u64, VmError> {
    let a = f64::from_bits(left);
    let b = f64::from_bits(right);
    let value = match op {
        BinaryOp::Add => (a + b).to_bits(),
        BinaryOp::Subtract => (a - b).to_bits(),
        BinaryOp::Multiply => (a * b).to_bits(),
        BinaryOp::Divide => (a / b).to_bits(),
        BinaryOp::Remainder => (a % b).to_bits(),
        BinaryOp::Equal => u64::from(a.partial_cmp(&b) == Some(Ordering::Equal)),
        BinaryOp::NotEqual => u64::from(a.partial_cmp(&b) != Some(Ordering::Equal)),
        BinaryOp::Less => u64::from(a.partial_cmp(&b) == Some(Ordering::Less)),
        BinaryOp::LessEqual => u64::from(matches!(
            a.partial_cmp(&b),
            Some(Ordering::Less | Ordering::Equal)
        )),
        BinaryOp::Greater => u64::from(a.partial_cmp(&b) == Some(Ordering::Greater)),
        BinaryOp::GreaterEqual => u64::from(matches!(
            a.partial_cmp(&b),
            Some(Ordering::Greater | Ordering::Equal)
        )),
        _ => {
            return Err(VmError::new(
                "unsupported floating-point operator in the VM".to_owned(),
            ));
        }
    };
    Ok(value)
}

pub fn float_negate(value: u64) -> u64 {
    value ^ 0x8000_0000_0000_0000
}

pub fn truncate_float(value: f64) -> u64 {
    let bits = value.to_bits();
    let negative = bits >> 63 != 0;
    let exponent = (bits >> 52) & 0x7ff;
    let fraction = bits & ((1_u64 << 52) - 1);
    if exponent == 0x7ff {
        return i64::MIN.cast_unsigned();
    }
    if exponent <= 1023 {
        return 0;
    }
    let shift = exponent - 1023;
    if shift >= 63 {
        return i64::MIN.cast_unsigned();
    }
    let mantissa = fraction | (1_u64 << 52);
    let magnitude = if shift >= 52 {
        mantissa.wrapping_shl(u32::try_from(shift - 52).unwrap_or(0))
    } else {
        mantissa >> u32::try_from(52 - shift).unwrap_or(52)
    };
    if negative {
        magnitude.wrapping_neg()
    } else {
        magnitude
    }
}

pub fn int_to_float(value: u64, signed: bool) -> f64 {
    let bytes = value.to_le_bytes();
    let low = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let high = [bytes[4], bytes[5], bytes[6], bytes[7]];
    let low = f64::from(low);
    if signed {
        f64::from(i32::from_le_bytes(high)).mul_add(4_294_967_296.0, low)
    } else {
        f64::from(u32::from_le_bytes(high)).mul_add(4_294_967_296.0, low)
    }
}
