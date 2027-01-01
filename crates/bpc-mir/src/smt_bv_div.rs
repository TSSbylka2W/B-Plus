use crate::smt_bv::{Arena, Bv, Lit};

fn width_mask(width: usize) -> u64 {
    if width >= 64 {
        u64::MAX
    } else {
        (1_u64 << width) - 1
    }
}

fn as_signed(value: u64, width: usize) -> i64 {
    let masked = value & width_mask(width);
    if width >= 64 {
        return masked.cast_signed();
    }
    let sign = 1_u64 << (width - 1);
    if masked & sign != 0 {
        i64::try_from(masked).unwrap_or(0) - (1_i64 << width)
    } else {
        i64::try_from(masked).unwrap_or(0)
    }
}

impl Arena {
    pub fn bv_udivrem(&mut self, a: &Bv, b: &Bv) -> (Bv, Bv) {
        if let Some(left) = Self::is_const(a)
            && let Some(right) = Self::is_const(b)
        {
            let left = left & width_mask(self.width());
            let right = right & width_mask(self.width());
            if right == 0 {
                return (self.bv_const_width(0), self.bv_const_width(0));
            }
            return (
                self.bv_const_width(left / right),
                self.bv_const_width(left % right),
            );
        }
        if let Some(divisor) = Self::is_const(b) {
            return self.udivrem_const(a, divisor);
        }
        let mut remainder = self.bv_const_width(0);
        let mut quotient = self.bv_const_width(0);
        for index in (0..self.width()).rev() {
            let lower = shift_left_one(&remainder, a.bits[index], self.width());
            let top = remainder.bits[self.width().saturating_sub(1)];
            let difference = self.bv_sub(&lower, b);
            let borrow = self.bv_ult(&lower, b);
            let take = self.or(top, borrow.not());
            remainder = self.bv_ite(take, &difference, &lower);
            quotient.bits[index] = take;
        }
        (quotient, remainder)
    }

    fn udivrem_const(&mut self, a: &Bv, divisor: u64) -> (Bv, Bv) {
        let divisor = divisor & width_mask(self.width());
        if divisor == 0 {
            return (self.bv_const_width(0), self.bv_const_width(0));
        }
        if divisor == 1 {
            return (a.clone(), self.bv_const_width(0));
        }
        if divisor.is_power_of_two() {
            let shift = self.bv_const_width(u64::from(divisor.trailing_zeros()));
            let quotient = self.bv_lshr(a, &shift);
            let mask = divisor.wrapping_sub(1);
            let remainder = self.bv_and(a, &self.bv_const_width(mask));
            return (quotient, remainder);
        }
        let constant = self.bv_const_width(divisor);
        let mut remainder = self.bv_const_width(0);
        let mut quotient = self.bv_const_width(0);
        for index in (0..self.width()).rev() {
            let lower = shift_left_one(&remainder, a.bits[index], self.width());
            let top = remainder.bits[self.width().saturating_sub(1)];
            let difference = self.bv_sub(&lower, &constant);
            let borrow = self.bv_ult(&lower, &constant);
            let take = self.or(top, borrow.not());
            remainder = self.bv_ite(take, &difference, &lower);
            quotient.bits[index] = take;
        }
        (quotient, remainder)
    }

