use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::hash_text;
use crate::phase2_evolve::{FormulaSearchOutcome, MAX_VERIFY_PER_SEED, rank_variants};
use crate::phase2_evolve_reinforce::{reinforce_partial, strengthen};
use crate::phase2_evolve_seeds::{FormulaSeed, formula_seeds};
use crate::phase2_evolve_verify::verify_seed_candidates;
use crate::phase2_types::Phase2Config;
use crate::spiking_attention::SpikingAttention;
use crate::Result;
use std::path::Path;

pub const FORMULA_GENERATIONS: usize = 4;
const LEADER_REWARD_FLOOR: i32 = 2000;

struct GenerationOutcome {
    variants: usize,
    verified: usize,
    backend: String,
    improved: Option<(String, i32, usize)>,
    partial_updates: usize,
}

fn evaluate_generation(
    root: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    attention: Option<&SpikingAttention>,
    seed: &FormulaSeed,
    config: &Phase2Config,
    baseline: &str,
    generation: usize,
) -> Result<GenerationOutcome> {
    let mutation_seed = hash_text(&format!("{}:{generation}", seed.signature));
    let raw = crate::formula_mutate::generate_variants(
        baseline,
        config.formula_batch.max(1),
        mutation_seed,
    );
    let variants = raw.len();
    let (backend, ranked) = rank_variants(seed, raw, brain, tokenizer, attention, baseline);
    let pool: Vec<String> = ranked
        .into_iter()
        .take(crate::phase2_select::STATIC_POOL_PER_SEED)
        .collect();
    let verified = pool.len();
    let pool_scores = verify_seed_candidates(seed, &pool, crate::verify_pool::default_workers());
    let (candidates, scores) =
        crate::phase2_select::select_window(pool, pool_scores, MAX_VERIFY_PER_SEED);
    let mut improved = None;
    let mut best_partial: Option<(String, i32)> = None;
    for (index, score) in scores.iter().enumerate() {
        let Some(source) = candidates.get(index) else {
            continue;
        };
        if source == baseline || source == seed.source {
            continue;
        }
        if score.passed && score.improved {
            let (boosted, updates) =
                strengthen(root, brain, tokenizer, seed, source, score.reward_milli)?;
            improved = Some((source.clone(), boosted, updates));
            break;
        }
        if score.progress_milli > 0
            && best_partial
                .as_ref()
                .is_none_or(|(_, best)| score.reward_milli > *best)
        {
            best_partial = Some((source.clone(), score.reward_milli));
        }
    }
    let mut partial_updates = 0_usize;
    if improved.is_none()
        && let Some((source, reward_milli)) = best_partial
    {
        partial_updates = reinforce_partial(brain, tokenizer, &source, reward_milli);
    }
    Ok(GenerationOutcome {
        variants,
        verified,
        backend,
        improved,
        partial_updates,
    })
}

struct SeedSummary {
    variants: usize,
    verified: usize,
    improved: usize,
    saved: usize,
    best_reward_milli: i32,
    stdp_updates: usize,
    backend: String,
}

fn evolve_seed(
    root: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    attention: Option<&SpikingAttention>,
    seed: &FormulaSeed,
    config: &Phase2Config,
) -> Result<SeedSummary> {
    let mut summary = SeedSummary {
        variants: 0,
        verified: 0,
        improved: 0,
        saved: 0,
        best_reward_milli: 0,
        stdp_updates: 0,
        backend: String::new(),
    };
    let mut leader: Option<String> = None;
    for generation in 0..FORMULA_GENERATIONS {
        let baseline = if generation == 0 {
            seed.source.to_owned()
        } else {
            let Some(current) = leader.clone() else {
                break;
            };
            current
        };
        let outcome = evaluate_generation(
            root,
            brain,
            tokenizer,
            attention,
            seed,
            config,
            &baseline,
            generation,
        )?;
        summary.variants = summary.variants.saturating_add(outcome.variants);
        summary.verified = summary.verified.saturating_add(outcome.verified);
        if summary.backend.is_empty() || outcome.backend == "gpu-wgpu" {
            summary.backend = outcome.backend;
        }
        summary.stdp_updates = summary.stdp_updates.saturating_add(outcome.partial_updates);
        if let Some((source, reward, updates)) = outcome.improved {
            summary.improved = summary.improved.saturating_add(1);
            summary.saved = summary.saved.saturating_add(1);
            summary.stdp_updates = summary.stdp_updates.saturating_add(updates);
            summary.best_reward_milli = summary.best_reward_milli.max(reward);
            if reward > LEADER_REWARD_FLOOR {
                leader = Some(source);
            } else {
                break;
            }
        } else if leader.is_none() {
            break;
        }
    }
    Ok(summary)
}

pub fn run_formula_evolution(
    root: &Path,
    config: &Phase2Config,
    brain: &mut BrainModel,
) -> Result<FormulaSearchOutcome> {
    let seeds = formula_seeds();
    let count = config.formula_seeds.min(seeds.len());
    let mut outcome = FormulaSearchOutcome::default();
    if count == 0 {
        return Ok(outcome);
    }
    let tokenizer = CodeTokenizer::seeded();
    let attention = SpikingAttention::new().ok();
    for seed in seeds.iter().take(count) {
        let current = evolve_seed(
            root,
            brain,
            &tokenizer,
            attention.as_ref(),
            seed,
            config,
        )?;
        outcome.seeds = outcome.seeds.saturating_add(1);
        outcome.variants = outcome.variants.saturating_add(current.variants);
        outcome.verified = outcome.verified.saturating_add(current.verified);
        outcome.improved = outcome.improved.saturating_add(current.improved);
        outcome.saved = outcome.saved.saturating_add(current.saved);
        outcome.stdp_updates = outcome.stdp_updates.saturating_add(current.stdp_updates);
        outcome.best_reward_milli = outcome.best_reward_milli.max(current.best_reward_milli);
        if outcome.backend.is_empty() || current.backend == "gpu-wgpu" {
            outcome.backend = current.backend;
        }
    }
    Ok(outcome)
}
