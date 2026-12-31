use crate::verify_pool_types::VerifyDiagnostic;

#[path = "compiler_repair_synth.rs"]
mod synth;
#[path = "compiler_repair_split.rs"]
mod split;

pub fn diagnostic_kind(code: &str, message: &str) -> &'static str {
    if message.contains("cannot find type") || message.contains("unresolved type") {
        return "unresolved_type";
    }
    if message.contains("divisor") && message.contains("may be zero") {
        return "zero_divisor";
    }
    match code {
        "E0308" => "type_mismatch",
        "E-DELIM" => "delimiter_error",
        "E0369" => "operator_trait",
        "E0382" => "use_after_move",
        "E0599" => "missing_method",
        "E0412" => "unresolved_type",
        "E0535" => "complexity",
        "E0425" => "unresolved_value",
        "E-ORACLE-TEST" => {
            if message.contains("assert") || message.contains("panicked") {
                "test_assertion"
            } else {
                "test_failure"
            }
        }
        "E-QUALITY-ALLOC" => "quality_alloc",
        "E-QUALITY-PANIC" => "quality_panic",
        "E-QUALITY-STACK" => "quality_stack",
        "E-QUALITY-SIMD" => "quality_simd",
        "E-QUALITY-INSTR" => "quality_instr",
        "E-QUALITY-COMPILE" => "quality_compile",
        "E-QUALITY-IO" => "quality_io",
        _ => "other",
    }
}

fn line_bounds(source: &str, offset: usize) -> Option<(usize, usize)> {
    if offset > source.len() {
        return None;
    }
    let start = source
        .as_bytes()
        .get(..offset)
        .and_then(|bytes| bytes.iter().rposition(|byte| *byte == b'\n'))
        .map_or(0, |index| index.saturating_add(1));
    let end = source
        .get(offset..)
        .and_then(|tail| tail.find('\n'))
        .map_or(source.len(), |delta| offset.saturating_add(delta));
    Some((start, end))
}

fn rewrite_string_add_line(line: &str) -> Option<String> {
    let indent_len = line.len().saturating_sub(line.trim_start().len());
    let indent = line.get(..indent_len)?;
    let trimmed = line.trim_start();
    let (semi, body) = trimmed
        .strip_suffix(';')
        .map_or(("", trimmed), |text| (";", text));
    let (prefix, expr) = if let Some(rest) = body.strip_prefix("return ") {
        ("return ", rest)
    } else if let Some((left, right)) = body.split_once(" = ") {
        let head_end = left.len().saturating_add(3);
        let head = body.get(..head_end)?;
        (head, right)
    } else {
        return None;
    };
    let (lhs, rhs) = expr.split_once(" + ")?;
    Some(format!(
        "{indent}{prefix}format!(\"{{}}{{}}\", {}, {}){semi}",
        lhs.trim(),
        rhs.trim()
    ))
}

fn fix_operator(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    let string_add = item.message.contains("cannot add")
        && (item.message.contains("str") || item.message.contains("String"));
    if item.code != "E0369" && !string_add {
        return None;
    }
    let offset = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let (start, end) = line_bounds(source, offset)?;
    let line = source.get(start..end)?;
    let rewritten = rewrite_string_add_line(line)?;
    let mut out = String::with_capacity(source.len().saturating_add(24));
    out.push_str(source.get(..start)?);
    out.push_str(&rewritten);
    out.push_str(source.get(end..)?);
    Some(out)
}

const CAST_TARGETS: [&str; 10] = [
    "usize", "u64", "i64", "u32", "i32", "u16", "i16", "u8", "i8", "isize",
];

fn cast_target(message: &str) -> Option<&'static str> {
    CAST_TARGETS
        .into_iter()
        .find(|target| message.contains(&format!("expected `{target}`")))
}

fn wrap_option(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if item.code != "E0308" {
        return None;
    }
    let wrapper = if item.message.contains("expected `Option<") {
        "Some"
    } else if item.message.contains("expected `Result<") {
        "Ok"
    } else {
        return None;
    };
    let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let end = usize::try_from(item.end).unwrap_or(start).min(source.len());
    if end <= start {
        return None;
    }
    let snippet = source.get(start..end)?;
    let trimmed = snippet.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("Some(")
        || trimmed.starts_with("None")
        || trimmed.starts_with("Ok(")
        || trimmed.starts_with("Err(")
    {
        return None;
    }
    let mut out = String::with_capacity(source.len().saturating_add(8));
    out.push_str(source.get(..start)?);
    out.push_str(wrapper);
    out.push('(');
    out.push_str(snippet);
    out.push(')');
    out.push_str(source.get(end..)?);
    Some(out)
}

