use crate::verify_pool_types::VerifyDiagnostic;

fn looks_like_rust(source: &str) -> bool {
    source.contains("pub fn ") || source.contains(';')
}

fn quoted_name(message: &str, marker: &str) -> Option<String> {
    let start = message.find(marker)?.saturating_add(marker.len());
    let rest = message.get(start..)?.trim_start();
    let rest = rest.strip_prefix('`').unwrap_or(rest);
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let name = rest.get(..end)?;
    if name.is_empty() || name.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        None
    } else {
        Some(name.to_owned())
    }
}

fn type_name(message: &str) -> Option<String> {
    for marker in [
        "cannot find type ",
        "cannot find struct ",
        "unresolved type ",
        "unknown type ",
        "undefined type ",
        "cannot find ",
    ] {
        if let Some(name) = quoted_name(message, marker)
            && name
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_uppercase())
        {
            return Some(name);
        }
    }
    None
}

fn value_name(message: &str) -> Option<String> {
    for marker in [
        "cannot find value ",
        "unresolved value ",
        "unknown value ",
        "undefined value ",
        "cannot find function ",
        "unresolved name ",
    ] {
        if let Some(name) = quoted_name(message, marker) {
            return Some(name);
        }
    }
    None
}

fn infer_field_type(expr: &str) -> &'static str {
    let trimmed = expr.trim();
    if trimmed.starts_with('"') {
        "&'static str"
    } else if matches!(trimmed, "true" | "false") {
        "bool"
    } else {
        "i64"
    }
}

fn literal_start(source: &str, marker: &str) -> Option<usize> {
    for (start, _) in source.match_indices(marker) {
        let prefix = source.get(..start).unwrap_or("").trim_end();
        if prefix.ends_with("->") || prefix.ends_with("struct") {
            continue;
        }
        return Some(start);
    }
    None
}

fn fields_from_literal(source: &str, name: &str) -> Vec<(String, &'static str)> {
    let marker = format!("{name} {{");
    let Some(start) = literal_start(source, &marker) else {
        return Vec::new();
    };
    let after = source
        .get(start.saturating_add(marker.len())..)
        .unwrap_or("");
    let end = after.find('}').unwrap_or(after.len());
    let inside = after.get(..end).unwrap_or("");
    let mut fields: Vec<(String, &'static str)> = Vec::new();
    for part in inside.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (field, ty) = match trimmed.split_once(':') {
            Some((left, right)) => (left.trim(), infer_field_type(right)),
            None => (trimmed, "i64"),
        };
        if field.is_empty()
            || !field
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            || fields.iter().any(|(existing, _)| existing == field)
        {
            continue;
        }
        fields.push((field.to_owned(), ty));
    }
    fields
}

fn format_struct(source: &str, name: &str) -> String {
    let rust = looks_like_rust(source);
    let mut fields = fields_from_literal(source, name);
    if fields.is_empty() {
        fields.push(("value".to_owned(), "i64"));
    }
    if rust {
        let body = fields
            .iter()
            .map(|(field, ty)| format!("    pub {field}: {ty},"))
            .collect::<Vec<String>>()
            .join("\n");
        format!("pub struct {name} {{\n{body}\n}}\n\n")
    } else {
        let body = fields
            .iter()
            .map(|(field, ty)| format!("    {field}: {ty}"))
            .collect::<Vec<String>>()
            .join("\n");
        format!("struct {name} {{\n{body}\n}}\n\n")
    }
}

fn prepend_declaration(source: &str, declaration: &str) -> String {
    if source.contains(declaration.trim()) {
        return source.to_owned();
    }
    let mut out = String::with_capacity(source.len().saturating_add(declaration.len()));
    out.push_str(declaration);
    out.push_str(source);
    out
}

pub fn fix_missing_type(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    let name = type_name(&item.message)?;
    if source.contains(&format!("struct {name}")) {
        return None;
    }
    let declaration = format_struct(source, &name);
    Some(prepend_declaration(source, &declaration))
}

fn local_declared(source: &str, name: &str) -> bool {
    source.contains(&format!("fn {name}"))
        || source.contains(&format!("let {name}"))
        || source.contains(&format!("var {name}"))
        || source.contains(&format!("{name}:"))
        || source.contains(&format!("const {name}"))
        || source.contains(&format!("static {name}"))
}

pub fn fix_missing_value(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    let name = value_name(&item.message)?;
    if local_declared(source, &name) {
        return None;
    }
    let declaration = if looks_like_rust(source) {
        format!("const {name}: i64 = 0;\n\n")
    } else {
        format!("var {name}: i64 = 0\n\n")
    };
    Some(prepend_declaration(source, &declaration))
}

fn divisor_text(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let end = usize::try_from(item.end)
        .unwrap_or(start)
        .max(start)
        .min(source.len());
    let snippet = if end > start {
        source.get(start..end)?
    } else {
        source.get(start..)?.lines().next()?
    };
    let (_, right) = snippet.rsplit_once('%')?;
    let divisor = right.trim().trim_end_matches([';', ',']).trim();
    if divisor.is_empty() || divisor.contains('\n') || divisor.contains(';') {
        None
    } else {
        Some(divisor.to_owned())
    }
}

fn line_start_at(source: &str, offset: usize) -> usize {
    source
        .as_bytes()
        .get(..offset.min(source.len()))
        .and_then(|bytes| bytes.iter().rposition(|byte| *byte == b'\n'))
        .map_or(0, |index| index.saturating_add(1))
}

pub fn fix_zero_divisor(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if !item.message.contains("may be zero") {
        return None;
    }
    let divisor = divisor_text(source, item)?;
    let line_start = line_start_at(source, usize::try_from(item.start).unwrap_or(0));
    let before = source
        .get(line_start.saturating_sub(160)..line_start)
        .unwrap_or("");
    if before.contains(&format!("if {divisor} == 0")) {
        return None;
    }
    let line = source.get(line_start..)?;
    let indent_len = line.len().saturating_sub(line.trim_start().len());
    let pad = line.get(..indent_len).unwrap_or("");
    let semi = if looks_like_rust(source) { ";" } else { "" };
    let guard = format!("{pad}if {divisor} == 0 {{\n{pad}    return 0{semi}\n{pad}}}\n");
    let mut out = String::with_capacity(source.len().saturating_add(guard.len()));
    out.push_str(source.get(..line_start)?);
    out.push_str(&guard);
    out.push_str(source.get(line_start..)?);
    Some(out)
}

pub fn contract_structs(signature: &str, source: &str) -> Option<String> {
    if let Some(name) = crate::neuro_agent_signature::struct_name(signature) {
        if source.contains(&format!("struct {name}")) {
            return None;
        }
        let declaration = format!("pub struct {name} {{\n}}\n\n");
        return Some(prepend_declaration(source, &declaration));
    }
    let contract = crate::decoder_guard::parse_contract(signature);
    let ret = contract.return_type.trim();
    let known = [
        "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
        "bool", "char", "str", "String", "usize", "()", "void", "Global", "",
    ];
    if ret.is_empty()
        || known.contains(&ret)
        || ret.starts_with('&')
        || ret.starts_with('[')
        || ret.contains('<')
        || ret.contains(' ')
    {
        return None;
    }
    if source.contains(&format!("struct {ret}")) {
        return None;
    }
    let declaration = format_struct(source, ret);
    Some(prepend_declaration(source, &declaration))
}
