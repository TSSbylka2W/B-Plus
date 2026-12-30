use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::oracle_tests::int_literal;
use std::fmt::Write as _;

fn bplus_arg(ty: &str, name: &str, variant: usize) -> Option<String> {
    match ty.trim() {
        "i64" | "i32" | "i16" | "i8" | "isize" => Some(int_literal("i64", variant)),
        "bool" => Some(if variant % 2 == 1 { "true" } else { "false" }.to_owned()),
        _ => {
            let _ = name;
            None
        }
    }
}

pub fn bplus_test_block(task: &AgentTask) -> Option<String> {
    if let Some(test) = task.test.as_deref().filter(|text| !text.trim().is_empty()) {
        return Some(test.to_owned());
    }
    let contract = parse_contract(&task.signature);
    let name = if contract.name.is_empty() {
        "solution"
    } else {
        contract.name.as_str()
    };
    let ret = contract.return_type.trim();
    let result_type = match ret {
        "" | "()" | "void" => "void",
        "i8" | "i16" | "i32" | "i64" | "isize" => ret,
        "bool" => "bool",
        _ => return None,
    };
    let mut out = String::new();
    for variant in 0..2_usize {
        let args: Option<Vec<String>> = contract
            .params
            .iter()
            .map(|(param, ty)| bplus_arg(ty, param, variant))
            .collect();
        let args = args?;
        let call = format!("{name}({})", args.join(", "));
        let _ = writeln!(out, "test \"oracle_boundary_{variant}\" {{");
        if result_type == "void" {
            let _ = writeln!(out, "    {call}");
        } else if result_type == "bool" {
            let _ = writeln!(out, "    assert({call} == {call})");
        } else {
            let _ = writeln!(out, "    let oracle_first: {result_type} = {call}");
            let _ = writeln!(out, "    let oracle_second: {result_type} = {call}");
            let _ = writeln!(out, "    assert(oracle_first == oracle_second)");
        }
        out.push_str("}\n");
    }
    if contract.params.iter().all(|(_, ty)| ty.trim() == "i64") {
        let args = vec!["oracle_value"; contract.params.len()].join(", ");
        let call = format!("{name}({args})");
        out.push_str("test \"oracle_property\" {\n    for oracle_index in 0..16 {\n        let oracle_value: i64 = oracle_index - 8\n");
        if result_type == "void" {
            let _ = writeln!(out, "        {call}");
        } else if result_type == "bool" {
            let _ = writeln!(out, "        assert({call} == {call})");
        } else {
            let _ = writeln!(out, "        let first: {result_type} = {call}");
            let _ = writeln!(out, "        let second: {result_type} = {call}");
            let _ = writeln!(out, "        assert(first == second)");
        }
        out.push_str("    }\n}\n");
    }
    Some(out)
}
