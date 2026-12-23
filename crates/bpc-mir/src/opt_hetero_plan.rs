use crate::opt_hetero::{
    CacheSlice, Chunk, DeviceProfile, HeteroPlan, MAX_CHUNKS, devices_for, div_ceil, estimate_cost,
};
use crate::opt_hw_model::HwModel;
use crate::opt_hw_plan::cascade;
use crate::opt_polyhedral_cache::{distinct_roots, stride_for_level};
use crate::opt_polyhedral_dep::Domain;
use crate::opt_polyhedral_nest::Nest;
use bpc_sys::Topology;

pub fn plan_nest(
    nest: &Nest,
    domain: &Domain,
    model: &HwModel,
    topology: &Topology,
) -> Option<HeteroPlan> {
    let devices = devices_for(model);
    plan_with_devices(nest, domain, model, topology, &devices)
}

pub fn plan_with_devices(
    nest: &Nest,
    domain: &Domain,
    model: &HwModel,
    topology: &Topology,
    devices: &[DeviceProfile],
) -> Option<HeteroPlan> {
    let base = cascade(nest, domain, model)?;
    let trips = trip_estimate(nest);
    let workers_guess = model.threads.max(1);
    let units = trips
        .unwrap_or_else(|| workers_guess.saturating_mul(4))
        .max(1);
    let roots = distinct_roots(&nest.accesses);
    let bytes_per_unit = i64::try_from(roots).unwrap_or(1).saturating_mul(8);
    let phases = phase_count(nest, base.wavefront);
    let cache = cache_slices(nest, &base.tiles, roots, model);
    let mut best: Option<HeteroPlan> = None;
    for profile in devices {
        let cost = estimate_cost(
            profile,
            units,
            bytes_per_unit,
            phases,
            topology.node_count(),
        );
        if best.as_ref().is_some_and(|current| cost >= current.cost) {
            continue;
        }
        let workers = profile
            .workers
            .clamp(1, 256)
            .min(topology.processors.max(1))
            .max(1);
        let chunks = partition_chunks(units, workers, topology);
        let vectors = model.register_block(i64::try_from(roots).unwrap_or(1));
        let vector_width = profile.lanes.max(1).saturating_mul(vectors).max(1);
        best = Some(HeteroPlan {
            device: profile.device,
            tiles: base.tiles.clone(),
            cache: cache.clone(),
            chunks,
            workers,
            nodes: topology.nodes.clone(),
            phases,
            lanes: profile.lanes.max(1),
            vector_width,
            wavefront: base.wavefront,
            cost,
        });
    }
    best
}

pub fn trip_estimate(nest: &Nest) -> Option<i64> {
    let mut product = 1_i64;
    for level in &nest.levels {
        let start = level.start_affine.as_constant()?;
        let end = level.end_affine.as_constant()?;
        let trips = end.saturating_sub(start).max(0);
        let value = i64::try_from(trips).ok()?;
        product = product.saturating_mul(value.max(0));
    }
    (product > 0).then_some(product)
}

fn phase_count(nest: &Nest, wavefront: bool) -> usize {
    let depth = nest.levels.len().max(1);
    if wavefront {
        depth.saturating_mul(2).max(2)
    } else {
        2
    }
}

fn cache_slices(nest: &Nest, tiles: &[i64], roots: i128, model: &HwModel) -> Vec<CacheSlice> {
    let budgets = [model.l1_bytes, model.l2_bytes, model.l3_bytes];
    let mut slices = Vec::with_capacity(budgets.len());
    for (level, budget) in budgets.iter().enumerate() {
        let half = i128::from((*budget).max(1) / 2);
        let mut footprint = roots.max(1);
        let mut covered = 0_usize;
        for (index, tile) in tiles.iter().enumerate() {
            let stride = stride_for_level(nest, index).max(8);
            footprint = footprint
                .saturating_mul(i128::from((*tile).max(1)))
                .saturating_mul(stride);
            if footprint <= half {
                covered = index.saturating_add(1);
            }
        }
        slices.push(CacheSlice {
            level,
            bytes: i64::try_from(half).unwrap_or(i64::MAX),
            extent: i64::try_from(covered).unwrap_or(0),
        });
    }
    slices
}

fn partition_chunks(units: i64, workers: usize, topology: &Topology) -> Vec<Chunk> {
    let units = units.max(1);
    let target = workers.saturating_mul(4).clamp(1, MAX_CHUNKS);
    let target_i64 = i64::try_from(target).unwrap_or(1);
    let initial = units.min(target_i64).max(1);
    let base_len = i64::try_from(div_ceil(i128::from(units), i128::from(initial))).unwrap_or(units);
    let base_len = base_len.max(1);
    let count = i64::try_from(div_ceil(i128::from(units), i128::from(base_len)))
        .unwrap_or(1)
        .max(1);
    let boundaries = node_boundaries(count, topology);
    let mut offsets = Vec::with_capacity(boundaries.len());
    let mut running = 0_usize;
    for node in 0..boundaries.len().saturating_sub(1) {
        offsets.push(running);
        running = running.saturating_add(topology.processors_on(node));
    }
    let mut chunks = Vec::with_capacity(usize::try_from(count).unwrap_or(1));
    for index in 0..count {
        let node = node_for(&boundaries, index);
        let local = index.saturating_sub(i64::try_from(boundaries[node]).unwrap_or(0));
        let processors = i64::try_from(topology.processors_on(node))
            .unwrap_or(1)
            .max(1);
        let worker = offsets
            .get(node)
            .copied()
            .unwrap_or(0)
            .saturating_add(usize::try_from(local % processors).unwrap_or(0));
        let start = index.saturating_mul(base_len);
        let len = base_len.min(units.saturating_sub(start));
        if len > 0 {
            chunks.push(Chunk {
                start,
                len,
                node,
                worker,
            });
        }
    }
    chunks
}

fn node_boundaries(count: i64, topology: &Topology) -> Vec<usize> {
    let node_count = topology.nodes.len().max(1);
    let total = topology
        .nodes
        .iter()
        .sum::<usize>()
        .max(topology.processors)
        .max(1);
    let mut boundaries = Vec::with_capacity(node_count.saturating_add(1));
    boundaries.push(0_usize);
    let mut prefix = 0_usize;
    for (index, processors) in topology.nodes.iter().enumerate() {
        prefix = prefix.saturating_add(*processors);
        let share = if index.saturating_add(1) == node_count {
            count
        } else {
            let scaled = i128::from(count).saturating_mul(i128::try_from(prefix).unwrap_or(0));
            i64::try_from(scaled / i128::try_from(total).unwrap_or(1)).unwrap_or(0)
        };
        let previous = boundaries.last().copied().unwrap_or(0);
        let clamped = usize::try_from(share.clamp(0, count))
            .unwrap_or(0)
            .max(previous);
        boundaries.push(clamped);
    }
    if let Some(last) = boundaries.last_mut() {
        *last = usize::try_from(count).unwrap_or(0);
    }
    boundaries
}

fn node_for(boundaries: &[usize], index: i64) -> usize {
    let index = usize::try_from(index).unwrap_or(0);
    for node in 0..boundaries.len().saturating_sub(1) {
        let start = boundaries[node];
        let end = boundaries[node + 1];
        if index >= start && index < end {
            return node;
        }
    }
    boundaries.len().saturating_sub(2)
}
