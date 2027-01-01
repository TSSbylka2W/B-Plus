use crate::brain_model::BrainModel;
use crate::gpu_token_logits::GpuTokenLogits;
use crate::spiking_attention::SpikingAttention;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

static TOKEN_LOGITS: OnceLock<Mutex<Option<Arc<GpuTokenLogits>>>> = OnceLock::new();
static ATTENTION: OnceLock<Option<Arc<SpikingAttention>>> = OnceLock::new();
static STALE: AtomicBool = AtomicBool::new(false);

type LayerSlices<'a> = (Vec<&'a [i8]>, Vec<&'a [i8]>);

fn split_layers(brain: &BrainModel, vocab: usize) -> Option<LayerSlices<'_>> {
    let expected = brain.shape.neurons.checked_mul(vocab)?;
    let response = brain.response_layers();
    let mut active = Vec::with_capacity(response.len());
    for layer in &response {
        let slice = brain.layer(*layer);
        if slice.len() != expected {
            return None;
        }
        active.push(slice);
    }
    if active.is_empty() {
        return None;
    }
    let mut rest = Vec::new();
    for index in 0..brain.shape.layers {
        if response.contains(&index) {
            continue;
        }
        let slice = brain.layer(index);
        if slice.len() != expected {
            return None;
        }
        rest.push(slice);
    }
    Some((active, rest))
}

pub fn invalidate_token_logits() {
    STALE.store(true, Ordering::SeqCst);
}

fn cache_slot() -> &'static Mutex<Option<Arc<GpuTokenLogits>>> {
    TOKEN_LOGITS.get_or_init(|| Mutex::new(None))
}

fn build_engine(
    neurons: usize,
    vocab: usize,
    active: &[&[i8]],
    rest: &[&[i8]],
) -> Option<Arc<GpuTokenLogits>> {
    GpuTokenLogits::new_ordered(neurons, vocab, active, rest)
        .ok()
        .map(Arc::new)
}

pub fn token_logits(brain: &BrainModel, vocab: usize) -> Option<Arc<GpuTokenLogits>> {
    let neurons = brain.shape.neurons;
    if neurons == 0 || neurons != vocab || brain.shape.layers == 0 {
        return None;
    }
    let (active, rest) = split_layers(brain, vocab)?;
    if neurons < 512 {
        return build_engine(neurons, vocab, &active, &rest);
    }
    let slot = cache_slot();
    let mut guard = slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if STALE.swap(false, Ordering::SeqCst) {
        let total = active.len().saturating_add(rest.len());
        let kept = guard.as_ref().is_some_and(|engine| {
            engine.matches(neurons, vocab, active.len(), total)
                && engine.rewrite_weights(&active, &rest).is_ok()
        });
        if !kept {
            *guard = None;
        }
    }
    if let Some(engine) = guard.as_ref()
        && engine.matches(neurons, vocab, active.len(), active.len() + rest.len())
    {
        let cached = Arc::clone(engine);
        drop(guard);
        return Some(cached);
    }
    let engine = build_engine(neurons, vocab, &active, &rest)?;
    *guard = Some(Arc::clone(&engine));
    drop(guard);
    Some(engine)
}

pub fn attention() -> Option<&'static SpikingAttention> {
    ATTENTION
        .get_or_init(|| SpikingAttention::new().ok().map(Arc::new))
        .as_deref()
}

pub fn resident_report() -> String {
    let bytes = TOKEN_LOGITS.get().map_or(0, |slot| {
        slot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map_or(0, |engine| engine.weight_bytes())
    });
    let attention = ATTENTION.get().is_some_and(Option::is_some);
    format!("gpu-resident weights_bytes={bytes} attention={attention}")
}
