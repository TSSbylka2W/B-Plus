use crate::brain_model::BrainModel;
use crate::gpu_token_logits::GpuTokenLogits;
use crate::spiking_attention::SpikingAttention;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

static TOKEN_LOGITS: OnceLock<Mutex<Option<Arc<GpuTokenLogits>>>> = OnceLock::new();
static ATTENTION: OnceLock<Option<Arc<SpikingAttention>>> = OnceLock::new();
static DIRTY: OnceLock<Mutex<Vec<usize>>> = OnceLock::new();
static STALE: AtomicBool = AtomicBool::new(false);

struct ResolvedLayers<'a> {
    active: Vec<&'a [i8]>,
    rest: Vec<&'a [i8]>,
    order: Vec<usize>,
}

fn split_layers(brain: &BrainModel, vocab: usize) -> Option<ResolvedLayers<'_>> {
    let expected = brain.shape.neurons.checked_mul(vocab)?;
    let response = brain.response_layers();
    let mut active = Vec::with_capacity(response.len());
    let mut order = Vec::with_capacity(brain.shape.layers);
    for layer in &response {
        let slice = brain.layer(*layer);
        if slice.len() != expected {
            return None;
        }
        active.push(slice);
        order.push(*layer);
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
        order.push(index);
    }
    Some(ResolvedLayers {
        active,
        rest,
        order,
    })
}

fn dirty_slot() -> &'static Mutex<Vec<usize>> {
    DIRTY.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn invalidate_token_logits(layers: &[usize]) {
    if layers.is_empty() {
        STALE.store(true, Ordering::SeqCst);
        return;
    }
    {
        let mut shared = dirty_slot()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for &layer in layers {
            if !shared.contains(&layer) {
                shared.push(layer);
            }
        }
    }
    STALE.store(true, Ordering::SeqCst);
}

fn take_dirty() -> Vec<usize> {
    let mut shared = dirty_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::mem::take(&mut *shared)
}

type RowsSlot = Mutex<Vec<(usize, Vec<usize>)>>;

fn dirty_rows_slot() -> &'static RowsSlot {
    static ROWS: OnceLock<RowsSlot> = OnceLock::new();
    ROWS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn invalidate_token_logits_rows(layers: &[(usize, Vec<usize>)]) {
    if layers.is_empty() {
        return;
    }
    {
        let mut guard = dirty_rows_slot()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (layer, rows) in layers {
            if let Some(slot) = guard.iter_mut().find(|item| item.0 == *layer) {
                slot.1.extend(rows.iter().copied());
            } else {
                guard.push((*layer, rows.clone()));
            }
        }
    }
    STALE.store(true, Ordering::SeqCst);
}

fn take_dirty_rows() -> Vec<(usize, Vec<usize>)> {
    let mut shared = dirty_rows_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::mem::take(&mut *shared)
}

fn cache_slot() -> &'static Mutex<Option<Arc<GpuTokenLogits>>> {
    TOKEN_LOGITS.get_or_init(|| Mutex::new(None))
}

fn build_engine(
    neurons: usize,
    vocab: usize,
    active: &[&[i8]],
    rest: &[&[i8]],
    order: &[usize],
) -> Option<Arc<GpuTokenLogits>> {
    GpuTokenLogits::new_ordered_indexed(neurons, vocab, active, rest, order.to_vec())
        .ok()
        .map(Arc::new)
}

fn patch_existing(
    brain: &BrainModel,
    engine: &GpuTokenLogits,
    neurons: usize,
    vocab: usize,
    layers: &ResolvedLayers<'_>,
) -> bool {
    let total = layers.active.len().saturating_add(layers.rest.len());
    if !engine.matches(neurons, vocab, layers.active.len(), total) {
        return false;
    }
    for layer in take_dirty() {
        if !matches!(engine.patch_layer(brain.layer(layer), layer), Ok(true)) {
            return false;
        }
    }
    for (layer, rows) in take_dirty_rows() {
        if !matches!(
            engine.patch_rows(brain.layer(layer), layer, &rows),
            Ok(true)
        ) {
            return false;
        }
    }
    true
}

pub fn token_logits(brain: &BrainModel, vocab: usize) -> Option<Arc<GpuTokenLogits>> {
    let neurons = brain.shape.neurons;
    if neurons == 0 || neurons != vocab || brain.shape.layers == 0 {
        return None;
    }
    let layers = split_layers(brain, vocab)?;
    let slot = cache_slot();
    let mut guard = slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if STALE.swap(false, Ordering::SeqCst) {
        let kept = guard
            .as_ref()
            .is_some_and(|engine| patch_existing(brain, engine, neurons, vocab, &layers));
        if !kept {
            *guard = None;
            let _ = take_dirty();
            let _ = take_dirty_rows();
        }
    }
    let total = layers.active.len().saturating_add(layers.rest.len());
    if let Some(engine) = guard.as_ref()
        && engine.matches(neurons, vocab, layers.active.len(), total)
    {
        let cached = Arc::clone(engine);
        drop(guard);
        return Some(cached);
    }
    let engine = build_engine(neurons, vocab, &layers.active, &layers.rest, &layers.order)?;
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
