use crate::decoder_guard::{Contract, parse_contract};

pub fn build_signature(
    parent: &str,
    name: &str,
    params: &[(String, String)],
    ret: &str,
) -> Option<String> {
    let position = parent.find("fn ")?;
    let prefix = parent.get(..position)?;
    let rendered: Vec<String> = params
        .iter()
        .map(|(param, ty)| format!("{param}: {ty}"))
        .collect();
    let head = format!("{prefix}fn {name}({})", rendered.join(", "));
    let ret = ret.trim();
    if ret.is_empty() {
        Some(head)
    } else {
        Some(format!("{head} -> {ret}"))
    }
}

pub fn helper_signature(parent: &str, name: &str) -> Option<String> {
    let contract = parse_contract(parent);
    build_signature(parent, name, &contract.params, &contract.return_type)
}

pub fn replace_return(signature: &str, new_return: &str) -> String {
    signature.rfind("->").map_or_else(
        || format!("{} -> {new_return}", signature.trim_end()),
        |position| {
            let head = signature.get(..position).unwrap_or(signature).trim_end();
            format!("{head} -> {new_return}")
        },
    )
}

pub fn chained_signature(
    parent: &str,
    contract: &Contract,
    name: &str,
    prev_type: Option<&str>,
    from: usize,
    ret: &str,
) -> Option<String> {
    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(prev) = prev_type {
        params.push(("prev".to_owned(), prev.to_owned()));
    }
    if let Some(rest) = contract.params.get(from..) {
        params.extend(rest.iter().cloned());
    }
    build_signature(parent, name, &params, ret)
}
