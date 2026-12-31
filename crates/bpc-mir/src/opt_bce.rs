mod opt_bce_scan;
mod opt_bce_states;

use crate::ir::{MirFunction, MirInstr};
use crate::opt_range::{CallContext, Range, get, transfer_instr};
use crate::opt_slot_range::SlotRanges;
use crate::proof_cert::{BoundsProof, ProofCertificate};
use opt_bce_scan::proven;

pub fn eliminate_bounds_checks(function: &mut MirFunction) {
    let _ = eliminate_bounds_checks_proved(function);
}

pub fn eliminate_bounds_checks_proved(function: &mut MirFunction) -> Vec<ProofCertificate> {
    let mut certificates = Vec::new();
    let blocks = function.blocks.len();
    let states = range_states(function);
    for block_index in 0..blocks {
        let Some(mut state) = states.get(block_index).cloned().flatten() else {
            continue;
        };
        let Some(block) = function.blocks.get_mut(block_index) else {
            continue;
        };
        let mut kept = Vec::with_capacity(block.instrs.len());
        for instr in block.instrs.drain(..) {
            let mut remove = false;
            if let MirInstr::BoundsCheck { index, length } = &instr
                && proven(&state, *index, *length)
            {
                let proof = BoundsProof::new(
                    *index,
                    *length,
                    get(&state, *index),
                    get(&state, *length),
                );
                if let Some(certificate) = ProofCertificate::bounds(proof) {
                    certificates.push(certificate);
                    remove = true;
                }
            }
            if !remove {
                transfer_instr(&instr, &mut state);
                kept.push(instr);
            }
        }
        block.instrs = kept;
    }
    certificates
}

pub fn range_states(function: &MirFunction) -> Vec<Option<Vec<Range>>> {
    range_states_with(function, None)
}

pub fn range_states_with(
    function: &MirFunction,
    calls: Option<&CallContext<'_>>,
) -> Vec<Option<Vec<Range>>> {
    let debug = std::env::var_os("BPC_PROFILE_BCE").is_some();
    let start = std::time::Instant::now();
    let slots = SlotRanges::build(function);
    if debug {
        eprintln!(
            "BCE slots: {:.4} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    opt_bce_states::range_states(function, calls, &slots)
}
