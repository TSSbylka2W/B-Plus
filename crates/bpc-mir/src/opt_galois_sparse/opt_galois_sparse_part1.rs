use super::{
    Fact, LiveInfo, MAX_NARROW_ROUNDS, MirFunction, MirTerminator, Scratch, Ty, narrow_fact,
    transfer_instr,
};
pub fn narrow(
    function: &MirFunction,
    live: &LiveInfo,
    types: &[Ty],
    states: &mut [Option<Vec<Fact>>],
) {
    let blocks = function.blocks.len();
    let mut scratch = Scratch::new(function.vregs.len());
    for _ in 0..MAX_NARROW_ROUNDS {
        let mut next: Vec<Option<Vec<Fact>>> = vec![None; blocks];
        for index in 0..blocks {
            let Some(live_list) = live.live_list.get(index) else {
                continue;
            };
            let Some(state_vec) = states.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let Some(block) = function.blocks.get(index) else {
                continue;
            };
            scratch.load(live_list, state_vec);
            for instr in &block.instrs {
                transfer_instr(instr, &mut scratch, types);
            }
            match &block.terminator {
                Some(MirTerminator::Goto(target)) => {
                    add_incoming(&mut next, live, target.index(), &scratch);
                }
                Some(MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                }) => {
                    let outcome = scratch.get(*condition).truth();
                    if outcome != Some(true) {
                        add_incoming(&mut next, live, else_block.index(), &scratch);
                    }
                    if outcome != Some(false) {
                        add_incoming(&mut next, live, then_block.index(), &scratch);
                    }
                }
                _ => {}
            }
        }
        let mut changed = false;
        for index in 0..blocks {
            let (Some(current), Some(incoming)) = (states[index].as_mut(), next[index].as_ref())
            else {
                continue;
            };
            for (slot_value, &value) in current.iter_mut().zip(incoming.iter()) {
                let left = *slot_value;
                let narrowed = narrow_fact(left, value);
                if narrowed != left {
                    *slot_value = narrowed;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

pub fn add_incoming(
    next: &mut [Option<Vec<Fact>>],
    live: &LiveInfo,
    target: usize,
    scratch: &Scratch,
) {
    let Some(slot) = next.get_mut(target) else {
        return;
    };
    let Some(live_list) = live.live_list.get(target) else {
        return;
    };
    match slot {
        None => {
            let values = live_list.iter().map(|&reg| scratch.get(reg)).collect();
            *slot = Some(values);
        }
        Some(current) => {
            for (slot_value, &reg) in current.iter_mut().zip(live_list.iter()) {
                *slot_value = slot_value.join(scratch.get(reg));
            }
        }
    }
}
