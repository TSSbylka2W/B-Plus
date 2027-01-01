use crate::smt_bv::{Arena, Bv, Lit};

impl Arena {
    fn shift_mask(&self) -> u64 {
        u64::try_from(self.width().saturating_sub(1)).unwrap_or(63)
    }

    pub fn bv_shl(&mut self, value: &Bv, amount: &Bv) -> Bv {
        if let Some(shift) = Self::is_const(amount) {
            return self.bv_shl_const(value, u32::try_from(shift & self.shift_mask()).unwrap_or(0));
        }
        let mut current = value.clone();
        for (stage, &cond) in amount.bits.iter().enumerate().take(6) {
            let step = 1_u32 << stage;
            let shifted = self.bv_shl_const(&current, step);
            current = self.bv_ite(cond, &shifted, &current);
        }
        current
    }

    pub fn bv_lshr(&mut self, value: &Bv, amount: &Bv) -> Bv {
        if let Some(shift) = Self::is_const(amount) {
            return self
                .bv_lshr_const(value, u32::try_from(shift & self.shift_mask()).unwrap_or(0));
        }
        let mut current = value.clone();
        for (stage, &cond) in amount.bits.iter().enumerate().take(6) {
            let step = 1_u32 << stage;
            let shifted = self.bv_lshr_const(&current, step);
            current = self.bv_ite(cond, &shifted, &current);
        }
        current
    }

    pub fn bv_ashr(&mut self, value: &Bv, amount: &Bv) -> Bv {
        if let Some(shift) = Self::is_const(amount) {
            return self
                .bv_ashr_const(value, u32::try_from(shift & self.shift_mask()).unwrap_or(0));
        }
        let sign = value.bits[self.width().saturating_sub(1)];
        let mut current = value.clone();
        for (stage, &cond) in amount.bits.iter().enumerate().take(6) {
            let step = 1_u32 << stage;
            let shifted = self.bv_ashr_const(&current, step);
            let mut filled = shifted;
            let count = usize::try_from(step).unwrap_or(0).min(self.width());
            for bit in 0..count {
                let index = self.width().saturating_sub(1).saturating_sub(bit);
                filled.bits[index] = sign;
            }
            current = self.bv_ite(cond, &filled, &current);
        }
        current
    }

    fn bv_shl_const(&self, value: &Bv, shift: u32) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        let shift = usize::try_from(shift)
            .unwrap_or(0)
            .min(self.width().saturating_sub(1));
        if shift == 0 {
            return value.clone();
        }
        bits[shift..self.width()].copy_from_slice(&value.bits[..self.width() - shift]);
        Bv { bits }
    }

    fn bv_lshr_const(&self, value: &Bv, shift: u32) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        let shift = usize::try_from(shift)
            .unwrap_or(0)
            .min(self.width().saturating_sub(1));
        if shift == 0 {
            return value.clone();
        }
        bits[..self.width() - shift].copy_from_slice(&value.bits[shift..self.width()]);
        Bv { bits }
    }

    fn bv_ashr_const(&self, value: &Bv, shift: u32) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        let shift = usize::try_from(shift)
            .unwrap_or(0)
            .min(self.width().saturating_sub(1));
        if shift == 0 {
            return value.clone();
        }
        let sign = value.bits[self.width().saturating_sub(1)];
        bits[..self.width() - shift].copy_from_slice(&value.bits[shift..self.width()]);
        for bit in bits.iter_mut().skip(self.width() - shift).take(shift) {
            *bit = sign;
        }
        Bv { bits }
    }
}