fn inside_function_body(source: &str, offset: usize) -> bool {
    let Some(head) = source.get(..offset.min(source.len())) else {
        return false;
    };
    let Some(fn_pos) = head.rfind("fn ") else {
        return false;
    };
    let Some(open) = source
        .get(fn_pos..)
        .and_then(|tail| tail.find('{'))
        .map(|pos| pos.saturating_add(fn_pos))
    else {
        return false;
    };
    offset > open
}

fn fix_cast(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if item.code != "E0308" {
        return None;
    }
    let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let end = usize::try_from(item.end).unwrap_or(start).min(source.len());
    if end <= start || !inside_function_body(source, start) {
        return None;
    }
    if let Some(wrapped) = wrap_option(source, item) {
        return Some(wrapped);
    }
    let target = cast_target(&item.message)?;
    let snippet = source.get(start..end)?;
    if snippet.trim().is_empty() || snippet.contains(" as ") || snippet.contains("try_from") {
        return None;
    }
    let reference_found = item.message.contains("found `&mut [")
        || item.message.contains("found `&[")
        || item.message.contains("found `&str")
        || item.message.contains("found `String");
    let replacement = if reference_found {
        if target == "usize" {
            format!("({snippet}).len()")
        } else {
            format!("({snippet}).len() as {target}")
        }
    } else if target == "usize" {
        format!("usize::try_from({snippet}).unwrap_or_default()")
    } else {
        format!("({snippet}) as {target}")
    };
    let mut out = String::with_capacity(source.len().saturating_add(replacement.len()));
    out.push_str(source.get(..start)?);
    out.push_str(&replacement);
    out.push_str(source.get(end..)?);
    Some(out)
}

fn replace_expect_calls(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(pos) = rest.find(".expect(") {
        out.push_str(rest.get(..pos).unwrap_or(""));
        let after = rest.get(pos.saturating_add(".expect(".len())..).unwrap_or("");
        let Some(end) = after.find(')') else {
            out.push_str(rest.get(pos..).unwrap_or(""));
            return out;
        };
        out.push_str(".unwrap_or_default()");
        rest = after.get(end.saturating_add(1)..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

fn closing_delimiter(opening: char) -> Option<char> {
    match opening {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

fn fix_unclosed_delimiters(source: &str) -> Option<String> {
    let mut stack = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in source.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        } else if matches!(ch, '(' | '[' | '{') {
            stack.push(ch);
        } else if matches!(ch, ')' | ']' | '}') {
            let expected = match ch {
                ')' => '(',
                ']' => '[',
                _ => '{',
            };
            if stack.last().copied() == Some(expected) {
                stack.pop();
            }
        }
    }
    if stack.is_empty() {
        return None;
    }
    let mut out = source.to_owned();
    for opening in stack.iter().rev() {
        if let Some(closing) = closing_delimiter(*opening) {
            out.push(closing);
            out.push('\n');
        }
    }
    Some(out)
}

fn fix_quality_panic(source: &str) -> Option<String> {
    let fixed = replace_expect_calls(&source.replace(".unwrap()", ".unwrap_or_default()"));
    (fixed != source).then_some(fixed)
}
pub fn add_contract_structs(source: &str, signature: &str) -> String {
    synth::contract_structs(signature, source).unwrap_or_else(|| source.to_owned())
}

pub fn repair_with_diagnostics(source: &str, diagnostics: &[VerifyDiagnostic]) -> String {
    let mut out = source.to_owned();
    for item in diagnostics.iter().take(8) {
        let next = match diagnostic_kind(item.code.as_str(), &item.message) {
            "unresolved_type" => synth::fix_missing_type(&out, item),
            "unresolved_value" => synth::fix_missing_value(&out, item),
            "operator_trait" => fix_operator(&out, item),
            "zero_divisor" => synth::fix_zero_divisor(&out, item),
            "type_mismatch" => fix_cast(&out, item),
            "delimiter_error" => fix_unclosed_delimiters(&out),
            "quality_panic" => fix_quality_panic(&out),
            "complexity" => split::split_complexity(&out, item),
            _ => None,
        };
        if let Some(next) = next {
            out = next;
        }
    }
    out
}
#[cfg(test)]
#[path = "compiler_repair_tests.rs"]
mod tests;