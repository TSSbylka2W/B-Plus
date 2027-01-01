use crate::opt_twist::harvest;
use crate::opt_twist::harvest::HarvestQueue;
use crate::opt_twist_cache::{PolicyCache, feature_hash};
use crate::opt_twist_graph::{GraphFeatures, extract_graph};
use crate::opt_twist_hemisphere::{Lcg, OptHemisphere};
use crate::opt_twist_policy::{best_value_decision, options_for};
use crate::opt_twist_weights::load_or_seed;
use bpc_mir::{
    BlockPolicy, Loop, MirBlockId, MirFunction, MirProgram, MirTerminator, OptimizeOptions,
    Profile, ScopePolicy,
};
use std::collections::HashMap;
use std::path::Path;

const RAW_BLOCK_BUDGET: usize = 96;
const SENTINEL: usize = 1_000_000;
const KEY_MIX: u64 = 0x9e37_79b9_7f4a_7c15;

struct SelectResult {
    key: u64,
    options: OptimizeOptions,
    hit: bool,
    value: f32,
}

fn select_graph(
    hemisphere: &OptHemisphere,
    cache: &mut PolicyCache,
    graph: &GraphFeatures,
    extra: u64,
) -> SelectResult {
    let key = feature_hash(&graph.signature()) ^ extra.wrapping_mul(KEY_MIX);
    if let Some(entry) = cache.lookup(key) {
        return SelectResult {
            key,
            options: options_for(&entry.choices),
            hit: true,
            value: f32::INFINITY,
        };
    }
    let mut rng = Lcg::new(key ^ 0x5343_4f50_4500_0001);
    let decision = best_value_decision(hemisphere, graph, &mut rng);
    let value = hemisphere.value(&decision);
    SelectResult {
        key,
        options: options_for(&decision.choices),
        hit: false,
        value,
    }
}

fn remap_terminator(terminator: &mut Option<MirTerminator>, map: &HashMap<usize, usize>) {
    let Some(current) = terminator.as_mut() else {
        return;
    };
    let map_id = |id: MirBlockId| {
        map.get(&id.index())
            .copied()
            .map_or_else(|| MirBlockId::new(SENTINEL), MirBlockId::new)
    };
    match current {
        MirTerminator::Goto(target) => *target = map_id(*target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            *then_block = map_id(*then_block);
            *else_block = map_id(*else_block);
        }
        MirTerminator::Return(_) | MirTerminator::Unreachable => {}
    }
}

fn subset_function(function: &MirFunction, keep: &[usize]) -> MirFunction {
    let mut map = HashMap::new();
    for (new_index, old_index) in keep.iter().enumerate() {
        map.insert(*old_index, new_index);
    }
    let mut clone = function.clone();
    let mut blocks = Vec::with_capacity(keep.len());
    for old_index in keep {
        let Some(block) = function.blocks.get(*old_index) else {
            continue;
        };
        let mut block = block.clone();
        remap_terminator(&mut block.terminator, &map);
        blocks.push(block);
    }
    clone.blocks = blocks;
    let entry = map.get(&function.entry.index()).copied().unwrap_or(0);
    clone.entry = MirBlockId::new(entry);
    clone
}

fn loop_program(function: &MirFunction, item: &Loop) -> MirProgram {
    let subset = subset_function(function, &item.nodes);
    MirProgram {
        globals: Vec::new(),
        functions: vec![subset],
        builtins: Vec::new(),
    }
}

fn block_program(function: &MirFunction, index: usize) -> Option<MirProgram> {
    let block = function.blocks.get(index)?.clone();
    let mut subset = function.clone();
    subset.blocks = vec![block];
    subset.entry = MirBlockId::new(0);
    for block in &mut subset.blocks {
        remap_terminator(&mut block.terminator, &HashMap::new());
    }
    Some(MirProgram {
        globals: Vec::new(),
        functions: vec![subset],
        builtins: Vec::new(),
    })
}

fn loop_hot(hits: &[u64], nodes: &[usize], blocks: usize) -> Option<bool> {
    if hits.len() < blocks {
        return None;
    }
    let total: u64 = nodes.iter().filter_map(|index| hits.get(*index)).sum();
    Some(total > 0)
}

fn adjust_loop_profile(
    mut options: OptimizeOptions,
    hits: Option<&[u64]>,
    item: &Loop,
    blocks: usize,
) -> OptimizeOptions {
    let Some(hits) = hits else {
        return options;
    };
    match loop_hot(hits, &item.nodes, blocks) {
        Some(true) => {
            options.flags |= OptimizeOptions::VECTORIZE_SECOND;
        }
        Some(false) => {
            options.flags &= !(OptimizeOptions::VECTORIZE_FIRST
                | OptimizeOptions::VECTORIZE_SECOND
                | OptimizeOptions::FORCE_UNROLL);
        }
        None => {}
    }
    options
}

