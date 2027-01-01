use crate::decoder_guard::{Contract, parse_contract};
use crate::neuro_agent::AgentTask;
use std::fmt::Write as _;

const INT_TYPES: [&str; 10] = [
    "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize",
];
const FLOAT_TYPES: [&str; 2] = ["f32", "f64"];

fn normalized(ty: &str) -> String {
    ty.trim().trim_start_matches("&'a ").trim().to_owned()
}

pub fn int_literal(ty: &str, variant: usize) -> String {
    let unsigned = ty.starts_with('u');
    match (variant, unsigned) {
        (0, _) => "0".to_owned(),
        (1, _) => "1".to_owned(),
        (2, false) => "-1".to_owned(),
        (2, true) | (_, false) => "2".to_owned(),
        (_, true) => "3".to_owned(),
    }
}

fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '<' | '(' | '[' => depth = depth.saturating_add(1),
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(text.get(start..index).unwrap_or("").trim());
                start = index.saturating_add(1);
            }
            _ => {}
        }
    }
    let tail = text.get(start..).unwrap_or("").trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn generic_inner<'a>(ty: &'a str, head: &str) -> Option<&'a str> {
    let rest = ty.strip_prefix(head)?.strip_suffix('>')?;
    Some(rest.trim())
}

fn rust_slice_value(inner: &str, variant: usize) -> String {
    if inner == "u8" {
        return match variant {
            0 => "&b\"\"[..]".to_owned(),
            1 => "&b\"\\x00\"[..]".to_owned(),
            2 => "&b\"\\x01\\x02\\x03\"[..]".to_owned(),
            _ => "&b\"\\x80\\x80\\x01\"[..]".to_owned(),
        };
    }
    match inner {
        "i64" | "u64" | "usize" => match variant {
            0 => "&[]".to_owned(),
            1 => "&[0]".to_owned(),
            2 => "&[1, 2, 3]".to_owned(),
            _ => "&[3, 1, 2, 1]".to_owned(),
        },
        _ => "&[]".to_owned(),
    }
}

fn rust_array_value(inner: &str, variant: usize) -> Option<String> {
    let (elem, len_text) = inner.split_once(';')?;
    let count = len_text.trim().parse::<usize>().ok()?;
    let value = match elem.trim() {
        "u8" => match variant {
            0 | 1 => "0u8",
            2 => "255u8",
            _ => "1u8",
        }
        .to_owned(),
        "u32" | "u64" | "usize" | "i32" | "i64" => int_literal(elem.trim(), variant),
        _ => return None,
    };
    Some(format!("[{value}; {count}]"))
}

fn rust_mut_slice_value(inner: &str) -> Option<String> {
    match inner.trim() {
        "u8" => Some("&mut [0u8; 4096][..]".to_owned()),
        "u32" => Some("&mut [0u32; 256][..]".to_owned()),
        "i32" => Some("&mut [0i32; 64][..]".to_owned()),
        "i64" => Some("&mut [0i64; 64][..]".to_owned()),
        "u64" => Some("&mut [0u64; 64][..]".to_owned()),
        "usize" => Some("&mut [0usize; 64][..]".to_owned()),
        _ => None,
    }
}

fn rust_vec_value(inner: &str, variant: usize) -> String {
    if inner.starts_with('(') && inner.ends_with(')') {
        return match variant {
            0 => "Vec::new()".to_owned(),
            1 => "vec![(0, 0)]".to_owned(),
            2 => "vec![(1, 4), (2, 3), (5, 6)]".to_owned(),
            _ => "vec![(-2, 1), (0, 0), (0, 1)]".to_owned(),
        };
    }
    if inner == "i64" || inner == "usize" || inner == "u32" || inner == "i32" {
        return match variant {
            0 => "Vec::new()".to_owned(),
            1 => "vec![0]".to_owned(),
            2 => "vec![1, 2, 3]".to_owned(),
            _ => "vec![3, 1, 2, 1]".to_owned(),
        };
    }
    if inner == "String" || inner == "&str" {
        return match variant {
            0 => "Vec::new()".to_owned(),
            1 => "vec![String::from(\"a\")]".to_owned(),
            2 => "vec![String::from(\"k=v\"), String::from(\"x=y\")]".to_owned(),
            _ => "vec![String::from(\"a,b\"), String::from(\"c,d\")]".to_owned(),
        };
    }
    "Vec::new()".to_owned()
}

