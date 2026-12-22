use crate::opt_hw_model::{
    AXIS_BANKS, AXIS_L3_L2, AXIS_PIPELINE, AXIS_REGISTERS, AXIS_SIMD, AXIS_THREADS, HwModel,
};
use crate::opt_polyhedral_affine::Symbol;
use crate::opt_polyhedral_cache::{choose_tiles_with_cache, distinct_roots, stride_for_level};
use crate::opt_polyhedral_dep::Domain;
use crate::opt_polyhedral_nd::{LoopAxis, analyze_axes};
use crate::opt_polyhedral_nest::Nest;
use crate::opt_polyhedral_wavefront::wavefront_legal;

const SOLVER_BUDGET: usize = 10_000;
const SYMBOLIC_TRIPS: i128 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum Stage {
    Data3D,
    Simd5D,
    Wavefront7D,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub stage: Stage,
    pub tiles: Vec<i64>,
    pub lanes: i64,
    pub unroll: i64,
    pub alignment: i64,
    pub wavefront: bool,
    pub workers: i64,
    pub cost: i128,
}

struct Inputs<'a> {
    nest: &'a Nest,
    axes: &'a [LoopAxis],
    model: &'a HwModel,
    roots: i128,
    recurrent: bool,
}

pub fn cascade(nest: &Nest, domain: &Domain, model: &HwModel) -> Option<Plan> {
    let tiles =
        choose_tiles_with_cache(nest, i128::from(model.l1_bytes), i128::from(model.l2_bytes))?;
    let axes = analyze_axes(nest);
    let inputs = Inputs {
        nest,
        axes: &axes,
        model,
        roots: distinct_roots(&nest.accesses),
        recurrent: wavefront_legal(domain, &nest.accesses),
    };
    let data = evaluate(Stage::Data3D, tiles, 1, 1, 1, false, &inputs);
    let lanes = model.axes()[AXIS_SIMD].units.max(1);
    let unroll = model.register_block(i64::try_from(inputs.roots).unwrap_or(4));
    let five = evaluate(
        Stage::Simd5D,
        data.tiles.clone(),
        lanes,
        unroll,
        lanes,
        false,
        &inputs,
    );
    let seven = solve_seven(&five, &inputs);
    let mut best = data;
    for candidate in [five, seven] {
        if candidate.stage == Stage::Wavefront7D || candidate.cost < best.cost {
            best = candidate;
        }
    }
    Some(best)
}

fn solve_seven(start: &Plan, inputs: &Inputs<'_>) -> Plan {
    let alignment = inputs.model.axes()[AXIS_BANKS].units.max(1);
    let wave = inputs.recurrent;
    let seed = evaluate(
        Stage::Wavefront7D,
        start.tiles.clone(),
        start.lanes,
        start.unroll,
        alignment,
        wave,
        inputs,
    );
    let mut best = seed;
    let mut budget = SOLVER_BUDGET;
    let maximum = inputs.model.axes()[AXIS_REGISTERS].units.max(1) / start.lanes.max(1);
    while budget > 0 {
        let mut improved = false;
        for delta in [1_i64, -1_i64] {
            let candidate_unroll = (best.unroll + delta).clamp(1, maximum.max(1));
            if candidate_unroll == best.unroll {
                continue;
            }
            budget = budget.saturating_sub(1);
            let candidate = evaluate(
                Stage::Wavefront7D,
                start.tiles.clone(),
                start.lanes,
                candidate_unroll,
                alignment,
                wave,
                inputs,
            );
            if candidate.cost < best.cost {
                best = candidate;
                improved = true;
            }
        }
        let candidate = evaluate(
            Stage::Wavefront7D,
            start.tiles.clone(),
            start.lanes,
            best.unroll,
            1,
            wave,
            inputs,
        );
        budget = budget.saturating_sub(1);
        if candidate.cost < best.cost {
            best = candidate;
            improved = true;
        }
        if !improved {
            break;
        }
    }
    best
}

