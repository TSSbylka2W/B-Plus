use crate::brain_ask::GeneratedToken;
use crate::brain_ask_ops::token_text;
use crate::native_model::{NativeModel, Synapse, context_state, episode_hash};
use crate::refractory_7d::{REFRACTORY_TICKS, RefractoryLayer, state_similarity};
use crate::sft_decoder::SftDecoder;
use crate::speech_policy::SpeechPolicy;
use crate::spike7d::SpikeState7D;
use crate::tropical::Tropical;
use crate::usize_to_u64;

const TEMPERATURE: f32 = 0.7;
const TOP_P: f32 = 0.85;
const TOP_K: usize = 15;
const REPETITION_PENALTY: f32 = 1.15;
const EPISODE_BONUS: f32 = 40.0;
const TRANSITION_SCALE: f32 = 0.002;
const RESONANCE_SCALE: f32 = 0.35;
const MAX_SENTENCE_ENDS: usize = 2;

fn sentence_ends(text: &str) -> usize {
    text.chars()
        .filter(|ch| matches!(ch, '.' | '!' | '?'))
        .count()
}

pub struct StepChoice {
    pub id: u32,
    pub score: f32,
}

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn milli(value: f32) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(-30_000.0, 30_000.0);
    format!("{clamped:.0}").parse::<i64>().unwrap_or(0)
}

fn transition_bonus(synapses: &[Synapse], id: u32) -> f32 {
    for synapse in synapses {
        if synapse.dst == id {
            return f32::from(synapse.weight) * TRANSITION_SCALE;
        }
    }
    0.0
}

struct CandidateContext<'a> {
    model: &'a NativeModel,
    layer: &'a RefractoryLayer,
    last: u32,
    used: &'a [u32],
    target: Option<u32>,
    policy: &'a SpeechPolicy,
    reply: &'a str,
}

fn score_candidate(context: &CandidateContext<'_>, id: u32) -> f32 {
    let index = usize::try_from(id).unwrap_or(usize::MAX);
    let Some(planes) = context.model.output_planes.get(index) else {
        return f32::NEG_INFINITY;
    };
    let spike = context.layer.score(planes);
    let spike_t = Tropical::new(milli(spike * 1000.0));
    let syn_bonus = transition_bonus(context.model.synapses(context.last), id);
    let syn_t = Tropical::new(milli(syn_bonus * 1000.0));
    let best = i16::try_from(spike_t.join(syn_t).value().clamp(-30_000, 30_000)).unwrap_or(0);
    let mut score = RESONANCE_SCALE.mul_add(spike, f32::from(best) / 1000.0);
    if context.used.contains(&id) {
        score /= REPETITION_PENALTY;
    }
    if context.target == Some(id) {
        score += EPISODE_BONUS;
    }
    let text = token_text(&context.model.vocab, id, &context.model.codec);
    score - context.policy.penalty_for(context.reply, id, &text)
}

fn nucleus_pick(mut scored: Vec<(f32, u32)>, tick: usize) -> Option<StepChoice> {
    scored.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| right.1.cmp(&left.1))
    });
    let &(best, _) = scored.first()?;
    scored.truncate(TOP_K);
    let mut total = 0.0_f32;
    let mut weights = Vec::with_capacity(scored.len());
    for &(score, id) in &scored {
        let weight = ((score - best) / TEMPERATURE).exp();
        total += weight;
        weights.push((weight, id, score));
    }
    if total <= 0.0 || !total.is_finite() {
        let (score, id) = scored[0];
        return Some(StepChoice { id, score });
    }
    let threshold = TOP_P * total;
    let mut cumulative = 0.0_f32;
    let mut nucleus = Vec::new();
    for (weight, id, score) in weights {
        cumulative += weight;
        nucleus.push((weight, id, score));
        if cumulative >= threshold {
            break;
        }
    }
    let roll_int =
        u16::try_from(mix64(usize_to_u64(tick).wrapping_add(0x7D7D)) % 10_000).unwrap_or(0);
    let roll = f32::from(roll_int) / 10_000.0;
    let mut cursor = roll * total.min(cumulative);
    for (weight, id, score) in nucleus {
        if cursor <= weight {
            return Some(StepChoice { id, score });
        }
        cursor -= weight;
    }
    Some(StepChoice {
        id: nucleus_first_id(&scored),
        score: best,
    })
}

fn nucleus_first_id(scored: &[(f32, u32)]) -> u32 {
    scored.first().map_or(0, |(_, id)| *id)
}

fn matched_target(model: &NativeModel, prompt: &[u32], state: &SpikeState7D) -> Option<Vec<u32>> {
    let hash = episode_hash(prompt);
    if let Some(episode) = model
        .episodes
        .iter()
        .find(|episode| episode.prompt_hash == hash && episode.prompt.len() == prompt.len())
    {
        return Some(episode.response.clone());
    }
    let best = model
        .episodes
        .iter()
        .map(|episode| (state_similarity(state, &episode.prompt_state), episode))
        .filter(|(similarity, _)| *similarity >= 0.6)
        .max_by(|left, right| left.0.total_cmp(&right.0));
    best.map(|(_, episode)| episode.response.clone())
}

