use crate::brain_distill::encode_example;
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::verify_pool_types::{REWARD_SUCCESS_MILLI, Reward, partial_progress_milli};

pub const SELECTIVE_RISK_MAX_MILLI: i32 = 700;
pub const PROGRESS_ADMIT_MILLI: i32 = 300;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RiskDecision {
    pub admitted: bool,
    pub risk_milli: i32,
    pub reward_milli: i32,
}

fn clamp_milli(value: i32) -> i32 {
    value.clamp(0, REWARD_SUCCESS_MILLI)
}

pub fn assess(
    compiled: bool,
    passed: u32,
    total: u32,
    quality_ok: bool,
    syntax_errors: usize,
) -> RiskDecision {
    if !compiled || syntax_errors > 0 || total == 0 {
        return RiskDecision {
            admitted: false,
            risk_milli: 1000,
            reward_milli: 0,
        };
    }
    let reward = clamp_milli(partial_progress_milli(
        compiled,
        passed,
        total,
        quality_ok,
    ));
    let risk = clamp_milli(1000 - reward);
    RiskDecision {
        admitted: passed > 0 && risk <= SELECTIVE_RISK_MAX_MILLI,
        risk_milli: risk,
        reward_milli: reward,
    }
}

pub fn assess_reward(reward: &Reward) -> RiskDecision {
    if reward.passed {
        return RiskDecision {
            admitted: true,
            risk_milli: 0,
            reward_milli: REWARD_SUCCESS_MILLI,
        };
    }
    let progress = clamp_milli(reward.progress_milli);
    let risk = clamp_milli(1000 - progress);
    RiskDecision {
        admitted: progress >= PROGRESS_ADMIT_MILLI
            && reward.syntax_errors == 0
            && risk <= SELECTIVE_RISK_MAX_MILLI,
        risk_milli: risk,
        reward_milli: progress,
    }
}

pub fn gradient_token_rewards(rewards: &mut [i32], reward_milli: i32) {
    let scale = clamp_milli(reward_milli);
    for reward in rewards {
        *reward = reward.saturating_mul(scale) / REWARD_SUCCESS_MILLI;
    }
}

pub fn apply_gradient(
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    prompt: &str,
    source: &str,
    decision: RiskDecision,
) -> usize {
    if !decision.admitted || decision.reward_milli <= 0 {
        return 0;
    }
    let Some(example) = encode_example(tokenizer, prompt, source) else {
        return 0;
    };
    if example.response.is_empty() {
        return 0;
    }
    let rewards = vec![decision.reward_milli; example.response.len()];
    crate::gpu_brain::apply_token_rewards(brain, &example.prompt, &example.response, &rewards)
}

#[cfg(test)]
mod tests {
    use super::{
        PROGRESS_ADMIT_MILLI, SELECTIVE_RISK_MAX_MILLI, apply_gradient, assess, assess_reward,
        gradient_token_rewards,
    };
    use crate::brain_model::{BrainModel, BrainShape};
    use crate::code_tokenizer::CodeTokenizer;
    use crate::verify_pool_types::Reward;

    #[test]
    fn admits_progress_gradient_and_rejects_hallucinations() {
        let third = assess(true, 1, 3, false, 0);
        let two_thirds = assess(true, 2, 3, false, 0);
        let full = assess(true, 3, 3, true, 0);
        assert!(third.admitted, "{third:?}");
        assert!(two_thirds.admitted, "{two_thirds:?}");
        assert!(full.admitted, "{full:?}");
        assert!(third.reward_milli < two_thirds.reward_milli);
        assert!(two_thirds.reward_milli < full.reward_milli);
        assert!(third.risk_milli <= SELECTIVE_RISK_MAX_MILLI);
        assert!(PROGRESS_ADMIT_MILLI <= third.reward_milli);
        assert!(!assess(true, 0, 3, false, 0).admitted);
        assert!(!assess(false, 2, 3, false, 0).admitted);
        assert!(!assess(true, 2, 3, false, 1).admitted);
    }

    #[test]
    fn gates_token_rewards_by_progress_gradient_and_risk() {
        let mut rewards = vec![400, 600, -200];
        gradient_token_rewards(&mut rewards, 500);
        assert_eq!(rewards, vec![200, 300, -100]);
        let reward = Reward {
            value_milli: 350,
            progress_milli: 350,
            passed: false,
            ..Reward::default()
        };
        let decision = assess_reward(&reward);
        assert!(decision.admitted, "{decision:?}");
        assert_eq!(
            assess_reward(&Reward {
                progress_milli: 100,
                ..Reward::default()
            })
            .admitted,
            false
        );
    }

    #[test]
    fn applies_selective_gradient_to_brain_weights() {
        let shape = BrainShape::new(64, 1).expect("shape");
        let mut brain = BrainModel::new(shape).expect("brain");
        let tokenizer = CodeTokenizer::seeded();
        let before = brain.weights.clone();
        let blocked = assess(true, 0, 3, false, 0);
        assert_eq!(
            apply_gradient(
                &mut brain,
                &tokenizer,
                "pub fn add(a: i64, b: i64) -> i64 ",
                "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
                blocked,
            ),
            0
        );
        assert_eq!(brain.weights, before);
        let admitted = assess(true, 1, 3, false, 0);
        let updates = apply_gradient(
            &mut brain,
            &tokenizer,
            "pub fn add(a: i64, b: i64) -> i64 ",
            "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
            admitted,
        );
        assert!(updates > 0, "{updates}");
        assert_ne!(brain.weights, before);
    }
}
