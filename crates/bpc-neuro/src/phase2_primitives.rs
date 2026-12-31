use std::fmt::Write as _;

use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0xA5A5_5A5A_9E37_79B9,
        }
    }

    fn next(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.state = value;
        value
    }

    fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 {
            0
        } else {
            self.next() % bound
        }
    }
}

fn test_module(asserts: &str) -> String {
    format!(
        "#[cfg(test)]\nmod primitive_tests {{\n    use super::*;\n\n    #[test]\n    fn primitive_cases() {{\n{asserts}    }}\n}}\n"
    )
}

fn slice_task(name: &str, rng: &mut Rng) -> AgentTask {
    let mut asserts = String::new();
    for _ in 0..4 {
        let length = usize::try_from(rng.below(9)).unwrap_or(4);
        let limit = u8::try_from(rng.below(200)).unwrap_or(100);
        let mut bytes = Vec::new();
        let mut expected = 0_usize;
        for _ in 0..length {
            let byte = u8::try_from(rng.below(256)).unwrap_or(0);
            if byte > limit {
                expected = expected.saturating_add(1);
            }
            bytes.push(format!("{byte}u8"));
        }
        let _ = writeln!(
            asserts,
            "        assert_eq!({name}(&[{}], {limit}u8), {expected});",
            bytes.join(", ")
        );
    }
    let signature = format!("pub fn {name}<'a>(data: &'a [u8], limit: u8) -> usize");
    let spec = "scan borrowed byte slice with lifetime 'a and count bytes greater than limit without allocation";
    let target = format!("src/phase2/primitive_{name}.rs");
    AgentTask::new(CodeLanguage::Rust, &target, &signature)
        .with_spec(spec)
        .with_test(&test_module(&asserts))
}

fn atomic_task(name: &str, rng: &mut Rng) -> AgentTask {
    let mut asserts = String::new();
    for _ in 0..4 {
        let value = rng.below(1000);
        let delta = rng.below(1000);
        let expected = value.wrapping_add(delta);
        let _ = writeln!(
            asserts,
            "        assert_eq!({name}({value}, {delta}), {expected});"
        );
    }
    let signature = format!("pub fn {name}(value: usize, delta: usize) -> usize");
    let spec = "add delta to value with AtomicUsize fetch_add using SeqCst ordering and return the updated value";
    let target = format!("src/phase2/primitive_{name}.rs");
    AgentTask::new(CodeLanguage::Rust, &target, &signature)
        .with_spec(spec)
        .with_test(&test_module(&asserts))
}

fn chunk_literal(bytes: &[u8]) -> String {
    let rendered: Vec<String> = bytes.iter().map(|byte| format!("{byte}u8")).collect();
    format!("&[{}][..]", rendered.join(", "))
}

fn stream_task(name: &str, rng: &mut Rng) -> AgentTask {
    let mut asserts = String::new();
    for _ in 0..4 {
        let count = usize::try_from(rng.below(3).saturating_add(2)).unwrap_or(3);
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        let mut markers = 0_usize;
        let mut previous_aa = false;
        for _ in 0..count {
            let length = usize::try_from(rng.below(6)).unwrap_or(3);
            let mut chunk = Vec::new();
            for _ in 0..length {
                let byte = if rng.below(3) == 0 {
                    0xAAu8
                } else if rng.below(2) == 0 {
                    0x55u8
                } else {
                    u8::try_from(rng.below(64)).unwrap_or(0)
                };
                if previous_aa && byte == 0x55 {
                    markers = markers.saturating_add(1);
                    previous_aa = false;
                } else {
                    previous_aa = byte == 0xAA;
                }
                chunk.push(byte);
            }
            chunks.push(chunk);
        }
        let rendered: Vec<String> = chunks.iter().map(|chunk| chunk_literal(chunk)).collect();
        let _ = writeln!(
            asserts,
            "        assert_eq!({name}(&[{}]), {markers});",
            rendered.join(", ")
        );
    }
    let signature = format!("pub fn {name}(chunks: &[&[u8]]) -> usize");
    let spec = "streaming decoder counts 0xAA 0x55 marker pairs across arbitrary byte chunks while preserving state between chunks";
    let target = format!("src/phase2/primitive_{name}.rs");
    AgentTask::new(CodeLanguage::Rust, &target, &signature)
        .with_spec(spec)
        .with_test(&test_module(&asserts))
}

