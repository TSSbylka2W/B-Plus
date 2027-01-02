use crate::brain_model::BrainModel;
use crate::gpu_brain::{BrainOp, BrainTrainReport, train_brain};
use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    static PENDING: RefCell<Option<BTreeMap<(usize, usize), i32>>> = const { RefCell::new(None) };
}

pub fn begin() {
    PENDING.with(|cell| *cell.borrow_mut() = Some(BTreeMap::new()));
}

pub fn active() -> bool {
    PENDING.with(|cell| cell.borrow().is_some())
}

pub fn accumulate(ops: &[BrainOp]) {
    PENDING.with(|cell| {
        if let Some(map) = cell.borrow_mut().as_mut() {
            for op in ops {
                let slot = map.entry((op.layer, op.index)).or_insert(0);
                *slot = slot.saturating_add(op.delta);
            }
        }
    });
}

pub fn flush(model: &mut BrainModel, max_delta: i32) -> BrainTrainReport {
    let collected = PENDING.with(|cell| cell.borrow_mut().take());
    let Some(map) = collected else {
        return BrainTrainReport::default();
    };
    let bound = max_delta.max(1);
    let ops: Vec<BrainOp> = map
        .into_iter()
        .filter_map(|((layer, index), delta)| {
            let clamped = delta.clamp(-bound, bound);
            (clamped != 0).then_some(BrainOp {
                layer,
                index,
                delta: clamped,
            })
        })
        .collect();
    if ops.is_empty() {
        return BrainTrainReport::default();
    }
    train_brain(model, &ops)
}
