use crate::opt_twist_cache::{PolicyCache, feature_hash};
use crate::opt_twist_graph::{GraphFeatures, extract_graph};
use crate::opt_twist_hemisphere::{KNOB_COUNT, Lcg, OptHemisphere};
use crate::opt_twist_native::{NativeCache, speedup_permille};
use crate::opt_twist_policy::options_for;
use crate::opt_twist_weights::{load_or_seed, save};
use bpc_mir::{MirFunction, MirProgram, MirVRegInfo, Profile};
use bpc_typecheck::Ty;
use std::path::Path;

const AUTO_TUNE_HITS: u64 = 100;
const MICRO_SHOTS: usize = 4;
const CONFIDENT_REWARD: i64 = 1;
const TUNE_LR: f32 = 0.06;
const HEAT_START: f32 = 1.20;
const HEAT_STEP: f32 = 0.30;
const HEAT_FLOOR: f32 = 0.30;
const TUNE_SEED: u64 = 0x4155_544f_5455_4e01;

fn total_hits(profile: Option<&Profile>, name: &str) -> u64 {
    profile
        .and_then(|value| value.hits(name))
        .map_or(0, |hits| {
            hits.iter().copied().fold(0_u64, u64::saturating_add)
        })
}

fn scalar_param(info: Option<&MirVRegInfo>) -> bool {
    matches!(
        info.map(|item| &item.ty),
        Some(Ty::Int(_) | Ty::F32 | Ty::F64 | Ty::Bool)
    )
}

fn harness_safe(function: &MirFunction) -> bool {
    if function.sret.is_some() || function.params.len() > 4 {
        return false;
    }
    if function.name == "main" || function.name == "__bpc_main" {
        return false;
    }
    function
        .params
        .iter()
        .all(|param| scalar_param(function.vregs.get(param.index())))
}

fn single_program(function: &MirFunction) -> MirProgram {
    MirProgram {
        globals: Vec::new(),
        functions: vec![function.clone()],
        builtins: Vec::new(),
    }
}

fn tune_shots(
    hemisphere: &OptHemisphere,
    native: &mut NativeCache,
    key: u64,
    graph: &GraphFeatures,
    program: &MirProgram,
) -> Option<([usize; KNOB_COUNT], i64)> {
    let sample = format!("autotune_{key:016x}");
    let base = native.baseline(&sample, program).ok()?;
    let mut rng = Lcg::new(key ^ TUNE_SEED);
    let mut best: Option<([usize; KNOB_COUNT], i64)> = None;
    for index in 0..MICRO_SHOTS {
        let offset = f32::from(u16::try_from(index).unwrap_or(0));
        let heat = offset.mul_add(-HEAT_STEP, HEAT_START).max(HEAT_FLOOR);
        let decision = hemisphere.sample(graph, heat, &mut rng);
        let options = options_for(&decision.choices);
        let mut optimized = program.clone();
        bpc_mir::optimize_program_with_options(&mut optimized, &options);
        if bpc_mir::verify_program(&optimized, "auto_tune.bplus").is_err() {
            continue;
        }
        let (measured, _) = native.candidate(&sample, &optimized);
        let Ok(cycles) = measured else {
            continue;
        };
        let reward = speedup_permille(base, cycles);
        if best.is_none_or(|(_, current)| reward > current) {
            best = Some((decision.choices, reward));
        }
    }
    best
}

fn tune_function(
    cache: &mut PolicyCache,
    hemisphere: &mut OptHemisphere,
    native: &mut NativeCache,
    function: &MirFunction,
) -> bool {
    if function.secret || !harness_safe(function) {
        return false;
    }
    let program = single_program(function);
    let graph = extract_graph(&program);
    let key = feature_hash(&graph.signature());
    if let Some(entry) = cache.lookup(key)
        && entry.reward >= CONFIDENT_REWARD
    {
        return false;
    }
    let Some((choices, reward)) = tune_shots(hemisphere, native, key, &graph, &program) else {
        return false;
    };
    if reward <= 0 {
        return false;
    }
    let decision = hemisphere.trace(&graph, &choices);
    hemisphere.reward_update(&decision, reward, TUNE_LR);
    cache.record(key, choices, reward)
}

pub fn auto_tune_program(root: &Path, program: &MirProgram, profile: Option<&Profile>) -> usize {
    let mut cache = PolicyCache::load(root);
    let mut hemisphere = load_or_seed(root);
    let mut native = NativeCache::new();
    let mut tuned = 0_usize;
    for function in &program.functions {
        if total_hits(profile, &function.name) <= AUTO_TUNE_HITS {
            continue;
        }
        if tune_function(&mut cache, &mut hemisphere, &mut native, function) {
            tuned = tuned.saturating_add(1);
        }
    }
    if tuned > 0 {
        cache.save(root);
        save(root, &hemisphere);
    }
    tuned
}