fn block_policy_for(
    hemisphere: &OptHemisphere,
    cache: &mut PolicyCache,
    function: &MirFunction,
    index: usize,
    hits: Option<&[u64]>,
) -> Option<BlockPolicy> {
    let program = block_program(function, index)?;
    let graph = extract_graph(&program);
    let options = select_graph(hemisphere, cache, &graph, 0x424c_4f43_4b00_0001).options;
    let cold_block = hits.is_some_and(|hits| {
        hits.len() >= function.blocks.len() && hits.get(index).copied().unwrap_or(0) == 0
    });
    let speculate = !cold_block && options.speculate_branches();
    let pack = !cold_block && options.pack_scalars();
    Some(BlockPolicy { speculate, pack })
}

fn hits_total(hits: Option<&[u64]>) -> u64 {
    hits.map_or(0_u64, |values| {
        values.iter().copied().fold(0_u64, u64::saturating_add)
    })
}

fn loop_hits_total(hits: Option<&[u64]>, nodes: &[usize]) -> u64 {
    hits.map_or(0_u64, |values| {
        nodes
            .iter()
            .filter_map(|index| values.get(*index))
            .copied()
            .fold(0_u64, u64::saturating_add)
    })
}

pub fn select_program_policy(
    root: &Path,
    program: &MirProgram,
    profile: Option<&Profile>,
) -> ScopePolicy {
    select_program_policy_with_source(root, program, profile, None)
}

pub fn select_program_policy_with_source(
    root: &Path,
    program: &MirProgram,
    profile: Option<&Profile>,
    source_path: Option<&Path>,
) -> ScopePolicy {
    let hemisphere = load_or_seed(root);
    let mut cache = PolicyCache::load(root);
    let harvesting = harvest::flag_enabled();
    let mut harvest_queue = HarvestQueue::load(root);
    let source = if harvesting {
        harvest::load_source(source_path)
    } else {
        String::new()
    };
    let mut policy = ScopePolicy::default();
    for function in &program.functions {
        if function.secret {
            continue;
        }
        let single = MirProgram {
            globals: Vec::new(),
            functions: vec![function.clone()],
            builtins: Vec::new(),
        };
        let graph = extract_graph(&single);
        let selection = select_graph(&hemisphere, &mut cache, &graph, 0);
        policy
            .functions
            .insert(function.name.clone(), selection.options);
        let hits = profile.and_then(|value| value.hits(&function.name));
        if harvesting {
            harvest::maybe_push(
                &mut harvest_queue,
                &harvest::PushRequest {
                    name: &function.name,
                    kind: harvest::KIND_FUNCTION,
                    hits: hits_total(hits),
                    key: selection.key,
                    hit: selection.hit,
                    value: selection.value,
                    graph: &graph,
                    source: &source,
                },
            );
        }
        for item in bpc_mir::find_loops(function) {
            let loop_graph = extract_graph(&loop_program(function, &item));
            let loop_selection = select_graph(
                &hemisphere,
                &mut cache,
                &loop_graph,
                u64::try_from(item.header).unwrap_or(0),
            );
            if harvesting {
                let loop_name = format!("{}#loop{}", function.name, item.header);
                harvest::maybe_push(
                    &mut harvest_queue,
                    &harvest::PushRequest {
                        name: &loop_name,
                        kind: harvest::KIND_LOOP,
                        hits: loop_hits_total(hits, &item.nodes),
                        key: loop_selection.key,
                        hit: loop_selection.hit,
                        value: loop_selection.value,
                        graph: &loop_graph,
                        source: &source,
                    },
                );
            }
            let adjusted =
                adjust_loop_profile(loop_selection.options, hits, &item, function.blocks.len());
            policy
                .loops
                .insert((function.name.clone(), item.header), adjusted);
            policy.devices.insert(
                (function.name.clone(), item.header),
                crate::gpu_opt_dispatch::select_loop_device(function, &item, hits),
            );
        }
        let limit = function.blocks.len().min(RAW_BLOCK_BUDGET);
        for index in 0..limit {
            if let Some(block) = block_policy_for(&hemisphere, &mut cache, function, index, hits) {
                policy.blocks.insert((function.name.clone(), index), block);
            }
        }
    }
    if harvesting {
        harvest_queue.save(root);
    }
    policy
}
