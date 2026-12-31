use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::phase2_evolve_seeds::FormulaSeed;
use crate::verify_pool_types::{REWARD_FLOOR_MILLI, REWARD_SUCCESS_MILLI, Reward};
use crate::Result;
use std::path::Path;

pub fn reinforce_partial(
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    source: &str,
    reward_milli: i32,
) -> usize {
    let reward = Reward {
        value_milli: reward_milli.clamp(
            REWARD_FLOOR_MILLI,
            REWARD_SUCCESS_MILLI.saturating_sub(1),
        ),
        passed: false,
        ..Reward::default()
    };
    let (tokens, rewards) = crate::verify_pool::dense_reward_vectors(tokenizer, source, &reward);
    crate::gpu_brain::apply_token_rewards(brain, &tokens, &tokens, &rewards)
}

pub fn strengthen(
    root: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    seed: &FormulaSeed,
    source: &str,
    reward_milli: i32,
) -> Result<(i32, usize)> {
    let boosted = reward_milli.saturating_mul(2).saturating_add(1).max(2001);
    let reward = Reward {
        passed: true,
        value_milli: boosted,
        ..Reward::default()
    };
    let (tokens, rewards) = crate::verify_pool::dense_reward_vectors(tokenizer, source, &reward);
    let updates = crate::gpu_brain::apply_token_rewards(brain, &tokens, &tokens, &rewards);
    let _ = crate::vault_bridge_opt::record_formula(
        root,
        seed.name,
        seed.source,
        source,
        boosted,
    )?;
    Ok((boosted, updates))
}
