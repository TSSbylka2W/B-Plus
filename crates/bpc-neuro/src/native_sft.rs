use crate::brain_ask_ops::chatml_prompt_with_system;
use crate::brain_header::{read_header, read_vocab};
use crate::lsh_embed7d::LSH_BITS;
use crate::native_model::{NativeModel, context_state};
use crate::native_sft_planes::{accumulate_state, initial_counts, reinforce_transition};
use crate::refractory_7d::ratio;
use crate::sft_dataset::{SftExample, generate};
use crate::spike7d::{AXES, BitPlane256, PLANE_BITS, PLANE_WORDS, SpikeState7D};
use crate::state_conditioning::state_prefix;
use crate::{NeuroError, Result, usize_to_u64};
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SftTrainReport {
    pub examples: usize,
    pub epochs: usize,
    pub targets: usize,
    pub transition_updates: usize,
    pub plane_updates: usize,
    pub changed_bits: usize,
    pub response_tokens: usize,
    pub resonance_before_milli: i64,
    pub resonance_after_milli: i64,
    pub decoder_steps: usize,
    pub decoder_loss_milli: i64,
    pub decoder_accuracy_milli: i64,
}

fn milli(value: f32) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    format!("{:.0}", value.clamp(0.0, 10_000.0) * 1000.0)
        .parse::<i64>()
        .unwrap_or(0)
}

fn im_end(model: &NativeModel) -> Option<u32> {
    model.im_end_id.or(model.eos_id)
}

fn advance_state(model: &NativeModel, state: &mut SpikeState7D, token: u32, role: usize) {
    let index = usize::try_from(token).unwrap_or(usize::MAX);
    let Some(planes) = model.embed_planes.get(index) else {
        return;
    };
    let bound = planes.bind_role(usize_to_u64(role));
    state.xor_assign(&bound);
}

fn overlap_ratio(state: &SpikeState7D, plane: &SpikeState7D) -> f32 {
    let overlap = usize::try_from(state.popcount_resonance(plane)).unwrap_or(0);
    ratio(overlap, LSH_BITS)
}

fn difference_bits(left: &SpikeState7D, right: &SpikeState7D) -> usize {
    let mut total = 0_usize;
    for axis in 0..AXES {
        let Some(a) = left.planes.get(axis) else {
            continue;
        };
        let Some(b) = right.planes.get(axis) else {
            continue;
        };
        total = total.saturating_add(a.xor_plane(b).count());
    }
    total
}

struct EpochStats {
    targets: usize,
    transition_updates: usize,
    response_tokens: usize,
    before_overlap: f32,
    before_count: usize,
}

fn learn_example(
    model: &mut NativeModel,
    example: &SftExample,
    counts: &mut HashMap<u32, Vec<i32>>,
    stats: &mut EpochStats,
) {
    let prompt_ids = model.encode_text(&chatml_prompt_with_system(&example.system, &example.user));
    let mut response_ids = model.encode_text(&example.assistant);
    let stop = im_end(model);
    if let Some(end) = stop
        && response_ids.last().copied() != Some(end)
    {
        response_ids.push(end);
    }
    if prompt_ids.is_empty() || response_ids.is_empty() {
        return;
    }
    let control = state_prefix(&example.state);
    let mut embedding = context_state(&model.embed_planes, &prompt_ids);
    embedding.xor_assign(&control);
    let mut previous = prompt_ids.last().copied().unwrap_or(0);
    for (step, &target) in response_ids.iter().enumerate() {
        let index = usize::try_from(target).unwrap_or(usize::MAX);
        if let Some(plane) = model.output_planes.get(index) {
            stats.before_overlap += overlap_ratio(&embedding, plane);
            stats.before_count += 1;
            let entry = counts
                .entry(target)
                .or_insert_with(|| initial_counts(plane));
            accumulate_state(entry, &embedding);
        }
        if reinforce_transition(model, previous, target) {
            stats.transition_updates += 1;
        }
        stats.targets += 1;
        if Some(target) == stop {
            break;
        }
        stats.response_tokens += 1;
        advance_state(model, &mut embedding, target, prompt_ids.len() + step + 1);
        previous = target;
    }
}

