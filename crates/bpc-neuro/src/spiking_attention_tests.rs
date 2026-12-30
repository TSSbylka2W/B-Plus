use super::{
    AttentionConfig, AttentionState, KV_DECAY, KV_DIM, SpikingAttention, decay_value, pack_event,
    sat_add,
};
use crate::compiler_axes::{AXIS_CONTRACT, AXIS_EXPECTED_TYPE, AXIS_INTERVAL};
use crate::spiking_attention_cpu::run_cpu_reference;

fn signature_events() -> Vec<u32> {
    let signature = [
        pack_event(AXIS_EXPECTED_TYPE, 101),
        pack_event(AXIS_EXPECTED_TYPE, 102),
        pack_event(AXIS_CONTRACT, 103),
        pack_event(AXIS_CONTRACT, 104),
    ];
    let mut events = signature.to_vec();
    for step in 0..320_u32 {
        let token = 500_u32.saturating_add(step % 97);
        let axis = if step % 3 == 0 {
            AXIS_CONTRACT
        } else {
            AXIS_INTERVAL
        };
        events.push(pack_event(axis, token));
    }
    events
}

#[test]
fn spiking_attention_retains_distant_signature_context() {
    let events = signature_events();
    let config = AttentionConfig::new(1, events.len(), KV_DIM).expect("config");
    let state = run_cpu_reference(&config, &events).expect("state");
    assert!(state.readout(0, AXIS_EXPECTED_TYPE, 101) > 0);
    assert!(state.readout(0, AXIS_EXPECTED_TYPE, 102) > 0);
    assert!(state.readout(0, AXIS_CONTRACT, 103) > 0);
    assert!(state.norm.get(AXIS_EXPECTED_TYPE).copied().unwrap_or(0) >= 2);
    assert!(state.norm.get(AXIS_CONTRACT).copied().unwrap_or(0) >= 100);
    if let Ok(gpu) = SpikingAttention::new()
        && let Ok(gpu_state) = gpu.run_or_cpu(&config, &events)
    {
        assert_eq!(
            gpu_state.readout(0, AXIS_EXPECTED_TYPE, 101),
            state.readout(0, AXIS_EXPECTED_TYPE, 101)
        );
    }
}

#[test]
fn kv_state_saturates_without_overflow() {
    let mut state = AttentionState::zero(1, 8);
    for step in 0..4000_u32 {
        state.absorb(0, AXIS_CONTRACT, step % 64, step);
    }
    assert!(state.kv.iter().any(|value| *value > 0));
    assert_eq!(sat_add(u32::MAX, 7), u32::MAX);
    assert!(decay_value(u32::MAX, KV_DECAY) < u32::MAX);
    let readout = state.readout(0, AXIS_CONTRACT, 5);
    assert!(readout > 0);
}
