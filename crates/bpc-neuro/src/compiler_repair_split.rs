use crate::verify_pool_types::VerifyDiagnostic;

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn contains_ident(text: &str, name: &str) -> bool {
    let mut offset = 0_usize;
    while let Some(found) = text.get(offset..).and_then(|rest| rest.find(name)) {
        let start = offset.saturating_add(found);
        let end = start.saturating_add(name.len());
        let before_ok = text
            .get(..start)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|ch| !is_ident(ch));
        let after_ok = text
            .get(end..)
            .and_then(|tail| tail.chars().next())
            .is_none_or(|ch| !is_ident(ch));
        if before_ok && after_ok {
            return true;
        }
        offset = end;
    }
    false
}

fn quoted_name(message: &str) -> Option<&str> {
    let pos = message.find("function `")?;
    let tail = message.get(pos.saturating_add(10)..)?;
    let end = tail.find('`')?;
    tail.get(..end)
}

fn matching_brace(source: &str, open: usize) -> Option<usize> {
    let mut depth = 0_i32;
    for (offset, ch) in source.get(open..)?.char_indices() {
        if ch == '{' {
            depth = depth.saturating_add(1);
        } else if ch == '}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(open.saturating_add(offset));
            }
        }
    }
    None
}

fn find_fn(source: &str, name: &str) -> Option<usize> {
    let needle = format!("fn {name}(");
    let pos = source.find(&needle)?;
    let before_ok = source
        .get(..pos)
        .and_then(|head| head.chars().next_back())
        .is_none_or(|ch| !is_ident(ch));
    before_ok.then_some(pos)
}

fn statements(body: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0_i32;
    for line in body.lines() {
        if current.is_empty() && line.trim().is_empty() {
            continue;
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(line);
        for ch in line.chars() {
            if ch == '{' {
                depth = depth.saturating_add(1);
            } else if ch == '}' {
                depth = depth.saturating_sub(1);
            }
        }
        if depth <= 0 {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_owned());
            }
            current.clear();
            depth = 0;
        }
    }
    if !current.trim().is_empty() {
        return None;
    }
    Some(out)
}

fn parse_params(header: &str) -> Option<Vec<(String, String)>> {
    let open = header.find('(')?;
    let close = header.rfind(')')?;
    if close <= open {
        return None;
    }
    let inner = header.get(open.saturating_add(1)..close)?;
    let mut pairs = Vec::new();
    for part in inner.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (name, ty) = trimmed.split_once(':')?;
        pairs.push((name.trim().to_owned(), ty.trim().to_owned()));
    }
    Some(pairs)
}

fn pick_sentinel(source: &str) -> i64 {
    let mut value = 9_000_000_001_i64;
    while source.contains(&value.to_string()) {
        value = value.saturating_add(1);
    }
    value
}

fn build_helper(
    name: &str,
    ret: &str,
    params: &[(String, String)],
    first: &[String],
    sentinel: i64,
) -> String {
    let used: Vec<(String, String)> = params
        .iter()
        .filter(|(param, _)| first.iter().any(|stmt| contains_ident(stmt, param)))
        .map(|(param, ty)| (param.clone(), ty.clone()))
        .collect();
    let signature: Vec<String> = used
        .iter()
        .map(|(param, ty)| format!("{param}: {ty}"))
        .collect();
    let mut out = format!("fn {name}({}) -> {ret} {{\n", signature.join(", "));
    for stmt in first {
        out.push_str(stmt);
        out.push('\n');
    }
    out.push_str(&format!("    return {sentinel}\n}}\n"));
    out
}

fn call_args(params: &[(String, String)], first: &[String]) -> String {
    params
        .iter()
        .filter(|(param, _)| first.iter().any(|stmt| contains_ident(stmt, param)))
        .map(|(param, _)| format!("{param}: {param}"))
        .collect::<Vec<String>>()
        .join(", ")
}

pub fn split_complexity(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if item.code != "E0535" {
        return None;
    }
    let name = quoted_name(&item.message)?;
    let start = find_fn(source, name)?;
    let header_end = source.get(start..)?.find('{')?.saturating_add(start);
    let close = matching_brace(source, header_end)?;
    let header = source.get(start..header_end)?.trim();
    let params = parse_params(header)?;
    let ret = header
        .get(header.rfind(')')?.saturating_add(1)..)?
        .trim()
        .strip_prefix("->")?
        .trim();
    if ret != "i64" {
        return None;
    }
    let body = source.get(header_end.saturating_add(1)..close)?;
    let stmts = statements(body)?;
    if stmts.len() < 4 {
        return None;
    }
    let (guards, tail) = stmts.split_at(stmts.len().saturating_sub(1));
    if !guards
        .iter()
        .all(|stmt| stmt.trim_start().starts_with("if ") && stmt.contains("return"))
    {
        return None;
    }
    let half = guards.len() / 2;
    let (first, rest) = guards.split_at(half);
    let helper_name = format!("{name}_part1");
    if source.contains(&helper_name) {
        return None;
    }
    let sentinel = pick_sentinel(source);
    let helper = build_helper(&helper_name, ret, &params, first, sentinel);
    let mut main = format!("{header} {{\n");
    main.push_str(&format!(
        "    let part: {ret} = {helper_name}({})\n",
        call_args(&params, first)
    ));
    main.push_str(&format!("    if part != {sentinel} {{\n        return part\n    }}\n"));
    for stmt in rest {
        main.push_str(stmt);
        main.push('\n');
    }
    main.push_str(tail.first()?);
    main.push_str("\n}\n");
    let mut out = String::with_capacity(source.len().saturating_add(helper.len()));
    out.push_str(source.get(..start)?);
    out.push_str(&helper);
    out.push('\n');
    out.push_str(&main);
    out.push_str(source.get(close.saturating_add(1)..)?);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::split_complexity;
    use crate::verify_pool_types::VerifyDiagnostic;

    #[test]
    fn splits_long_guard_chain_into_helper() {
        let mut source = String::from("fn f(a: i64, b: i64) -> i64 {\n");
        for index in 0..10 {
            source.push_str(&format!(
                "    if a == {index} && b == 1 {{\n        return {}\n    }}\n",
                index + 2
            ));
        }
        source.push_str("    return 0\n}\n");
        let item = VerifyDiagnostic {
            code: "E0535".to_owned(),
            message: "function `f` has cyclomatic complexity 20 (limit 12)".to_owned(),
            start: 0,
            end: 1,
            penalty_milli: -1,
            syntax: false,
            progress_milli: 0,
        };
        let fixed = split_complexity(&source, &item).expect("split");
        assert!(fixed.contains("fn f_part1("));
        assert!(fixed.contains("if part !="));
        assert!(fixed.contains("return 0"));
    }
}
