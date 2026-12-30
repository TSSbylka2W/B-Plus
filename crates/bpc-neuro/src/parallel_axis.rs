use crate::braid::{BraidMatrix, fingerprint_plane};
use crate::galois256::gf_mul;
use crate::spike7d::{AXES, BitPlane256, SpikeState7D};
use crate::tropical::Tropical;
use std::thread;

fn worker_count(tasks: usize) -> usize {
    let available = thread::available_parallelism().map_or(1, |value| value.get());
    available.min(tasks.max(1)).max(1)
}

fn chunk_size(tasks: usize, workers: usize) -> usize {
    tasks.div_ceil(workers.max(1)).max(1)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AxisWave {
    pub axis: usize,
    pub spikes: usize,
    pub resonance: u32,
    pub tropical: Tropical,
    pub galois: BitPlane256,
    pub braid: BraidMatrix,
}

pub fn axis_wave(axis: usize, state: &SpikeState7D, reference: &SpikeState7D) -> AxisWave {
    let plane = state
        .planes
        .get(axis)
        .copied()
        .unwrap_or_else(BitPlane256::empty);
    let mirror = reference
        .planes
        .get(axis)
        .copied()
        .unwrap_or_else(BitPlane256::empty);
    let resonance = plane.resonance(&mirror);
    let spikes = plane.count();
    let galois = gf_mul(plane, mirror);
    let braid = fingerprint_plane(&[plane, mirror]);
    let mut tropical = Tropical::zero();
    for (word_index, word) in plane.words().iter().enumerate() {
        let ones = i64::from(word.count_ones());
        let weight = i64::try_from(word_index.saturating_add(1)).unwrap_or(1);
        tropical = tropical.join(Tropical::new(ones.saturating_mul(weight)));
    }
    let scale = i64::from(resonance).saturating_add(i64::try_from(spikes).unwrap_or(0));
    let tropical = tropical.times(Tropical::new(scale));
    AxisWave {
        axis,
        spikes,
        resonance,
        tropical,
        galois,
        braid,
    }
}

pub fn parallel_axis_wave(state: &SpikeState7D, reference: &SpikeState7D) -> Vec<AxisWave> {
    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(AXES);
        for axis in 0..AXES {
            handles.push(scope.spawn(move || axis_wave(axis, state, reference)));
        }
        let mut out = Vec::with_capacity(AXES);
        for handle in handles {
            if let Ok(item) = handle.join() {
                out.push(item);
            }
        }
        out
    })
}

fn tropical_chunk(values: &[i16], base: usize) -> Tropical {
    let mut best = Tropical::zero();
    for (index, &value) in values.iter().enumerate() {
        let weight = Tropical::new(i64::from(value));
        let position = base.saturating_add(index).saturating_add(1);
        let scale = Tropical::new(i64::try_from(position).unwrap_or(1));
        best = best.join(weight.times(scale));
    }
    best
}

pub fn parallel_tropical_resonance(values: &[i16]) -> Tropical {
    if values.is_empty() {
        return Tropical::zero();
    }
    let workers = worker_count(values.len().min(64));
    let chunk = chunk_size(values.len(), workers);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for (block, slice) in values.chunks(chunk).enumerate() {
            let base = block.saturating_mul(chunk);
            handles.push(scope.spawn(move || tropical_chunk(slice, base)));
        }
        let mut best = Tropical::zero();
        for handle in handles {
            if let Ok(part) = handle.join() {
                best = best.join(part);
            }
        }
        best
    })
}
