use super::{Facts, Range, widen_range};
pub fn propagate(
    states: &mut [Option<Vec<Range>>],
    queued: &mut [bool],
    work: &mut Vec<usize>,
    target: usize,
    incoming: Vec<Range>,
    widen: bool,
    facts: &Facts,
) {
    let Some(slot) = states.get_mut(target) else {
        return;
    };
    let changed = match slot {
        None => {
            *slot = Some(incoming);
            true
        }
        Some(current) => merge(current, &incoming, widen, &facts.thresholds),
    };
    if changed && queued.get(target).copied() == Some(false) {
        if let Some(mark) = queued.get_mut(target) {
            *mark = true;
        }
        work.push(target);
    }
}

pub fn merge(current: &mut [Range], incoming: &[Range], widen: bool, thresholds: &[i64]) -> bool {
    let mut changed = false;
    for (index, value) in incoming.iter().enumerate() {
        let Some(slot) = current.get_mut(index) else {
            continue;
        };
        let merged = if widen {
            widen_range(*slot, *value, thresholds)
        } else {
            slot.union(*value)
        };
        if merged != *slot {
            *slot = merged;
            changed = true;
        }
    }
    changed
}
