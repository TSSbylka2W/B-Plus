use crate::brain_distill::{
    DistillConfig, DistillExample, FIRST_TOKEN_BOOST_TOKENS, encode_example, train_teacher_forced,
    train_teacher_forced_unmeasured,
};
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::AgentTask;

pub const ONLINE_DISTILL_STEPS: usize = 3;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OnlineDistillReport {
    pub paired: bool,
    pub epochs: usize,
    pub teacher_updates: usize,
    pub teacher_ops: usize,
    pub stdp_updates: usize,
    pub backend: String,
    pub correct_before: usize,
    pub correct_after: usize,
}

pub fn online_steps_from_env() -> usize {
    std::env::var("BPC_ONLINE_DISTILL_STEPS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .map_or(ONLINE_DISTILL_STEPS, |steps| steps.clamp(3, 5))
}

fn response_rewards(len: usize) -> Vec<i32> {
    (0..len)
        .map(|index| {
            if index < FIRST_TOKEN_BOOST_TOKENS {
                800
            } else {
                200
            }
        })
        .collect()
}

fn distill_examples_with(
    examples: &[DistillExample],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
    measure: bool,
) -> OnlineDistillReport {
    if examples.is_empty() {
        return OnlineDistillReport::default();
    }
    let config = DistillConfig {
        epochs: steps.clamp(1, 5),
        ..DistillConfig::default()
    };
    let report = if measure {
        train_teacher_forced(brain, tokenizer, examples, &config)
    } else {
        train_teacher_forced_unmeasured(brain, tokenizer, examples, &config)
    };
    let mut ops = Vec::new();
    for example in examples {
        let rewards = response_rewards(example.response.len());
        crate::gpu_brain::collect_token_reward_ops(
            brain,
            &example.prompt,
            &example.response,
            &rewards,
            &mut ops,
        );
    }
    let stdp_updates = if ops.is_empty() {
        0
    } else {
        crate::gpu_brain::train_brain(brain, &ops).updates
    };
    OnlineDistillReport {
        paired: true,
        epochs: report.epochs,
        teacher_updates: report.updates,
        teacher_ops: report.ops,
        stdp_updates,
        backend: report.backend,
        correct_before: report.correct_before,
        correct_after: report.correct_after,
    }
}

fn distill_examples(
    examples: &[DistillExample],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    distill_examples_with(examples, brain, tokenizer, steps, true)
}

pub fn distill_pair(
    prompt: &str,
    source: &str,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let Some(example) = encode_example(tokenizer, prompt, source) else {
        return OnlineDistillReport::default();
    };
    distill_examples(std::slice::from_ref(&example), brain, tokenizer, steps)
}

pub fn distill_tokens_pair(
    prompt_tokens: &[u32],
    source: &str,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let Some(example) =
        crate::brain_distill::encode_example_tokens(tokenizer, prompt_tokens, source)
    else {
        return OnlineDistillReport::default();
    };
    distill_examples(std::slice::from_ref(&example), brain, tokenizer, steps)
}

pub fn distill_tokens_batch(
    pairs: &[(Vec<u32>, String)],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let examples: Vec<DistillExample> = pairs
        .iter()
        .filter_map(|(tokens, source)| {
            crate::brain_distill::encode_example_tokens(tokenizer, tokens, source)
        })
        .collect();
    distill_examples(&examples, brain, tokenizer, steps)
}

pub fn distill_tokens_batch_weighted(
    pairs: &[(Vec<u32>, String, i32)],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let examples: Vec<DistillExample> = pairs
        .iter()
        .filter_map(|(tokens, source, weight)| {
            let mut example =
                crate::brain_distill::encode_example_tokens(tokenizer, tokens, source)?;
            example.weight = (*weight).clamp(1, 8);
            Some(example)
        })
        .collect();
    distill_examples(&examples, brain, tokenizer, steps)
}

pub fn distill_tokens_batch_weighted_unmeasured(
    pairs: &[(Vec<u32>, String, i32)],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let examples: Vec<DistillExample> = pairs
        .iter()
        .filter_map(|(tokens, source, weight)| {
            let mut example =
                crate::brain_distill::encode_example_tokens(tokenizer, tokens, source)?;
            example.weight = (*weight).clamp(1, 8);
            Some(example)
        })
        .collect();
    distill_examples_with(&examples, brain, tokenizer, steps, false)
}

pub fn distill_batch(
    pairs: &[(String, String)],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let examples: Vec<DistillExample> = pairs
        .iter()
        .filter_map(|(prompt, source)| encode_example(tokenizer, prompt, source))
        .collect();
    distill_examples(&examples, brain, tokenizer, steps)
}

pub fn distill_task(
    task: &AgentTask,
    source: &str,
    brain: &mut BrainModel,
    steps: usize,
) -> OnlineDistillReport {
    let tokenizer = CodeTokenizer::seeded();
    let prompt = crate::distill_data::prompt_text(task);
    distill_pair(&prompt, source, brain, &tokenizer, steps)
}

#[cfg(test)]
mod tests {
    use super::{distill_pair, online_steps_from_env};
    use crate::brain_model::{BrainModel, BrainShape};
    use crate::code_tokenizer::CodeTokenizer;

    #[test]
    fn updates_weights_from_successful_pair() {
        let shape = BrainShape::for_neurons(64).expect("shape");
        let mut brain = BrainModel::new(shape).expect("brain");
        let tokenizer = CodeTokenizer::seeded();
        let before = brain.weights.clone();
        let report = distill_pair(
            "pub fn add(a: i64, b: i64) -> i64  ",
            "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
            &mut brain,
            &tokenizer,
            3,
        );
        assert!(report.paired, "{report:?}");
        assert_eq!(report.epochs, 3);
        assert!(report.teacher_updates > 0, "{report:?}");
        assert!(report.stdp_updates > 0, "{report:?}");
        assert_ne!(brain.weights, before);
    }

    #[test]
    fn clamps_online_steps_to_three_through_five() {
        let steps = online_steps_from_env();
        assert!((3..=5).contains(&steps), "{steps}");
    }
}