    pub fn bv_sdivrem(&mut self, a: &Bv, b: &Bv) -> (Bv, Bv) {
        if let Some(left) = Self::is_const(a)
            && let Some(right) = Self::is_const(b)
        {
            let width = self.width();
            let right = right & width_mask(width);
            if right == 0 {
                return (self.bv_const_width(0), self.bv_const_width(0));
            }
            let signed_left = as_signed(left, width);
            let signed_right = as_signed(right, width);
            let quotient = signed_left.wrapping_div(signed_right).cast_unsigned();
            let remainder = signed_left.wrapping_rem(signed_right).cast_unsigned();
            return (
                self.bv_const_width(quotient),
                self.bv_const_width(remainder),
            );
        }
        if let Some(divisor) = Self::is_const(b)
            && self.width() == 64
        {
            return self.sdivrem_const(a, divisor);
        }
        let sign_index = self.width().saturating_sub(1);
        let sign_a = a.bits[sign_index];
        let sign_b = b.bits[sign_index];
        let neg_a = self.bv_neg(a);
        let neg_b = self.bv_neg(b);
        let abs_a = self.bv_ite(sign_a, &neg_a, a);
        let abs_b = self.bv_ite(sign_b, &neg_b, b);
        let (quotient, remainder) = self.bv_udivrem(&abs_a, &abs_b);
        let neg_q = self.xor(sign_a, sign_b);
        let neg_quotient = self.bv_neg(&quotient);
        let signed_q = self.bv_ite(neg_q, &neg_quotient, &quotient);
        let neg_remainder = self.bv_neg(&remainder);
        let signed_r = self.bv_ite(sign_a, &neg_remainder, &remainder);
        (signed_q, signed_r)
    }

    fn sdivrem_const(&mut self, a: &Bv, divisor: u64) -> (Bv, Bv) {
        let signed = divisor.cast_signed();
        if signed == 0 {
            return (self.bv_const_width(0), self.bv_const_width(0));
        }
        if signed == 1 {
            return (a.clone(), self.bv_const_width(0));
        }
        if signed == -1 {
            let quotient = self.bv_neg(a);
            return (quotient, self.bv_const_width(0));
        }
        if signed == i64::MIN {
            let minimum = self.bv_const_width(divisor);
            let is_min = self.bv_equal(a, &minimum);
            let one = self.bv_const_width(1);
            let zero = self.bv_const_width(0);
            let quotient = self.bv_ite(is_min, &one, &zero);
            let remainder = self.bv_ite(is_min, &zero, a);
            return (quotient, remainder);
        }
        let magnitude = signed.unsigned_abs();
        if magnitude.is_power_of_two() {
            let k = magnitude.trailing_zeros();
            let shift = self.bv_const_width(u64::from(k));
            let sign = a.bits[63];
            let bias = self.bv_const_width(magnitude.wrapping_sub(1));
            let zero = self.bv_const_width(0);
            let conditional = self.bv_ite(sign, &bias, &zero);
            let adjusted = self.bv_add(a, &conditional);
            let positive_q = self.bv_ashr(&adjusted, &shift);
            let quotient = if signed < 0 {
                self.bv_neg(&positive_q)
            } else {
                positive_q
            };
            let scaled = self.bv_shl(&quotient, &shift);
            let product = if signed < 0 {
                self.bv_neg(&scaled)
            } else {
                scaled
            };
            let remainder = self.bv_sub(a, &product);
            return (quotient, remainder);
        }
        let sign_a = a.bits[63];
        let neg_a = self.bv_neg(a);
        let abs_a = self.bv_ite(sign_a, &neg_a, a);
        let (uint_q, uint_r) = self.udivrem_const(&abs_a, magnitude);
        let neg_q = self.bv_neg(&uint_q);
        let signed_mag_q = self.bv_ite(sign_a, &neg_q, &uint_q);
        let negative_divisor = signed < 0;
        let neg_div_q = self.bv_neg(&signed_mag_q);
        let quotient = if negative_divisor {
            neg_div_q
        } else {
            signed_mag_q
        };
        let neg_r = self.bv_neg(&uint_r);
        let remainder = self.bv_ite(sign_a, &neg_r, &uint_r);
        (quotient, remainder)
    }
}

fn shift_left_one(value: &Bv, low: Lit, width: usize) -> Bv {
    let mut bits = [Lit::FALSE; 64];
    bits[0] = low;
    bits[1..width].copy_from_slice(&value.bits[..width - 1]);
    Bv { bits }
}