fn decode_answer(model: &NativeModel, generated: &[GeneratedToken]) -> String {
    let ids: Vec<u32> = generated.iter().map(|item| item.id).collect();
    model.decode_ids(&ids)
}

struct StepRequest<'a> {
    model: &'a NativeModel,
    layer: &'a RefractoryLayer,
    last: u32,
    used: &'a [u32],
    target: Option<u32>,
    policy: &'a SpeechPolicy,
    reply: &'a str,
    blocked: &'a [u32],
}

fn pick_step(request: &StepRequest<'_>) -> Option<StepChoice> {
    let context = CandidateContext {
        model: request.model,
        layer: request.layer,
        last: request.last,
        used: request.used,
        target: request.target,
        policy: request.policy,
        reply: request.reply,
    };
    let mut scored = Vec::with_capacity(request.model.vocab.len());
    for index in 0..request.model.vocab.len() {
        let id = crate::usize_to_u32(index);
        let blocked = request.blocked.contains(&id);
        if request.target != Some(id) && (request.layer.is_blocked(id, false) || blocked) {
            continue;
        }
        let score = score_candidate(&context, id);
        if score.is_finite() {
            scored.push((score, id));
        }
    }
    nucleus_pick(scored, request.layer.tick)
}

fn generate_decoder_tokens(
    model: &NativeModel,
    decoder: &SftDecoder,
    base: &[f32],
    max_new: usize,
) -> Vec<GeneratedToken> {
    let mut generated = Vec::new();
    let mut ends = 0_usize;
    for (id, score) in decoder.generate(base, max_new) {
        if Some(id) == model.im_end_id || Some(id) == model.eos_id {
            break;
        }
        let text = token_text(&model.vocab, id, &model.codec);
        ends = ends.saturating_add(sentence_ends(&text));
        generated.push(GeneratedToken { id, text, score });
        if ends >= MAX_SENTENCE_ENDS {
            break;
        }
    }
    generated
}

fn generate_tokens(
    model: &NativeModel,
    prompt: &[u32],
    control: &SpikeState7D,
    target: Option<&[u32]>,
    max_new: usize,
    policy: &SpeechPolicy,
) -> (Vec<GeneratedToken>, String) {
    let mut initial = context_state(&model.embed_planes, prompt);
    initial.xor_assign(control);
    let mut layer = RefractoryLayer::new(model.vocab.len(), REFRACTORY_TICKS, initial);
    layer.tick = prompt.len();
    let mut generated = Vec::new();
    let mut used = Vec::new();
    let mut reply = String::new();
    let mut last = prompt.last().copied().unwrap_or(0);
    let limit = max_new.max(1);
    let mut ends = 0_usize;
    for step in 0..limit {
        if target.is_some_and(|ids| step >= ids.len()) {
            break;
        }
        let wanted = target.and_then(|ids| ids.get(step).copied());
        let blocked = crate::sft_sampler::blocked_ngram_tokens(&used);
        let request = StepRequest {
            model,
            layer: &layer,
            last,
            used: &used,
            target: wanted,
            policy,
            reply: &reply,
            blocked: &blocked,
        };
        let Some(choice) = pick_step(&request) else {
            break;
        };
        if Some(choice.id) == model.im_end_id || Some(choice.id) == model.eos_id {
            break;
        }
        let index = usize::try_from(choice.id).unwrap_or(usize::MAX);
        let Some(planes) = model.embed_planes.get(index) else {
            break;
        };
        let op = i8::try_from((step % 4).wrapping_add(1)).unwrap_or(1);
        if step % 2 == 0 {
            layer.fire(choice.id, op, planes);
        } else {
            layer.fire(choice.id, -op, planes);
        }
        let text = token_text(&model.vocab, choice.id, &model.codec);
        ends = ends.saturating_add(sentence_ends(&text));
        reply.push_str(&text);
        generated.push(GeneratedToken {
            id: choice.id,
            text,
            score: choice.score,
        });
        used.push(choice.id);
        last = choice.id;
        if ends >= MAX_SENTENCE_ENDS {
            break;
        }
    }
    let answer = decode_answer(model, &generated);
    (generated, answer)
}

pub fn generate_reply(
    model: &NativeModel,
    prompt: &[u32],
    control: &SpikeState7D,
    decoder_base: Option<&[f32]>,
    max_new: usize,
    policy: &SpeechPolicy,
) -> (Vec<GeneratedToken>, String) {
    if let (Some(decoder), Some(base)) = (&model.sft_decoder, decoder_base) {
        let generated = generate_decoder_tokens(model, decoder, base, max_new.max(1));
        let ids: Vec<u32> = generated.iter().map(|item| item.id).collect();
        let answer = model.decode_ids(&ids);
        return (generated, answer);
    }
    let state = context_state(&model.embed_planes, prompt);
    let target = matched_target(model, prompt, &state);
    generate_tokens(model, prompt, control, target.as_deref(), max_new, policy)
}
