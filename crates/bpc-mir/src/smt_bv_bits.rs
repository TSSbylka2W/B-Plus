use crate::smt_bv::{Arena, Bv, Lit};

impl Arena {
    pub fn bv_and(&mut self, a: &Bv, b: &Bv) -> Bv {
        if a == b {
            return a.clone();
        }
        if let (Some(left), Some(right)) = (Self::is_const(a), Self::is_const(b)) {
            return self.bv_const_width(left & right);
        }
        let mut bits = [Lit::FALSE; 64];
        for (index, bit) in bits.iter_mut().take(self.width).enumerate() {
            *bit = self.and(a.bits[index], b.bits[index]);
        }
        Bv { bits }
    }

    pub fn bv_or(&mut self, a: &Bv, b: &Bv) -> Bv {
        if a == b {
            return a.clone();
        }
        if let (Some(left), Some(right)) = (Self::is_const(a), Self::is_const(b)) {
            return self.bv_const_width(left | right);
        }
        let mut bits = [Lit::FALSE; 64];
        for (index, bit) in bits.iter_mut().take(self.width).enumerate() {
            *bit = self.or(a.bits[index], b.bits[index]);
        }
        Bv { bits }
    }

    pub fn bv_xor(&mut self, a: &Bv, b: &Bv) -> Bv {
        if a == b {
            return self.bv_const_width(0);
        }
        if let (Some(left), Some(right)) = (Self::is_const(a), Self::is_const(b)) {
            return self.bv_const_width(left ^ right);
        }
        let mut bits = [Lit::FALSE; 64];
        for (index, bit) in bits.iter_mut().take(self.width).enumerate() {
            *bit = self.xor(a.bits[index], b.bits[index]);
        }
        Bv { bits }
    }

    pub fn bv_not(&self, a: &Bv) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        for (index, bit) in bits.iter_mut().take(self.width).enumerate() {
            *bit = a.bits[index].not();
        }
        Bv { bits }
    }

    pub fn bv_bool(&mut self, cond: Lit) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        bits[0] = cond;
        Bv { bits }
    }

    pub fn bv_ite(&mut self, cond: Lit, then_bv: &Bv, else_bv: &Bv) -> Bv {
        if then_bv == else_bv {
            return then_bv.clone();
        }
        let mut bits = [Lit::FALSE; 64];
        for (index, bit) in bits.iter_mut().take(self.width).enumerate() {
            *bit = self.ite(cond, then_bv.bits[index], else_bv.bits[index]);
        }
        Bv { bits }
    }

    pub fn is_const(value: &Bv) -> Option<u64> {
        let mut result = 0_u64;
        for (index, bit) in value.bits.iter().enumerate() {
            if *bit == Lit::TRUE {
                result |= 1_u64 << index;
            } else if *bit != Lit::FALSE {
                return None;
            }
        }
        Some(result)
    }

    pub fn bv_neg(&mut self, a: &Bv) -> Bv {
        if let Some(value) = Self::is_const(a) {
            return self.bv_const_width(value.wrapping_neg());
        }
        let inverted = self.bv_not(a);
        let one = self.bv_const_width(1);
        self.bv_add(&inverted, &one)
    }

    pub fn bv_equal(&mut self, a: &Bv, b: &Bv) -> Lit {
        let mut equal = Lit::TRUE;
        for index in 0..self.width {
            let diff = self.xor(a.bits[index], b.bits[index]);
            equal = self.and(equal, diff.not());
        }
        equal
    }

    pub fn bv_not_equal(&mut self, a: &Bv, b: &Bv) -> Lit {
        self.bv_equal(a, b).not()
    }
}
