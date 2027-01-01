use crate::neuro_agent::{AgentTask, QualityPolicy};
use crate::verify_pool_types::CodeLanguage;

const LEVEL1: usize = 4;
const LEVEL2: usize = 6;
const TOTAL: usize = 8;

struct PrimitiveDef {
    prefix: &'static str,
    params: &'static str,
    spec: &'static str,
    body: &'static str,
}

const DEFS: [PrimitiveDef; TOTAL] = [
    PrimitiveDef {
        prefix: "bplus_add",
        params: "(a: i64, b: i64) -> i64",
        spec: "Return a + b when both a and b are non-negative, otherwise return 0.",
        body: "assert(call(2, 3) == 5)\n    assert(call(0, 0) == 0)\n    assert(call(-1, 5) == 0)\n    assert(call(4, -2) == 0)",
    },
    PrimitiveDef {
        prefix: "bplus_max",
        params: "(a: i64, b: i64) -> i64",
        spec: "Return the larger of a and b.",
        body: "assert(call(2, 9) == 9)\n    assert(call(7, 3) == 7)\n    assert(call(4, 4) == 4)",
    },
    PrimitiveDef {
        prefix: "bplus_absdiff",
        params: "(a: i64, b: i64) -> i64",
        spec: "Return the absolute difference of a and b, never negative.",
        body: "assert(call(7, 3) == 4)\n    assert(call(3, 7) == 4)\n    assert(call(5, 5) == 0)",
    },
    PrimitiveDef {
        prefix: "bplus_clamp",
        params: "(value: i64, lo: i64, hi: i64) -> i64",
        spec: "Return value clamped into the inclusive range lo..hi.",
        body: "assert(call(5, 0, 10) == 5)\n    assert(call(-2, 0, 10) == 0)\n    assert(call(15, 0, 10) == 10)",
    },
    PrimitiveDef {
        prefix: "bplus_sign",
        params: "(x: i64) -> i64",
        spec: "Return -1 when x is negative, 0 when x is zero, and 1 when x is positive.",
        body: "assert(call(-7) == -1)\n    assert(call(0) == 0)\n    assert(call(9) == 1)",
    },
    PrimitiveDef {
        prefix: "bplus_min3",
        params: "(a: i64, b: i64, c: i64) -> i64",
        spec: "Return the smallest of a, b and c.",
        body: "assert(call(3, 5, 2) == 2)\n    assert(call(4, 4, 9) == 4)\n    assert(call(7, 1, 8) == 1)",
    },
    PrimitiveDef {
        prefix: "bplus_sum",
        params: "(n: i64) -> i64",
        spec: "Return the sum of all integers from 1 through n; return 0 when n <= 0.",
        body: "assert(call(0) == 0)\n    assert(call(5) == 15)\n    assert(call(10) == 55)\n    assert(call(-3) == 0)",
    },
    PrimitiveDef {
        prefix: "bplus_even",
        params: "(n: i64) -> i64",
        spec: "Return how many even integers lie in 0..n, including zero; return 0 when n <= 0.",
        body: "assert(call(0) == 0)\n    assert(call(6) == 3)\n    assert(call(7) == 3)\n    assert(call(1) == 1)",
    },
];

fn cap_for_level(level: usize) -> usize {
    match level {
        0 | 1 => LEVEL1,
        2 => LEVEL2,
        _ => TOTAL,
    }
}

fn task_for(def: &PrimitiveDef, seed: u64) -> AgentTask {
    let fn_name = format!("{}_{seed:016x}", def.prefix);
    let signature = format!("fn {fn_name}{}", def.params);
    let tests = format!(
        "test \"{}\" {{\n    {}\n}}",
        def.prefix,
        def.body.replace("call", &fn_name)
    );
    let target = format!("src/pb_{}_{seed:016x}.bplus", def.prefix);
    AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(def.spec)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc())
}

pub fn primitive_tasks(seed: u64, count: usize, level: usize) -> Vec<AgentTask> {
    let cap = cap_for_level(level).min(DEFS.len());
    let mut out = Vec::with_capacity(count.min(DEFS.len()));
    for index in 0..count.min(cap.max(1)) {
        let def = &DEFS[index % cap];
        let local_seed = seed.wrapping_add(
            u64::try_from(index)
                .unwrap_or(0)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15),
        );
        out.push(task_for(def, local_seed));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::primitive_tasks;

    #[test]
    fn generates_level_scaled_primitives() {
        let level1 = primitive_tasks(7, 8, 1);
        let level3 = primitive_tasks(7, 8, 3);
        assert_eq!(level1.len(), 4);
        assert_eq!(level3.len(), 8);
        assert!(level3.iter().all(|task| task.test.is_some()));
        assert!(level3.iter().any(|task| task.signature.contains("bplus_sum")));
        assert!(level1.iter().all(|task| !task.signature.contains("bplus_sum")));
    }
}
