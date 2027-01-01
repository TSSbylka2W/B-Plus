use crate::brain_model::BrainModel;
use crate::brain_model_logits::full_token_logits;
use crate::code_tokenizer::CodeTokenizer;

pub const SURPRISE_DEEP_MILLI: i32 = 420;
pub const SPREAD_DEEP_MILLI: i32 = 380;
const MAX_STEPS: usize = 12;
const CONTEXT_WINDOW: usize = 8;
const ERROR_RANK_SCALE: i64 = 16;
const MARGIN_SCALE: i64 = 64;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SurpriseReport {
    pub blocks: usize,
    pub tokens: usize,
    pub mean_milli: i32,
    pub peak_milli: i32,
    pub spread_milli: i32,
    pub high_blocks: usize,
    pub confident: bool,
}

fn block_count(source: &str) -> usize {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
        .max(1)
}

fn token_error_and_uncertainty(logits: &[i64], target: u32) -> (i32, i32) {
    let target_value = logits
        .get(usize::try_from(target).unwrap_or(0))
        .copied()
        .unwrap_or(i64::MIN);
    let mut rank = 0_i64;
    let mut best = i64::MIN;
    let mut second = i64::MIN;
    for &value in logits {
        if value > target_value {
            rank = rank.saturating_add(1);
        }
        if value > best {
            second = best;
            best = value;
        } else if value > second {
            second = value;
        }
    }
    let error = if rank == 0 {
        0
    } else {
        rank.saturating_mul(1000) / ERROR_RANK_SCALE
    };
    let margin = if second == i64::MIN {
        0
    } else {
        best.saturating_sub(second).max(0)
    };
    let uncertainty = 1000_i64 - margin.min(MARGIN_SCALE) * 1000 / MARGIN_SCALE;
    (
        i32::try_from(error.clamp(0, 1000)).unwrap_or(1000),
        i32::try_from(uncertainty.clamp(0, 1000)).unwrap_or(1000),
    )
}

fn advance_block(piece: &str, current: usize, blocks: usize) -> usize {
    let newlines = piece.bytes().filter(|byte| *byte == b'\n').count();
    current
        .saturating_add(newlines)
        .min(blocks.saturating_sub(1))
}

pub fn measure_source_surprise(
    model: &BrainModel,
    tokenizer: &CodeTokenizer,
    signature: &str,
    source: &str,
) -> SurpriseReport {
    let blocks = block_count(source);
    let source_tokens = tokenizer.encode(source);
    let steps = source_tokens.len().min(MAX_STEPS);
    if steps == 0 {
        return SurpriseReport {
            blocks,
            tokens: 0,
            mean_milli: 1000,
            peak_milli: 1000,
            spread_milli: 1000,
            high_blocks: blocks,
            confident: false,
        };
    }
    let prefix = tokenizer.encode(signature);
    let vocab = tokenizer.len();
    let mut totals = vec![0_i64; blocks];
    let mut counts = vec![0_i64; blocks];
    let mut spread_total = 0_i64;
    let mut block = 0_usize;
    for position in 0..steps {
        let Some(&target) = source_tokens.get(position) else {
            break;
        };
        let piece = tokenizer.token_str(target).unwrap_or("");
        block = advance_block(piece, block, blocks);
        let mut context: Vec<u32> = prefix
            .iter()
            .rev()
            .take(CONTEXT_WINDOW / 2)
            .rev()
            .copied()
            .collect();
        let history_start = position.saturating_sub(CONTEXT_WINDOW);
        if let Some(history) = source_tokens.get(history_start..position) {
            context.extend(history.iter().rev().take(CONTEXT_WINDOW).rev().copied());
        }
        let logits = full_token_logits(model, &context, vocab);
        let (error, uncertainty) = token_error_and_uncertainty(&logits, target);
        let score = i64::from((error.saturating_add(uncertainty)) / 2);
        if let Some(slot) = totals.get_mut(block) {
            *slot = slot.saturating_add(score);
        }
        if let Some(slot) = counts.get_mut(block) {
            *slot = slot.saturating_add(1);
        }
        spread_total = spread_total.saturating_add(i64::from(uncertainty));
    }
    let mut mean_sum = 0_i64;
    let mut active_blocks = 0_i64;
    let mut peak = 0_i64;
    let mut high = 0_usize;
    for index in 0..blocks {
        let count = counts.get(index).copied().unwrap_or(0);
        let total = totals.get(index).copied().unwrap_or(0);
        if count <= 0 {
            continue;
        }
        let value = total / count;
        mean_sum = mean_sum.saturating_add(value);
        active_blocks = active_blocks.saturating_add(1);
        peak = peak.max(value);
        if value >= i64::from(SURPRISE_DEEP_MILLI) {
            high = high.saturating_add(1);
        }
    }
    let mean = if active_blocks > 0 {
        mean_sum / active_blocks
    } else {
        1000
    };
    let spread = spread_total / i64::try_from(steps).unwrap_or(1);
    let mean_milli = i32::try_from(mean.clamp(0, 1000)).unwrap_or(1000);
    let peak_milli = i32::try_from(peak.clamp(0, 1000)).unwrap_or(1000);
    let spread_milli = i32::try_from(spread.clamp(0, 1000)).unwrap_or(1000);
    SurpriseReport {
        blocks,
        tokens: steps,
        mean_milli,
        peak_milli,
        spread_milli,
        high_blocks: high,
        confident: peak_milli < SURPRISE_DEEP_MILLI && spread_milli < SPREAD_DEEP_MILLI,
    }
}

