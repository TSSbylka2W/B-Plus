use crate::smt_bv::{Arena, Bv};

impl Arena {
    pub fn bv_mul_high(&mut self, a: &Bv, b: &Bv) -> Bv {
        if let Some(left) = Self::is_const(a)
            && let Some(right) = Self::is_const(b)
        {
            let product = u128::from(left) * u128::from(right);
            return Self::bv_const((product >> 64) as u64);
        }
        let mut low = Self::bv_const(0);
        let mut high = Self::bv_const(0);
        for (bit_index, &bit) in b.bits.iter().enumerate().take(64) {
            let shift = u64::try_from(bit_index).unwrap_or(0);
            let p_lo = self.bv_shl(a, &Self::bv_const(shift));
            let p_hi = if bit_index == 0 {
                Self::bv_const(0)
            } else {
                self.bv_lshr(a, &Self::bv_const(64 - shift))
            };
            let mask = Bv { bits: [bit; 64] };
            let partial_lo = self.bv_and(&p_lo, &mask);
            let partial_hi = self.bv_and(&p_hi, &mask);
            let next_low = self.bv_add(&low, &partial_lo);
            let carry_lit = self.bv_ult(&next_low, &low);
            let carry = self.bv_bool(carry_lit);
            let combined_hi = self.bv_add(&high, &partial_hi);
            high = self.bv_add(&combined_hi, &carry);
            low = next_low;
        }
        high
    }
}
