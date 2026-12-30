use crate::galois256::{gf_add, gf_from_u64, gf_inv, gf_mul, gf_one, gf_zero};
use crate::spike7d::{BitPlane256, PLANE_WORDS};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BraidMatrix {
    pub entries: [BitPlane256; 4],
}

impl BraidMatrix {
    pub fn identity() -> Self {
        Self {
            entries: [gf_one(), gf_zero(), gf_zero(), gf_one()],
        }
    }

    pub fn from_entries(entries: [BitPlane256; 4]) -> Self {
        Self { entries }
    }

    #[must_use]
    pub fn compose(self, other: Self) -> Self {
        let a = self.entries;
        let b = other.entries;
        let c00 = gf_add(gf_mul(a[0], b[0]), gf_mul(a[1], b[2]));
        let c01 = gf_add(gf_mul(a[0], b[1]), gf_mul(a[1], b[3]));
        let c10 = gf_add(gf_mul(a[2], b[0]), gf_mul(a[3], b[2]));
        let c11 = gf_add(gf_mul(a[2], b[1]), gf_mul(a[3], b[3]));
        Self {
            entries: [c00, c01, c10, c11],
        }
    }

    pub fn determinant(self) -> BitPlane256 {
        let e = self.entries;
        gf_add(gf_mul(e[0], e[3]), gf_mul(e[1], e[2]))
    }

    pub fn inverse(self) -> Option<Self> {
        let e = self.entries;
        let scale = gf_inv(self.determinant())?;
        Some(Self {
            entries: [
                gf_mul(e[3], scale),
                gf_mul(e[1], scale),
                gf_mul(e[2], scale),
                gf_mul(e[0], scale),
            ],
        })
    }
}

pub fn braid_generator(index: usize) -> Option<BraidMatrix> {
    let t = gf_from_u64(2);
    let one = gf_one();
    match index {
        0 => Some(BraidMatrix::from_entries([t, one, gf_zero(), one])),
        1 => Some(BraidMatrix::from_entries([one, gf_zero(), t, t])),
        _ => None,
    }
}

pub fn braid_inverse_generator(index: usize) -> Option<BraidMatrix> {
    braid_generator(index)?.inverse()
}

pub fn braid_word(operations: &[i8]) -> Option<BraidMatrix> {
    let mut out = BraidMatrix::identity();
    for operation in operations {
        let generator = match *operation {
            1 => braid_generator(0)?,
            -1 => braid_inverse_generator(0)?,
            2 => braid_generator(1)?,
            -2 => braid_inverse_generator(1)?,
            _ => return None,
        };
        out = out.compose(generator);
    }
    Some(out)
}

pub fn element_from_plane(value: BitPlane256) -> BraidMatrix {
    let scale = if value == gf_zero() { gf_one() } else { value };
    BraidMatrix::from_entries([scale, gf_one(), gf_zero(), gf_one()])
}

pub fn fingerprint_plane(parts: &[BitPlane256]) -> BraidMatrix {
    parts.iter().fold(BraidMatrix::identity(), |state, part| {
        state.compose(element_from_plane(*part))
    })
}

pub fn factor_out_left(factor: BraidMatrix, total: BraidMatrix) -> Option<BraidMatrix> {
    Some(factor.inverse()?.compose(total))
}

pub fn factor_out_right(total: BraidMatrix, factor: BraidMatrix) -> Option<BraidMatrix> {
    Some(total.compose(factor.inverse()?))
}

pub fn pack_ids(ids: &[u32]) -> BitPlane256 {
    let mut slots = [u32::MAX; 8];
    for (slot, id) in slots.iter_mut().zip(ids.iter()) {
        *slot = *id;
    }
    let mut words = [0_u64; PLANE_WORDS];
    for (index, word) in words.iter_mut().enumerate() {
        let low = u64::from(slots[index * 2]);
        let high = u64::from(slots[index * 2 + 1]);
        *word = low | (high << 32);
    }
    BitPlane256::from_words(words)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CallFingerprint {
    pub value: BraidMatrix,
    pub call: BraidMatrix,
    pub ty: BraidMatrix,
    pub args: BraidMatrix,
}

pub fn call_fingerprint(call_id: u32, type_id: u32, arg_ids: &[u32]) -> CallFingerprint {
    let call = element_from_plane(pack_ids(&[call_id]));
    let ty = element_from_plane(pack_ids(&[type_id]));
    let args = element_from_plane(pack_ids(arg_ids));
    CallFingerprint {
        value: call.compose(ty).compose(args),
        call,
        ty,
        args,
    }
}

impl CallFingerprint {
    pub fn extract_call(self) -> Option<BraidMatrix> {
        let without_args = factor_out_right(self.value, self.args)?;
        factor_out_right(without_args, self.ty)
    }

    pub fn extract_type(self) -> Option<BraidMatrix> {
        let without_call = factor_out_left(self.call, self.value)?;
        factor_out_right(without_call, self.args)
    }

    pub fn extract_args(self) -> Option<BraidMatrix> {
        let without_call = factor_out_left(self.call, self.value)?;
        factor_out_left(self.ty, without_call)
    }
}

#[cfg(test)]
#[path = "braid_tests.rs"]
mod tests;
