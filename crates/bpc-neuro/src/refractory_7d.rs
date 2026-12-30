use crate::braid::{BraidMatrix, braid_word};
use crate::lsh_embed7d::LSH_BITS;
use crate::spike7d::{AXES, SpikeState7D};
use crate::usize_to_u64;

pub const REFRACTORY_TICKS: usize = 12;
const BRAID_BITS: usize = AXES * 256;

pub fn braid_for_op(op: i8) -> BraidMatrix {
    if op == 0 {
        return BraidMatrix::identity();
    }
    braid_word(&[op]).unwrap_or_else(BraidMatrix::identity)
}

pub fn ratio(part: usize, total: usize) -> f32 {
    let numerator = f32::from(u16::try_from(part).unwrap_or(u16::MAX));
    let denominator = f32::from(u16::try_from(total.max(1)).unwrap_or(u16::MAX));
    numerator / denominator.max(1.0)
}

pub fn state_similarity(left: &SpikeState7D, right: &SpikeState7D) -> f32 {
    let overlap = usize::try_from(left.popcount_resonance(right)).unwrap_or(0);
    ratio(overlap, LSH_BITS)
}

pub struct RefractoryLayer {
    last_fire: Vec<u32>,
    pub tick: usize,
    pub window: usize,
    pub braid: BraidMatrix,
    pub state: SpikeState7D,
    pub fired: Vec<u32>,
}

impl RefractoryLayer {
    pub fn new(vocab: usize, window: usize, state: SpikeState7D) -> Self {
        Self {
            last_fire: vec![0_u32; vocab],
            tick: 0,
            window: window.max(1),
            braid: BraidMatrix::identity(),
            state,
            fired: Vec::new(),
        }
    }

    pub fn is_blocked(&self, id: u32, whitespace: bool) -> bool {
        let index = usize::try_from(id).unwrap_or(usize::MAX);
        let Some(&stored) = self.last_fire.get(index) else {
            return false;
        };
        if stored == 0 {
            return false;
        }
        let current = self.tick.saturating_add(1);
        let elapsed = current.saturating_sub(usize::try_from(stored).unwrap_or(0));
        let limit = if whitespace { 1 } else { self.window };
        elapsed <= limit
    }

    pub fn fire(&mut self, id: u32, op: i8, planes: &SpikeState7D) {
        if let Some(slot) = usize::try_from(id)
            .ok()
            .and_then(|index| self.last_fire.get_mut(index))
        {
            *slot = crate::usize_to_u32(self.tick.saturating_add(1));
        }
        if op != 0 {
            self.braid = self.braid.compose(braid_for_op(op));
        }
        let role = usize_to_u64(self.tick).wrapping_add(1);
        let bound = planes.bind_role(role);
        self.state.union_assign(&bound);
        self.fired.push(id);
        self.tick = self.tick.saturating_add(1);
    }

    pub fn score(&self, planes: &SpikeState7D) -> f32 {
        let overlap = usize::try_from(self.state.popcount_resonance(planes)).unwrap_or(0);
        let mut braid_overlap = 0_usize;
        for (axis, plane) in planes.planes.iter().enumerate() {
            if let Some(entry) = self.braid.entries.get(axis % 4) {
                braid_overlap += usize::try_from(entry.resonance(plane)).unwrap_or(0);
            }
        }
        0.5_f32.mul_add(ratio(braid_overlap, BRAID_BITS), ratio(overlap, LSH_BITS))
    }
}
