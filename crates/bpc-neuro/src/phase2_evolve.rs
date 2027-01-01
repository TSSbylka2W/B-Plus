use crate::Result;
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::AXIS_CONTRACT;
use crate::phase2_evolve_seeds::FormulaSeed;
use crate::phase2_types::Phase2Config;
use crate::spiking_attention::{
    AttentionConfig, AttentionState, KV_DIM, SpikingAttention, pack_event,
};
use crate::spiking_attention_cpu::run_cpu_reference;
use std::path::Path;

pub const MAX_VERIFY_PER_SEED: usize = 24;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FormulaSearchOutcome {
    pub seeds: usize,
    pub variants: usize,
    pub verified: usize,
    pub improved: usize,
    pub saved: usize,
    pub best_reward_milli: i32,
    pub stdp_updates: usize,
    pub backend: String,
}

fn deduplicate(sources: Vec<String>, baseline: &str) -> Vec<String> {
    let mut out = Vec::new();
    for source in sources {
        if !out.iter().any(|item| item == &source) {
            out.push(source);
        }
    }
    if !out.iter().any(|item| item == baseline) {
        out.push(baseline.to_owned());
    }
    out
}

fn snn_score(brain: &BrainModel, tokens: &[u32]) -> i64 {
    let mut score = 0_i64;
    for (index, &token) in tokens.iter().enumerate() {
        let context = tokens.get(..index).unwrap_or(&[]);
        let local = i64::from(brain.transition_score(context, token));
        score = score.saturating_add(local.saturating_mul(4));
    }
    score
}

fn attention_score(state: &AttentionState, row: usize, tokens: &[u32]) -> i64 {
    if state.batch == 0 {
        return 0;
    }
    let mut score = 0_i64;
    for &token in tokens {
        let readout = i64::from(state.readout(row, AXIS_CONTRACT, token)) / 64;
        score = score.saturating_add(readout);
    }
    score
}

fn attention_rows(
    attention: Option<&SpikingAttention>,
    rows: &[Vec<u32>],
) -> (String, AttentionState) {
    if rows.is_empty() {
        return ("cpu-reference".to_owned(), AttentionState::zero(0, KV_DIM));
    }
    let steps = rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 96);
    let events: Vec<u32> = rows
        .iter()
        .flat_map(|row| {
            (0..steps)
                .map(move |offset| pack_event(AXIS_CONTRACT, row.get(offset).copied().unwrap_or(0)))
        })
        .collect();
    let Ok(config) = AttentionConfig::new(rows.len(), steps, KV_DIM) else {
        return (
            "cpu-reference".to_owned(),
            AttentionState::zero(rows.len(), KV_DIM),
        );
    };
    if let Some(gpu) = attention
        && let Ok(state) = gpu.run(&config, &events)
    {
        return ("gpu-wgpu".to_owned(), state);
    }
    if let Ok(state) = run_cpu_reference(&config, &events) {
        return ("cpu-reference".to_owned(), state);
    }
    (
        "cpu-reference".to_owned(),
        AttentionState::zero(rows.len(), KV_DIM),
    )
}

pub fn rank_variants(
    _seed: &FormulaSeed,
    raw: Vec<String>,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    attention: Option<&SpikingAttention>,
    baseline: &str,
) -> (String, Vec<String>) {
    let variants = deduplicate(raw, baseline);
    let rows: Vec<Vec<u32>> = variants
        .iter()
        .map(|source| tokenizer.encode(source).into_iter().take(96).collect())
        .collect();
    let (backend, state) = attention_rows(attention, &rows);
    let base_cost = crate::neuro_agent_opt::estimate_cost(baseline);
    let base_len = i64::try_from(baseline.len()).unwrap_or(i64::MAX);
    let mut scored: Vec<(i64, usize, String)> = variants
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            let tokens: &[u32] = rows.get(index).map_or(&[], Vec::as_slice);
            let brain_part = snn_score(brain, tokens).saturating_mul(4);
            let attn_part = attention_score(&state, index, tokens);
            let cost_gain = base_cost
                .saturating_sub(crate::neuro_agent_opt::estimate_cost(&source))
                .saturating_mul(256);
            let len_gain = base_len
                .saturating_sub(i64::try_from(source.len()).unwrap_or(i64::MAX))
                .saturating_mul(64);
            let score = brain_part
                .saturating_add(attn_part)
                .saturating_add(cost_gain)
                .saturating_add(len_gain);
            (score, index, source)
        })
        .collect();
    scored.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    let limit = MAX_VERIFY_PER_SEED.min(scored.len());
    if limit > 0 {
        let cost = |item: &(i64, usize, String)| {
            (crate::neuro_agent_opt::estimate_cost(&item.2), item.2.len())
        };
        let best = (0..scored.len())
            .min_by_key(|&position| cost(&scored[position]))
            .unwrap_or(0);
        if best >= limit {
            scored.swap(best, limit.saturating_sub(1));
        }
    }
    (
        backend,
        scored.into_iter().map(|(_, _, source)| source).collect(),
    )
}

pub fn run_formula_search(
    root: &Path,
    config: &Phase2Config,
    brain: &mut BrainModel,
) -> Result<FormulaSearchOutcome> {
    crate::phase2_evolve_cycle::run_formula_evolution(root, config, brain)
}

#[cfg(test)]
mod tests {
    use super::run_formula_search;
    use crate::brain_model::{BrainModel, BrainShape};
    use crate::phase2_types::Phase2Config;

    #[test]
    fn evolves_formula_and_stores_l6_pattern() {
        let root = std::env::temp_dir().join(format!("bpc-formula-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let shape = BrainShape::new(16, 1).unwrap_or(BrainShape {
            neurons: 16,
            layers: 1,
        });
        let mut brain = BrainModel::new(shape).unwrap_or(BrainModel {
            shape,
            weights: Vec::new(),
        });
        let config = Phase2Config {
            batch: 4,
            iterations: 1,
            max_tasks: 1,
            clippy: false,
            formula_batch: 16,
            formula_seeds: 1,
            distill_epochs: 0,
            distill_max_examples: 0,
        };
        let outcome = run_formula_search(&root, &config, &mut brain);
        assert!(outcome.is_ok());
        if let Ok(report) = outcome {
            assert!(report.variants >= 16);
            assert!(report.improved >= 1, "{report:?}");
            assert!(report.best_reward_milli > 2000, "{report:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
