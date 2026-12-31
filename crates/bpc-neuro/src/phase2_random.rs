use std::fmt::Write as _;

use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

const FOLD_OP_COUNT: u64 = 6;

#[derive(Clone, Copy)]
enum ShiftOp {
    Shl,
    Shr,
    And,
    Xor,
    Or,
    Add,
    Sub,
    VarShl,
}

struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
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

    fn range(&mut self, low: i64, high: i64) -> i64 {
        let span = u64::try_from(high.saturating_sub(low).saturating_add(1))
            .unwrap_or(1)
            .max(1);
        let offset = i64::try_from(self.next() % span).unwrap_or(0);
        low.saturating_add(offset)
    }

    fn pick_op(&mut self) -> ShiftOp {
        match self.next() % 8 {
            0 => ShiftOp::Shl,
            1 => ShiftOp::Shr,
            2 => ShiftOp::And,
            3 => ShiftOp::Xor,
            4 => ShiftOp::Or,
            5 => ShiftOp::Add,
            6 => ShiftOp::Sub,
            _ => ShiftOp::VarShl,
        }
    }
}

fn parameter_for(op: ShiftOp, rng: &mut Rng) -> i64 {
    match op {
        ShiftOp::Shl | ShiftOp::Shr => rng.range(1, 3),
        ShiftOp::And => rng.range(3, 7),
        ShiftOp::Xor | ShiftOp::Or => rng.range(1, 31),
        ShiftOp::Add | ShiftOp::Sub => rng.range(1, 15),
        ShiftOp::VarShl => 3,
    }
}

fn step_expr(op: ShiftOp, prev: &str, parameter: i64) -> String {
    match op {
        ShiftOp::Shl => format!("{prev} << {parameter}"),
        ShiftOp::Shr => format!("{prev} >> {parameter}"),
        ShiftOp::And => format!("{prev} & {}", (1_i64 << parameter) - 1),
        ShiftOp::Xor => format!("{prev} ^ {parameter}"),
        ShiftOp::Or => format!("{prev} | {parameter}"),
        ShiftOp::Add => format!("{prev} + {parameter}"),
        ShiftOp::Sub => format!("{prev} - {parameter}"),
        ShiftOp::VarShl => format!("{prev} << (amount & {parameter})"),
    }
}

fn apply_step(op: ShiftOp, value: i64, parameter: i64, amount: i64) -> i64 {
    match op {
        ShiftOp::Shl => value << parameter,
        ShiftOp::Shr => value >> parameter,
        ShiftOp::And => value & ((1_i64 << parameter) - 1),
        ShiftOp::Xor => value ^ parameter,
        ShiftOp::Or => value | parameter,
        ShiftOp::Add => value + parameter,
        ShiftOp::Sub => value - parameter,
        ShiftOp::VarShl => value << (amount & parameter),
    }
}

fn test_module(asserts: &str) -> String {
    format!(
        "#[cfg(test)]\nmod random_tests {{\n    use super::*;\n\n    #[test]\n    fn generated_cases() {{\n{asserts}    }}\n}}\n"
    )
}

fn make_task(
    language: CodeLanguage,
    name: &str,
    params: &str,
    spec: &str,
    test: Option<String>,
) -> AgentTask {
    let prefix = match language {
        CodeLanguage::Rust => "pub fn ",
        CodeLanguage::BPlus => "fn ",
    };
    let extension = match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    };
    let signature = format!("{prefix}{name}({params}) -> i64");
    let target = format!("src/phase2/random_{name}.{extension}");
    let task = AgentTask::new(language, &target, &signature).with_spec(spec);
    match test {
        Some(source) => task.with_test(&source),
        None => task,
    }
}

fn shift_test(name: &str, ops: &[(ShiftOp, i64)], rng: &mut Rng) -> String {
    let mut asserts = String::new();
    for _ in 0..3 {
        let value = rng.range(0, 63);
        let amount = rng.range(0, 3);
        let mut expected = value;
        for (op, parameter) in ops {
            expected = apply_step(*op, expected, *parameter, amount);
        }
        let _ = writeln!(
            asserts,
            "        assert_eq!({name}({value}, {amount}), {expected});"
        );
    }
    test_module(&asserts)
}