fn evaluate(
    stage: Stage,
    tiles: Vec<i64>,
    lanes: i64,
    unroll: i64,
    alignment: i64,
    wavefront: bool,
    inputs: &Inputs<'_>,
) -> Plan {
    let mut plan = Plan {
        stage,
        tiles,
        lanes,
        unroll,
        alignment,
        wavefront,
        workers: inputs.model.axes()[AXIS_THREADS].units,
        cost: 0,
    };
    let cost = estimate(&plan, inputs);
    plan.cost = cost;
    plan
}

fn estimate(plan: &Plan, inputs: &Inputs<'_>) -> i128 {
    let model = inputs.model;
    let depth = inputs.nest.levels.len();
    let mut tile_bytes: i128 = inputs.roots.max(1);
    let mut tile_count: i128 = 1;
    for (level, tile) in plan.tiles.iter().enumerate() {
        let size = i128::from((*tile).max(1));
        let stride = stride_for_level(inputs.nest, level);
        tile_bytes = tile_bytes
            .saturating_mul(size)
            .saturating_mul(stride.max(8));
        let trips = constant_trips(inputs.nest, level, stride);
        tile_count = tile_count.saturating_mul(div_ceil(trips, size));
    }
    let axes = model.axes();
    let roots_i64 = i64::try_from(inputs.roots).unwrap_or(1);
    let last_level = depth.saturating_sub(1);
    let lane_bytes = i64::try_from(stride_for_level(inputs.nest, last_level))
        .unwrap_or(8)
        .max(8);
    let l1 = i128::from(
        model
            .l1_budget(roots_i64, lane_bytes)
            .saturating_mul(roots_i64)
            .saturating_mul(lane_bytes),
    );
    let l2 = i128::from(axes[AXIS_L3_L2].units / 2);
    let pipeline = i128::from(axes[AXIS_PIPELINE].units.max(1));
    let bank = axes[AXIS_BANKS].units.max(1);
    let mut cost = tile_bytes.saturating_mul(tile_count);
    if tile_bytes > l1 / 2 {
        cost = cost.saturating_mul(4);
    }
    if tile_bytes > l2 / 2 {
        cost = cost.saturating_mul(4);
    }
    let throughput = i128::from(plan.lanes.max(1)).saturating_mul(i128::from(plan.unroll.max(1)));
    cost /= throughput.max(1);
    if !inputs.recurrent {
        cost = div_ceil(cost, i128::from(plan.workers.clamp(1, model.threads)));
    }
    if inputs.recurrent && !plan.wavefront {
        cost = cost.saturating_mul(pipeline);
    }
    let inner = plan.tiles.last().copied().unwrap_or(1);
    if plan.lanes > 1 && i128::from(inner) % i128::from(plan.lanes) != 0 {
        cost = cost.saturating_mul(2);
    }
    let aligned = plan.alignment >= bank;
    if aligned {
        cost = cost.saturating_mul(7) / 8;
    }
    if depth == 0 || !inputs.axes.iter().any(|axis| axis.unit_stride) {
        return cost.saturating_mul(2);
    }
    cost
}

fn constant_trips(nest: &Nest, level: usize, stride: i128) -> i128 {
    let Some(level) = nest.levels.get(level) else {
        return SYMBOLIC_TRIPS;
    };
    let start = level
        .start_affine
        .terms()
        .filter(|(symbol, _)| !matches!(symbol, Symbol::Invariant(_)))
        .all(|(_, coefficient)| coefficient == 0);
    if !start {
        return SYMBOLIC_TRIPS;
    }
    let Some(end) = level.end_affine.as_constant() else {
        return SYMBOLIC_TRIPS;
    };
    let Some(begin) = level.start_affine.as_constant() else {
        return SYMBOLIC_TRIPS;
    };
    let trips = end.saturating_sub(begin).max(0);
    if trips == 0 {
        return 0;
    }
    if stride > 0 && trips < 2 {
        return 1;
    }
    trips
}

fn div_ceil(value: i128, divisor: i128) -> i128 {
    if divisor <= 0 {
        return value.max(1);
    }
    value.max(1).saturating_add(divisor - 1) / divisor
}