fn write_planes(model: &mut NativeModel, counts: &HashMap<u32, Vec<i32>>) -> (usize, usize) {
    let mut updated = 0_usize;
    let mut changed_bits = 0_usize;
    for (&token, values) in counts {
        let index = usize::try_from(token).unwrap_or(usize::MAX);
        let Some(old) = model.output_planes.get(index) else {
            continue;
        };
        let mut next = SpikeState7D::empty();
        for axis in 0..AXES {
            let mut words = [0_u64; PLANE_WORDS];
            for bit in 0..PLANE_BITS {
                let weight = values
                    .get(axis * PLANE_BITS + bit)
                    .copied()
                    .unwrap_or(0);
                let keep = weight > 0 || (weight == 0 && old.contains(axis, bit));
                if keep
                    && let Some(word) = words.get_mut(bit / 64) {
                        *word |= 1_u64 << (bit % 64);
                    }
            }
            if let Some(plane) = next.planes.get_mut(axis) {
                *plane = BitPlane256::from_words(words);
            }
        }
        if next != *old {
            changed_bits = changed_bits.saturating_add(difference_bits(old, &next));
            if let Some(slot) = model.output_planes.get_mut(index) {
                *slot = next;
                updated += 1;
            }
        }
    }
    (updated, changed_bits)
}

fn evaluate_resonance(model: &NativeModel, examples: &[SftExample]) -> f32 {
    let mut total = 0.0_f32;
    let mut count = 0_usize;
    for example in examples {
        let prompt_ids = model.encode_text(&chatml_prompt_with_system(&example.system, &example.user));
        let mut response_ids = model.encode_text(&example.assistant);
        if let Some(end) = im_end(model)
            && response_ids.last().copied() != Some(end)
        {
            response_ids.push(end);
        }
        if prompt_ids.is_empty() || response_ids.is_empty() {
            continue;
        }
        let control = state_prefix(&example.state);
        let mut state = context_state(&model.embed_planes, &prompt_ids);
        state.xor_assign(&control);
        for (step, &target) in response_ids.iter().enumerate() {
            let index = usize::try_from(target).unwrap_or(usize::MAX);
            if let Some(plane) = model.output_planes.get(index) {
                total += overlap_ratio(&state, plane);
                count += 1;
            }
            if Some(target) == im_end(model) {
                break;
            }
            advance_state(model, &mut state, target, prompt_ids.len() + step + 1);
        }
    }
    if count == 0 {
        0.0
    } else {
        let divisor = f32::from(u16::try_from(count.min(usize::from(u16::MAX))).unwrap_or(u16::MAX));
        total / divisor.max(1.0)
    }
}

pub fn train_sft(model: &mut NativeModel, examples: &[SftExample], epochs: usize) -> SftTrainReport {
    let mut report = SftTrainReport {
        examples: examples.len(),
        epochs,
        ..SftTrainReport::default()
    };
    if examples.is_empty() || epochs == 0 {
        return report;
    }
    let mut counts: HashMap<u32, Vec<i32>> = HashMap::new();
    let mut stats = EpochStats {
        targets: 0,
        transition_updates: 0,
        response_tokens: 0,
        before_overlap: 0.0_f32,
        before_count: 0,
    };
    for _ in 0..epochs {
        for example in examples {
            learn_example(model, example, &mut counts, &mut stats);
        }
    }
    report.targets = stats.targets;
    report.transition_updates = stats.transition_updates;
    report.response_tokens = stats.response_tokens;
    if stats.before_count > 0 {
        let count = format!("{}", stats.before_count)
            .parse::<f32>()
            .unwrap_or(1.0);
        report.resonance_before_milli = milli(stats.before_overlap / count);
    }
    let (updated, changed_bits) = write_planes(model, &counts);
    report.plane_updates = updated;
    report.changed_bits = changed_bits;
    report.resonance_after_milli = milli(evaluate_resonance(model, examples));
    let (decoder, fit) = crate::sft_decoder_train::fit_decoder(model, examples, epochs);
    model.sft_decoder = Some(decoder);
    report.decoder_steps = fit.steps;
    report.decoder_loss_milli = fit.loss_milli;
    report.decoder_accuracy_milli = fit.accuracy_milli;
    report
}

pub(crate) fn load_model(path: &Path) -> Result<NativeModel> {
    let mut file = File::open(path).map_err(|error| NeuroError::Io(error.to_string()))?;
    let header = read_header(&mut file)?;
    let vocab = read_vocab(&mut file, header.vocab_offset, header.vocab_len)?;
    let merges = if header.merges_len > 0 {
        read_vocab(&mut file, header.merges_offset, header.merges_len)?
    } else {
        Vec::new()
    };
    NativeModel::load(&mut file, &header, vocab, &merges)
}

pub fn train_sft_file(path: &Path, limit: usize, epochs: usize) -> Result<SftTrainReport> {
    let mut model = load_model(path)?;
    let examples = generate(limit);
    let report = train_sft(&mut model, &examples, epochs.max(1));
    model.save(path)?;
    Ok(report)
}