fn shift_task(language: CodeLanguage, name: &str, rng: &mut Rng) -> AgentTask {
    let count = usize::try_from(rng.range(2, 5)).unwrap_or(3);
    let mut ops = Vec::new();
    for _ in 0..count {
        let op = rng.pick_op();
        let parameter = parameter_for(op, rng);
        ops.push((op, parameter));
    }
    if !ops
        .iter()
        .any(|(op, _)| matches!(op, ShiftOp::VarShl))
    {
        let width = u64::try_from(ops.len()).unwrap_or(1);
        let position = usize::try_from(rng.below(width)).unwrap_or(0);
        if let Some(slot) = ops.get_mut(position) {
            *slot = (ShiftOp::VarShl, 3);
        }
    }
    let mut segments = Vec::new();
    let mut prev = String::from("value");
    for (index, (op, parameter)) in ops.iter().enumerate() {
        let next = format!("step_{index}");
        segments.push(format!("let {next} = {}", step_expr(*op, &prev, *parameter)));
        prev = next;
    }
    segments.push(format!("return {prev}"));
    let spec = segments.join(", ");
    let test = match language {
        CodeLanguage::Rust => Some(shift_test(name, &ops, rng)),
        CodeLanguage::BPlus => None,
    };
    make_task(language, name, "value: i64, amount: i64", &spec, test)
}

fn pick_fold_op(rng: &mut Rng) -> &'static str {
    match rng.below(FOLD_OP_COUNT) {
        0 => "+",
        1 => "-",
        2 => "*",
        3 => "|",
        4 => "&",
        _ => "^",
    }
}

fn fold_values(values: &[i64], op: &str, init: i64) -> i64 {
    let mut acc = init;
    for item in values {
        acc = match op {
            "+" => acc + *item,
            "-" => acc - *item,
            "*" => acc * *item,
            "|" => acc | *item,
            "&" => acc & *item,
            _ => acc ^ *item,
        };
    }
    acc
}

fn post_value(acc: i64, mode: u64, amount: i64) -> i64 {
    match mode {
        0 => acc << (amount & 3),
        1 => acc >> (amount & 3),
        2 => acc << (amount & 1),
        _ => acc ^ (amount & 7),
    }
}

fn post_expr(acc: &str, mode: u64) -> String {
    match mode {
        0 => format!("{acc} << (amount & 3)"),
        1 => format!("{acc} >> (amount & 3)"),
        2 => format!("{acc} << (amount & 1)"),
        _ => format!("{acc} ^ (amount & 7)"),
    }
}

fn fold_test(name: &str, op: &str, init: i64, mode: u64, rng: &mut Rng) -> String {
    let mut asserts = String::new();
    for _ in 0..3 {
        let length = usize::try_from(rng.range(1, 5)).unwrap_or(1);
        let high = if op == "*" { 4 } else { 15 };
        let mut values = Vec::new();
        for _ in 0..length {
            values.push(rng.range(0, high));
        }
        let amount = rng.range(0, 3);
        let folded = fold_values(&values, op, init);
        let expected = post_value(folded, mode, amount);
        let items: Vec<String> = values.iter().map(|value| value.to_string()).collect();
        let _ = writeln!(
            asserts,
            "        assert_eq!({name}(&[{}], {amount}), {expected});",
            items.join(", ")
        );
    }
    test_module(&asserts)
}

fn fold_task(name: &str, rng: &mut Rng) -> AgentTask {
    let op = pick_fold_op(rng);
    let init = if op == "*" { rng.range(1, 3) } else { rng.range(0, 3) };
    let acc = if rng.below(2) == 0 { "total" } else { "acc" };
    let mode = rng.below(4);
    let spec = format!(
        "fold data with {op} from {init} into {acc} return {}",
        post_expr(acc, mode)
    );
    let test = fold_test(name, op, init, mode, rng);
    make_task(
        CodeLanguage::Rust,
        name,
        "data: &[i64], amount: i64",
        &spec,
        Some(test),
    )
}

pub fn random_training_tasks(seed: u64, count: usize) -> Vec<AgentTask> {
    let mut rng = Rng::new(seed);
    let mut tasks = Vec::with_capacity(count);
    for index in 0..count {
        let name = format!("rand_{seed:016x}_{index}");
        let mut task = match index % 6 {
            0 | 3 => fold_task(&name, &mut rng),
            1 | 5 => shift_task(CodeLanguage::Rust, &name, &mut rng),
            _ => shift_task(CodeLanguage::BPlus, &name, &mut rng),
        };
        task.seed = seed ^ u64::try_from(index).unwrap_or(0);
        tasks.push(task);
    }
    tasks
}

#[cfg(test)]
#[path = "phase2_random_tests.rs"]
mod tests;