pub fn should_deepen(report: &SurpriseReport, complex_contract: bool) -> bool {
    complex_contract || !report.confident || report.high_blocks > 0
}

pub fn contract_requires_depth(signature: &str, task_text: &str) -> bool {
    let lower = task_text.to_ascii_lowercase();
    signature.contains("<'")
        || signature.contains("Atomic")
        || lower.contains("atomic")
        || lower.contains("lifetime")
        || lower.contains("lock-free")
}

pub fn summary(report: &SurpriseReport) -> String {
    format!(
        "blocks={} tokens={} mean={} peak={} spread={} high_blocks={} confident={}",
        report.blocks,
        report.tokens,
        report.mean_milli,
        report.peak_milli,
        report.spread_milli,
        report.high_blocks,
        report.confident
    )
}

#[cfg(test)]
mod tests {
    use super::{
        SurpriseReport, contract_requires_depth, measure_source_surprise, should_deepen, summary,
    };
    use crate::brain_model::{BrainModel, BrainShape};
    use crate::code_tokenizer::CodeTokenizer;

    #[test]
    fn measures_block_surprise_from_neural_logits() {
        let shape = BrainShape::new(64, 1).expect("shape");
        let brain = BrainModel::new(shape).expect("brain");
        let tokenizer = CodeTokenizer::seeded();
        let signature = "pub fn sum(a: i64, b: i64) -> i64";
        let source = "pub fn sum(a: i64, b: i64) -> i64 {\n    a + b\n}\n";
        let report = measure_source_surprise(&brain, &tokenizer, signature, source);
        assert!(report.blocks >= 2, "{report:?}");
        assert!(report.tokens > 0, "{report:?}");
        assert!((0..=1000).contains(&report.mean_milli), "{report:?}");
        assert!((0..=1000).contains(&report.peak_milli), "{report:?}");
        assert!((0..=1000).contains(&report.spread_milli), "{report:?}");
        assert!(!summary(&report).is_empty());
    }

    #[test]
    fn confident_blocks_avoid_deep_search_unless_contract_is_complex() {
        let confident = SurpriseReport {
            blocks: 2,
            tokens: 8,
            mean_milli: 120,
            peak_milli: 180,
            spread_milli: 140,
            high_blocks: 0,
            confident: true,
        };
        assert!(!should_deepen(&confident, false));
        assert!(should_deepen(&confident, true));
        let uncertain = SurpriseReport {
            confident: false,
            peak_milli: 700,
            high_blocks: 1,
            ..confident
        };
        assert!(should_deepen(&uncertain, false));
        assert!(contract_requires_depth(
            "pub fn scan<'a>(data: &'a [u8]) -> &'a [u8]",
            ""
        ));
        assert!(contract_requires_depth(
            "pub fn push(value: u32) -> bool",
            "lock-free atomic stack"
        ));
        assert!(!contract_requires_depth(
            "pub fn add(a: i64, b: i64) -> i64",
            "sum two integers"
        ));
    }
}