fn mutable_slice_task(name: &str, rng: &mut Rng) -> AgentTask {
    let mut asserts = String::new();
    for _ in 0..4 {
        let length = usize::try_from(rng.below(8).saturating_add(1)).unwrap_or(4);
        let key = u8::try_from(rng.below(255).saturating_add(1)).unwrap_or(1);
        let mut bytes = Vec::new();
        let mut after = Vec::new();
        let mut zeros = 0_usize;
        for _ in 0..length {
            let byte = u8::try_from(rng.below(256)).unwrap_or(0);
            let updated = byte ^ key;
            if updated == 0 {
                zeros = zeros.saturating_add(1);
            }
            bytes.push(format!("{byte}u8"));
            after.push(format!("{updated}u8"));
        }
        let _ = writeln!(
            asserts,
            "        let mut data = [{}];\n        assert_eq!({name}(&mut data, {key}u8), {zeros});\n        assert_eq!(data, [{}]);",
            bytes.join(", "),
            after.join(", ")
        );
    }
    let signature = format!("pub fn {name}<'a>(data: &'a mut [u8], key: u8) -> usize");
    let spec =
        "mutate borrowed slice in place with lifetime 'a by xoring every byte with key and count bytes that become zero";
    let target = format!("src/phase2/primitive_{name}.rs");
    AgentTask::new(CodeLanguage::Rust, &target, &signature)
        .with_spec(spec)
        .with_test(&test_module(&asserts))
}

fn ring_struct_task(type_name: &str, rng: &mut Rng) -> AgentTask {
    let capacity = usize::try_from(rng.below(4).saturating_add(1)).unwrap_or(2);
    let mut pushes = Vec::new();
    let mut expected: Vec<i64> = Vec::new();
    for _ in 0..6 {
        let value = i64::try_from(rng.below(100)).unwrap_or(0);
        pushes.push(value);
        if expected.len() >= capacity {
            expected.remove(0);
        }
        expected.push(value);
    }
    let mut checks = String::new();
    let _ = writeln!(
        checks,
        "        let mut buffer = {type_name}::new({capacity});\n        assert!(buffer.is_empty());"
    );
    for value in &pushes {
        let _ = writeln!(checks, "        buffer.push({value}i64);");
    }
    let rendered: Vec<String> = expected
        .iter()
        .map(|value| format!("{value}i64"))
        .collect();
    let _ = writeln!(
        checks,
        "        assert_eq!(buffer.len(), {});\n        assert!(!buffer.is_empty());\n        assert_eq!(buffer.to_vec(), vec![{}]);",
        expected.len(),
        rendered.join(", ")
    );
    let signature = format!("pub struct {type_name}");
    let spec =
        "fixed capacity ring buffer struct with impl new push evict len is_empty and to_vec methods";
    let target = format!("src/phase2/primitive_{type_name}.rs");
    AgentTask::new(CodeLanguage::Rust, &target, &signature)
        .with_spec(spec)
        .with_test(&test_module(&checks))
}

pub fn primitive_training_tasks(seed: u64, count: usize) -> Vec<AgentTask> {
    let mut rng = Rng::new(seed);
    let mut tasks = Vec::with_capacity(count);
    for index in 0..count {
        let name = format!("prim_{seed:016x}_{index}");
        let type_name = format!("PrimRing{seed:016X}Case{index}");
        let mut task = match index % 5 {
            0 => slice_task(&name, &mut rng),
            1 => atomic_task(&name, &mut rng),
            2 => stream_task(&name, &mut rng),
            3 => mutable_slice_task(&name, &mut rng),
            _ => ring_struct_task(&type_name, &mut rng),
        };
        task.seed = seed ^ u64::try_from(index).unwrap_or(0);
        tasks.push(task);
    }
    tasks
}

#[cfg(test)]
#[path = "phase2_primitives_tests.rs"]
mod tests;
