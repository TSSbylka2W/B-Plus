use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub const REFERENCE_VM: &str = r"pub fn __FN__(transitions: &[[u8; 4]; 8], outputs: &[[u8; 4]; 8], start: u8, inputs: &[u8]) -> (u64, u8) {
    let mut state = (start & 7) as usize;
    let mut hash = 0xcbf29ce484222325_u64;
    for &raw in inputs {
        let symbol = (raw & 3) as usize;
        let next = transitions.get(state).and_then(|row| row.get(symbol)).copied().unwrap_or(0) & 7;
        state = next as usize;
        let output = outputs.get(state).and_then(|row| row.get(symbol)).copied().unwrap_or(0);
        hash = (hash ^ u64::from(output)).wrapping_mul(0x100000001b3);
    }
    let mut mask = 0_u8;
    let mut queue = [0_u8; 8];
    let mut head = 0_usize;
    let mut tail = 1_usize;
    if let Some(first) = queue.get_mut(0) {
        *first = start & 7;
    }
    while head < tail {
        let current = queue.get(head).copied().unwrap_or(0) & 7;
        head += 1;
        let bit = 1_u8 << current;
        if mask & bit != 0 {
            continue;
        }
        mask |= bit;
        for symbol in 0..4_usize {
            let next = transitions.get(current as usize).and_then(|row| row.get(symbol)).copied().unwrap_or(0) & 7;
            let next_bit = 1_u8 << next;
            let queued = queue.get(..tail).map_or(true, |seen| seen.contains(&next));
            if mask & next_bit == 0 && !queued && tail < 8 {
                if let Some(cell) = queue.get_mut(tail) {
                    *cell = next;
                }
                tail += 1;
            }
        }
    }
    (hash, mask)
}
";

pub const TEST_VM: &str = r"#[cfg(test)]
mod __bpc_v4_vm_tests {
    use super::*;

    const SEED: u64 = __SEED__;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn model(transitions: &[[u8; 4]; 8], outputs: &[[u8; 4]; 8], start: u8, inputs: &[u8]) -> (u64, u8) {
        let mut state = start & 7;
        let mut hash = 0xcbf29ce484222325_u64;
        for &raw in inputs {
            let symbol = (raw & 3) as usize;
            state = transitions[state as usize][symbol] & 7;
            let output = outputs[state as usize][symbol];
            hash = (hash ^ u64::from(output)).wrapping_mul(0x100000001b3);
        }
        let mut mask = 0_u8;
        let mut queue = [0_u8; 8];
        let mut head = 0_usize;
        let mut tail = 1_usize;
        queue[0] = start & 7;
        while head < tail {
            let current = queue[head];
            head += 1;
            let bit = 1_u8 << current;
            if mask & bit != 0 {
                continue;
            }
            mask |= bit;
            for symbol in 0..4_usize {
                let next_state = transitions[current as usize][symbol] & 7;
                let next_bit = 1_u8 << next_state;
                if mask & next_bit == 0 && !queue[..tail].contains(&next_state) && tail < 8 {
                    queue[tail] = next_state;
                    tail += 1;
                }
            }
        }
        (hash, mask)
    }

    #[test]
    fn randomized_mealy_digest_and_reachability() {
        let mut state = SEED;
        for _case in 0..12u32 {
            let mut transitions = [[0u8; 4]; 8];
            let mut outputs = [[0u8; 4]; 8];
            for row in 0..8usize {
                for col in 0..4usize {
                    transitions[row][col] = (next(&mut state) & 7) as u8;
                    outputs[row][col] = (next(&mut state) & 255) as u8;
                }
            }
            let mut inputs = [0u8; 500];
            for slot in &mut inputs {
                *slot = (next(&mut state) & 255) as u8;
            }
            let start = (next(&mut state) & 7) as u8;
            let expected = model(&transitions, &outputs, start, &inputs);
            assert_eq!(__FN__(&transitions, &outputs, start, &inputs), expected);
            let reachable = expected.1.count_ones();
            assert!(reachable >= 1 && reachable <= 8);
        }
    }

    #[test]
    fn empty_trace_and_reachable_cycles() {
        let mut transitions = [[0u8; 4]; 8];
        let mut outputs = [[0u8; 4]; 8];
        for row in 0..8usize {
            for col in 0..4usize {
                transitions[row][col] = ((row + col) & 7) as u8;
                outputs[row][col] = ((row * 13 + col * 7) & 255) as u8;
            }
        }
        let empty = [0u8; 0];
        let (hash, mask) = __FN__(&transitions, &outputs, 3, &empty);
        assert_eq!(hash, 0xcbf29ce484222325_u64);
        assert_eq!(mask, 255u8);
        let inputs = [0u8, 1, 2, 3, 4, 5, 6, 7];
        assert_eq!(
            __FN__(&transitions, &outputs, 3, &inputs),
            model(&transitions, &outputs, 3, &inputs)
        );
    }
}
";

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("mealy_trace_{seed:016x}");
    let signature = format!(
        "pub fn {fn_name}(transitions: &[[u8; 4]; 8], outputs: &[[u8; 4]; 8], start: u8, inputs: &[u8]) -> (u64, u8)"
    );
    let source = REFERENCE_VM.replace("__FN__", &fn_name);
    let tests = TEST_VM
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v4_vm.rs", &signature)
        .with_test(&tests)
        .with_prompt(
            "randomized Mealy machine: pack transitions and outputs 8 states by 4 symbols, run 500 input bytes masking symbol with 3 and state with 7, FNV-1a hash outputs and return (hash, reachable_state_bitmask) without allocation",
        )
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v4-vm-reference"),
        "reference randomized Mealy oracle rejected"
    );
    let broken = source.replace(
        "let symbol = (raw & 3) as usize;",
        "let symbol = (raw & 1) as usize;",
    );
    assert!(
        !check_seed_source(&task, &broken, "v4-vm-broken"),
        "broken Mealy oracle must fail"
    );
}

pub fn run(seed: u64) -> (bool, String) {
    verify_oracles(seed);
    let (task, _) = task(seed);
    let origin = check_baseline(&task, "v4-mealy-vm", seed);
    (!origin.is_empty(), origin)
}

pub fn seed() -> u64 {
    random_seed() ^ 0x4d45_414c_5956_4d21
}