fn rust_value(ty: &str, variant: usize) -> Option<String> {
    let clean = normalized(ty);
    if INT_TYPES.contains(&clean.as_str()) {
        return Some(int_literal(&clean, variant));
    }
    if clean == "bool" {
        return Some(if variant % 2 == 1 { "true" } else { "false" }.to_owned());
    }
    if FLOAT_TYPES.contains(&clean.as_str()) {
        return Some(
            match variant {
                0 => "0.0",
                1 => "1.0",
                2 => "-1.0",
                _ => "2.5",
            }
            .to_owned(),
        );
    }
    if clean == "char" {
        return Some("'a'".to_owned());
    }
    if clean == "&str" || clean == "str" {
        return Some(
            match variant {
                0 => "\"\"",
                1 => "\"abc\"",
                2 => "\" a,b \"",
                _ => "\"123\"",
            }
            .to_owned(),
        );
    }
    if clean == "String" {
        return Some(match variant {
            0 => "String::new()".to_owned(),
            1 => "String::from(\"abc\")".to_owned(),
            2 => "String::from(\" a,b \")".to_owned(),
            _ => "String::from(\"123\")".to_owned(),
        });
    }
    if let Some(inner) = generic_inner(&clean, "Vec<") {
        return Some(rust_vec_value(inner, variant));
    }
    if let Some(inner) = generic_inner(&clean, "Option<") {
        let value = rust_value(inner, variant)?;
        return Some(if variant == 0 {
            "None".to_owned()
        } else {
            format!("Some({value})")
        });
    }
    if let Some(inner) = clean
        .strip_prefix("&mut [")
        .and_then(|rest| rest.strip_suffix(']'))
    {
        return rust_mut_slice_value(inner);
    }
    if let Some(inner) = clean
        .strip_prefix("&[")
        .and_then(|rest| rest.strip_suffix(']'))
    {
        if inner.contains(';') {
            let array = rust_array_value(inner, variant)?;
            return Some(format!("&{array}"));
        }
        return Some(rust_slice_value(inner.trim(), variant));
    }
    if clean.starts_with('[') && clean.ends_with(']') {
        let inner = clean.get(1..clean.len().saturating_sub(1)).unwrap_or("");
        return rust_array_value(inner, variant);
    }
    if clean.starts_with('(') && clean.ends_with(')') {
        let inner = clean.get(1..clean.len().saturating_sub(1)).unwrap_or("");
        let parts = split_top_level(inner);
        if parts.is_empty() {
            return Some("()".to_owned());
        }
        let values: Option<Vec<String>> =
            parts.iter().map(|part| rust_value(part, variant)).collect();
        let values = values?;
        return Some(format!("({})", values.join(", ")));
    }
    None
}

fn rust_eq_type(ty: &str) -> bool {
    let clean = normalized(ty);
    INT_TYPES.contains(&clean.as_str())
        || matches!(clean.as_str(), "bool" | "char" | "String" | "&str" | "str")
        || FLOAT_TYPES.contains(&clean.as_str())
        || clean.starts_with("Vec<")
        || clean.starts_with("Option<")
        || (clean.starts_with('(') && clean.ends_with(')'))
}

pub fn rust_call(name: &str, contract: &Contract, variant: usize) -> Option<String> {
    let args: Option<Vec<String>> = contract
        .params
        .iter()
        .map(|(_, ty)| rust_value(ty, variant))
        .collect();
    let args = args?;
    Some(format!("{name}({})", args.join(", ")))
}

fn rust_property_loop(name: &str, contract: &Contract) -> Option<String> {
    if contract
        .params
        .iter()
        .any(|(_, ty)| !matches!(normalized(ty).as_str(), "i64" | "bool"))
    {
        return None;
    }
    let mut args = Vec::new();
    for (index, (_, ty)) in contract.params.iter().enumerate() {
        if normalized(ty) == "bool" {
            args.push(format!("((state >> {index}) & 1) == 1"));
        } else {
            args.push(format!("(((state >> {}) as i64) % 17) - 8", index * 7));
        }
    }
    let call = format!("{name}({})", args.join(", "));
    let check = if rust_eq_type(&contract.return_type) {
        format!(
            "            let first = {call};\n            let second = {call};\n            assert_eq!(first, second);"
        )
    } else {
        format!("            let _ = {call};")
    };
    Some(format!(
        "    #[test]\n    fn oracle_property_determinism() {{\n        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;\n        for _ in 0..64 {{\n            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);\n{check}\n        }}\n    }}\n"
    ))
}

fn escape_rust_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out
}

fn auto_rust_tests(task: &AgentTask) -> Option<String> {
    let contract = parse_contract(&task.signature);
    let name = if contract.name.is_empty() {
        "solution"
    } else {
        contract.name.as_str()
    };
    let mut body = String::new();
    let _ = writeln!(
        body,
        "#[cfg(test)]\nmod __bpc_oracle_tests {{\n    use super::*;"
    );
    for variant in 0..4_usize {
        let call = rust_call(name, &contract, variant)?;
        let check = if rust_eq_type(&contract.return_type) {
            let call_literal = escape_rust_string(&call);
            format!(
                "let first = {call};\n        let second = {call};\n        assert_eq!(first, second, \"bpc_call={call_literal}\");"
            )
        } else {
            format!("let _ = {call};")
        };
        let _ = writeln!(
            body,
            "    #[test]\n    fn oracle_boundary_{variant}() {{\n        {check}\n    }}"
        );
    }
    if let Some(property) = rust_property_loop(name, &contract) {
        body.push_str(&property);
    }
    body.push_str("}\n");
    Some(body)
}

pub fn rust_test_module(task: &AgentTask) -> Option<String> {
    let mut body = match task.test.as_deref().filter(|text| !text.trim().is_empty()) {
        Some(test) => test.to_owned(),
        None => auto_rust_tests(task)?,
    };
    if let Some(quality) = crate::oracle_quality::zero_alloc_module(task) {
        body.push_str(&quality);
    }
    Some(body)
}
