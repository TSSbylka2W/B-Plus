use crate::smt_bv::{Arena, Bv, Lit};
use bpc_typecheck::Ty;

impl Arena {
    pub fn bv_add(&mut self, a: &Bv, b: &Bv) -> Bv {
        if let Some(value) = Self::is_const(a)
            && let Some(other) = Self::is_const(b)
        {
            return self.bv_const_width(value.wrapping_add(other));
        }
        if Self::is_const(a) == Some(0) {
            return b.clone();
        }
        if Self::is_const(b) == Some(0) {
            return a.clone();
        }
        let mut bits = [Lit::FALSE; 64];
        let mut carry = Lit::FALSE;
        for index in 0..self.width {
            let partial = self.xor(a.bits[index], b.bits[index]);
            let sum = self.xor(partial, carry);
            let ab = self.and(a.bits[index], b.bits[index]);
            let cin = self.and(carry, partial);
            carry = self.or(ab, cin);
            bits[index] = sum;
        }
        Bv { bits }
    }

    pub fn bv_sub(&mut self, a: &Bv, b: &Bv) -> Bv {
        if let Some(value) = Self::is_const(a)
            && let Some(other) = Self::is_const(b)
        {
            return self.bv_const_width(value.wrapping_sub(other));
        }
        if Self::is_const(b) == Some(0) {
            return a.clone();
        }
        if a == b {
            return self.bv_const_width(0);
        }
        let negated = self.bv_neg(b);
        self.bv_add(a, &negated)
    }

    pub fn bv_mul(&mut self, a: &Bv, b: &Bv) -> Bv {
        if let Some(value) = Self::is_const(a)
            && let Some(other) = Self::is_const(b)
        {
            return self.bv_const_width(value.wrapping_mul(other));
        }
        if self.abstract_mul
            && let Some(result) = self.uf_mul(a, b)
        {
            return result;
        }
        if let Some(value) = Self::is_const(a) {
            return self.bv_mul_const(b, value);
        }
        if let Some(value) = Self::is_const(b) {
            return self.bv_mul_const(a, value);
        }
        let mut result = self.bv_const_width(0);
        for index in 0..self.width {
            let mut partial = [Lit::FALSE; 64];
            for bit in index..self.width {
                partial[bit] = self.and(b.bits[index], a.bits[bit - index]);
            }
            result = self.bv_add(&result, &Bv { bits: partial });
        }
        result
    }

    fn bv_mul_const(&mut self, value: &Bv, constant: u64) -> Bv {
        let mask = if self.width >= 64 {
            u64::MAX
        } else {
            (1_u64 << self.width) - 1
        };
        let constant = constant & mask;
        let mut result = self.bv_const_width(0);
        if constant == 0 {
            return result;
        }
        if constant == 1 {
            return value.clone();
        }
        if constant == mask {
            return self.bv_neg(value);
        }
        let mut shift = 0_usize;
        let mut remaining = constant;
        while remaining != 0 {
            if remaining & 1 != 0 && shift < self.width {
                let mut partial = [Lit::FALSE; 64];
                partial[shift..self.width].copy_from_slice(&value.bits[..self.width - shift]);
                result = self.bv_add(&result, &Bv { bits: partial });
            }
            remaining >>= 1;
            shift += 1;
        }
        result
    }

    pub fn bv_zext(&mut self, value: &Bv, bits: usize) -> Bv {
        let mut result = self.bv_const_width(0);
        for index in 0..bits.min(self.width) {
            result.bits[index] = value.bits[index];
        }
        result
    }

    pub fn bv_sext(&mut self, value: &Bv, bits: usize) -> Bv {
        let bits = bits.min(self.width);
        if bits == 0 || bits >= self.width {
            return value.clone();
        }
        let mut result = self.bv_const_width(0);
        for index in 0..bits {
            result.bits[index] = value.bits[index];
        }
        let sign = value.bits[bits - 1];
        for bit in result.bits.iter_mut().skip(bits).take(self.width - bits) {
            *bit = sign;
        }
        result
    }

    pub fn bv_cast(&mut self, value: &Bv, target: &Ty) -> Option<Bv> {
        match target {
            Ty::Bool => {
                let zero = Self::bv_const(0);
                let condition = self.bv_not_equal(value, &zero);
                Some(self.bv_bool(condition))
            }
            Ty::Int(kind) => {
                let bits = kind.bits();
                if bits >= 64 {
                    Some(value.clone())
                } else {
                    let width = usize::try_from(bits).ok()?;
                    if kind.is_signed() {
                        Some(self.bv_sext(value, width))
                    } else {
                        Some(self.bv_zext(value, width))
                    }
                }
            }
            Ty::Any => Some(value.clone()),
            _ => None,
        }
    }

    pub fn bv_ult(&mut self, a: &Bv, b: &Bv) -> Lit {
        if let Some(left) = Self::is_const(a)
            && let Some(right) = Self::is_const(b)
        {
            return bool_lit(left < right);
        }
        let mut less = Lit::FALSE;
        for index in 0..self.width {
            let a_less = self.and(a.bits[index].not(), b.bits[index]);
            let equal = self.xor(a.bits[index], b.bits[index]).not();
            let carry = self.and(equal, less);
            less = self.or(a_less, carry);
        }
        less
    }

    pub fn bv_slt(&mut self, a: &Bv, b: &Bv) -> Lit {
        let mut flipped_a = a.clone();
        let mut flipped_b = b.clone();
        let sign = self.width.saturating_sub(1);
        flipped_a.bits[sign] = flipped_a.bits[sign].not();
        flipped_b.bits[sign] = flipped_b.bits[sign].not();
        self.bv_ult(&flipped_a, &flipped_b)
    }

    pub fn bv_ule(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_ult(b, a).not()
    }

    pub fn bv_sle(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_slt(b, a).not()
    }

    pub fn bv_ugt(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_ult(b, a)
    }

    pub fn bv_sgt(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_slt(b, a)
    }

    pub fn bv_uge(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_ult(a, b).not()
    }

    pub fn bv_sge(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_slt(a, b).not()
    }

    pub fn bv_nonzero(&mut self, a: &Bv) -> Lit {
        let mut any = Lit::FALSE;
        for &bit in a.bits.iter().take(self.width) {
            any = self.or(any, bit);
        }
        any
    }
}

pub fn bool_lit(value: bool) -> Lit {
    if value { Lit::TRUE } else { Lit::FALSE }
}
