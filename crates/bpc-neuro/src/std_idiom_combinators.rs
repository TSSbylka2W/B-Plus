use super::push;

pub(super) fn add_options(out: &mut Vec<(String, String)>) {
    let ops = ["and_then", "map_or", "ok_or", "filter", "or_else", "zip"];
    for index in 0..30_u32 {
        let op = ops[usize::try_from(index % 6).unwrap_or(0)];
        let delta = i64::from(index % 9) + 1;
        let code = match op {
            "and_then" => format!(
                "pub fn option_step(value: Option<i64>) -> Option<i64> {{\n    value.and_then(|item| item.checked_add({delta}))\n}}\n"
            ),
            "map_or" => format!(
                "pub fn option_step(value: Option<i64>) -> i64 {{\n    value.map_or({delta}, |item| item.saturating_add({delta}))\n}}\n"
            ),
            "ok_or" => format!(
                "pub fn option_step(value: Option<i64>) -> Result<i64, i64> {{\n    value.ok_or({delta})\n}}\n"
            ),
            "filter" => format!(
                "pub fn option_step(value: Option<i64>) -> Option<i64> {{\n    value.filter(|item| *item > {delta})\n}}\n"
            ),
            "or_else" => format!(
                "pub fn option_step(value: Option<i64>) -> Option<i64> {{\n    value.or_else(|| ({delta} > 0).then_some({delta}))\n}}\n"
            ),
            _ => format!(
                "pub fn option_step(value: Option<i64>) -> Option<(i64, i64)> {{\n    value.zip(Some({delta}))\n}}\n"
            ),
        };
        let sig = match op {
            "map_or" => "pub fn option_step(value: Option<i64>) -> i64",
            "ok_or" => "pub fn option_step(value: Option<i64>) -> Result<i64, i64>",
            "zip" => "pub fn option_step(value: Option<i64>) -> Option<(i64, i64)>",
            _ => "pub fn option_step(value: Option<i64>) -> Option<i64>",
        };
        push(
            out,
            sig,
            &format!("apply Option::{op} combinator variant {index} with constant {delta}"),
            code,
        );
    }
}

pub(super) fn add_results(out: &mut Vec<(String, String)>) {
    let ops = ["map", "map_err", "and_then", "unwrap_or", "ok", "err"];
    for index in 0..30_u32 {
        let op = ops[usize::try_from(index % 6).unwrap_or(0)];
        let delta = i64::from(index % 11) + 1;
        let code = match op {
            "map" => format!(
                "pub fn result_step(value: Result<i64, i64>) -> Result<i64, i64> {{\n    value.map(|item| item.saturating_add({delta}))\n}}\n"
            ),
            "map_err" => format!(
                "pub fn result_step(value: Result<i64, i64>) -> Result<i64, i64> {{\n    value.map_err(|err| err.saturating_add({delta}))\n}}\n"
            ),
            "and_then" => format!(
                "pub fn result_step(value: Result<i64, i64>) -> Result<i64, i64> {{\n    value.and_then(|item| item.checked_add({delta}).ok_or(-{delta}))\n}}\n"
            ),
            "unwrap_or" => format!(
                "pub fn result_step(value: Result<i64, i64>) -> i64 {{\n    value.unwrap_or({delta})\n}}\n"
            ),
            "ok" => {
                "pub fn result_step(value: Result<i64, i64>) -> Option<i64> {\n    value.ok()\n}\n"
                    .to_owned()
            }
            _ => {
                "pub fn result_step(value: Result<i64, i64>) -> Option<i64> {\n    value.err()\n}\n"
                    .to_owned()
            }
        };
        let sig = match op {
            "unwrap_or" => "pub fn result_step(value: Result<i64, i64>) -> i64",
            "ok" | "err" => "pub fn result_step(value: Result<i64, i64>) -> Option<i64>",
            _ => "pub fn result_step(value: Result<i64, i64>) -> Result<i64, i64>",
        };
        push(
            out,
            sig,
            &format!("apply Result::{op} combinator variant {index} with constant {delta}"),
            code,
        );
    }
}
