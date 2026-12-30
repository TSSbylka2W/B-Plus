use crate::snn_core::SnnCore;
use crate::spike7d::{SpikeState7D, token_state};
use crate::stdp::StdpTrainer;
use crate::tokenizer::Tokenizer;
use crate::{u32_to_usize, usize_to_u64};

pub const CONTEXT_WINDOW: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StepReport {
    pub step: usize,
    pub target: u32,
    pub predicted: u32,
    pub loss: u32,
    pub reward: i16,
    pub reward_derivative: i64,
    pub updates: u64,
}

pub fn context_state(tokenizer: &Tokenizer, context: &[u32]) -> SpikeState7D {
    let mut state = SpikeState7D::empty();
    let start = context.len().saturating_sub(CONTEXT_WINDOW);
    let Some(window) = context.get(start..) else {
        return state;
    };
    for (offset, id) in window.iter().enumerate() {
        let piece = tokenizer.token_str(*id).unwrap_or("");
        let token = token_state(u32_to_usize(*id), piece);
        let role = usize_to_u64(offset).saturating_add(1);
        let bound = token.bind_role(role);
        state.union_assign(&bound);
    }
    state
}

fn argmax(logits: &[i16], limit: usize) -> Option<usize> {
    let mut best: Option<(i16, usize)> = None;
    for (index, &score) in logits.iter().take(limit).enumerate() {
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, index));
        }
    }
    best.map(|(_, index)| index)
}

fn loss_gap(logits: &[i16], target: usize, predicted: usize) -> u32 {
    let target_score = logits.get(target).copied().unwrap_or(i16::MIN);
    let predicted_score = logits.get(predicted).copied().unwrap_or(i16::MIN);
    let gap = i32::from(predicted_score)
        .saturating_sub(i32::from(target_score))
        .max(0);
    u32::try_from(gap).unwrap_or(u32::MAX)
}

pub fn token_step(
    core: &mut SnnCore,
    trainer: &mut StdpTrainer,
    tokenizer: &Tokenizer,
    context: &[u32],
    target: u32,
    step: usize,
) -> StepReport {
    let state = context_state(tokenizer, context);
    let output = core.forward(&state);
    let vocab_limit = tokenizer.len().min(output.logits.len());
    let predicted = argmax(&output.logits, vocab_limit).unwrap_or(0);
    let predicted_id = crate::usize_to_u32(predicted);
    let loss = loss_gap(&output.logits, u32_to_usize(target), predicted);
    let correlated = predicted_id == target;
    let gradient =
        trainer.margin_reward_derivative(core, &output.trace, u32_to_usize(target), predicted, 1);
    let before = trainer.stats.updates;
    let _ = trainer.reinforce_target(core, &output.trace, u32_to_usize(target), predicted, 1);
    let updates = trainer.stats.updates.saturating_sub(before);
    if correlated {
        trainer.stats.reinforced = trainer.stats.reinforced.saturating_add(1);
    } else {
        trainer.stats.suppressed = trainer.stats.suppressed.saturating_add(1);
    }
    StepReport {
        step,
        target,
        predicted: predicted_id,
        loss,
        reward: if correlated { 1 } else { -1 },
        reward_derivative: gradient,
        updates,
    }
}

pub fn sequence_steps(
    core: &mut SnnCore,
    trainer: &mut StdpTrainer,
    tokenizer: &Tokenizer,
    tokens: &[u32],
    start_step: usize,
) -> Vec<StepReport> {
    let mut reports = Vec::new();
    if tokens.len() < 2 {
        return reports;
    }
    for index in 1..tokens.len() {
        let Some(target) = tokens.get(index).copied() else {
            break;
        };
        let Some(context) = tokens.get(..index) else {
            break;
        };
        let step = start_step.saturating_add(reports.len());
        reports.push(token_step(core, trainer, tokenizer, context, target, step));
    }
    reports
}

#[cfg(test)]
mod tests {
    use super::token_step;
    use crate::snn_core::SnnCore;
    use crate::stdp::StdpTrainer;
    use crate::tokenizer::Tokenizer;

    #[test]
    fn token_step_reports_and_updates() {
        let tokenizer = Tokenizer::seeded();
        let mut core = SnnCore::with_sizes(&[1792, 2048]);
        let mut trainer = StdpTrainer::new();
        let ids = tokenizer.encode("fn main");
        assert!(ids.len() >= 2);
        let context = ids.get(..1).unwrap_or(&[]);
        let target = ids.get(1).copied().unwrap_or(0);
        let before = core.layers[0].weights.len();
        let report = token_step(&mut core, &mut trainer, &tokenizer, context, target, 1);
        assert_eq!(report.target, target);
        assert_eq!(report.step, 1);
        assert_eq!(core.layers[0].weights.len(), before);
        assert!(report.updates > 0);
    }
}
