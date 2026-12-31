use crate::decoder_guard::{header_text, parse_contract};

fn ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn struct_name(signature: &str) -> Option<String> {
    let header = header_text(signature);
    let mut offset = 0_usize;
    while let Some(found) = header.get(offset..).and_then(|rest| rest.find("struct")) {
        let position = offset.saturating_add(found);
        let before_ok = header
            .get(..position)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|ch| !ident_char(ch));
        let after = position.saturating_add(6);
        let after_ok = header
            .get(after..)
            .and_then(|rest| rest.chars().next())
            .is_none_or(|ch| !ident_char(ch));
        if before_ok && after_ok {
            let rest = header.get(after..)?.trim_start();
            let length: usize = rest
                .chars()
                .take_while(|ch| ident_char(*ch))
                .map(char::len_utf8)
                .sum();
            let name = rest.get(..length)?;
            if !name.is_empty() {
                return Some(name.to_owned());
            }
        }
        offset = after;
    }
    None
}

fn has_struct_declaration(source: &str, name: &str) -> bool {
    let mut offset = 0_usize;
    while let Some(found) = source.get(offset..).and_then(|rest| rest.find("struct")) {
        let position = offset.saturating_add(found);
        let before_ok = source
            .get(..position)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|ch| !ident_char(ch));
        let after = position.saturating_add(6);
        let after_ok = source
            .get(after..)
            .and_then(|rest| rest.chars().next())
            .is_none_or(|ch| !ident_char(ch));
        if before_ok && after_ok {
            let rest = source.get(after..).unwrap_or("").trim_start();
            let length: usize = rest
                .chars()
                .take_while(|ch| ident_char(*ch))
                .map(char::len_utf8)
                .sum();
            if rest.get(..length) == Some(name) {
                return true;
            }
        }
        offset = after;
    }
    false
}

fn find_target_header(source: &str, name: &str) -> Option<(usize, usize)> {
    if name.is_empty() {
        return None;
    }
    let mut offset = 0_usize;
    while let Some(found) = source.get(offset..).and_then(|rest| rest.find("fn ")) {
        let position = offset.saturating_add(found);
        let previous_ok = source
            .get(..position)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|ch| !ident_char(ch));
        let tail = source.get(position.saturating_add(3)..)?;
        let length: usize = tail
            .chars()
            .take_while(|ch| ident_char(*ch))
            .map(char::len_utf8)
            .sum();
        let candidate = tail.get(..length)?;
        if previous_ok && candidate == name {
            let open = source
                .get(position..)?
                .find('{')
                .map(|delta| position.saturating_add(delta))?;
            return Some((position, open));
        }
        offset = position.saturating_add(3);
    }
    None
}

pub fn header_for(signature: &str, rust: bool) -> String {
    let clean = header_text(signature);
    if clean.contains("fn ") {
        if rust && clean.trim_start().starts_with("fn ") {
            format!("pub {clean}")
        } else {
            clean
        }
    } else {
        clean
    }
}

pub fn has_complex_contract(signature: &str) -> bool {
    let header = header_text(signature);
    header.contains("struct ")
        || header.contains("impl ")
        || header.contains("<'")
        || header.contains("&self")
        || header.contains("&mut self")
}

pub fn matches(source: &str, signature: &str) -> bool {
    if let Some(name) = struct_name(signature) {
        return has_struct_declaration(source, &name);
    }
    let expected = parse_contract(signature);
    if expected.name.is_empty() {
        return true;
    }
    let Some((start, open)) = find_target_header(source, &expected.name) else {
        return false;
    };
    let header = source.get(start..open).unwrap_or("");
    let parsed = parse_contract(header);
    if parsed.name != expected.name
        || parsed.return_type.trim() != expected.return_type.trim()
        || parsed.params.len() != expected.params.len()
    {
        return false;
    }
    expected
        .params
        .iter()
        .zip(parsed.params.iter())
        .all(|((_, left_ty), (_, right_ty))| left_ty.trim() == right_ty.trim())
}

pub fn restore(source: &str, signature: &str, rust: bool) -> String {
    if matches(source, signature) || struct_name(signature).is_some() {
        return source.to_owned();
    }
    let contract = parse_contract(signature);
    let Some((start, open)) = find_target_header(source, &contract.name) else {
        return source.to_owned();
    };
    let header = header_for(signature, rust);
    let mut out = String::with_capacity(source.len().saturating_add(header.len()));
    out.push_str(source.get(..start).unwrap_or(""));
    out.push_str(&header);
    out.push_str(source.get(open..).unwrap_or(""));
    out
}

#[cfg(test)]
mod tests {
    use super::{header_for, matches, restore, struct_name};

    #[test]
    fn detects_and_restores_mutated_parameters() {
        let signature = "pub fn merge(intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)>";
        let mutated = "pub fn merge(intervals: Vec<(i64, i64)>, extra: i64) -> Vec<(i64, i64)> {\n    intervals\n}\n";
        assert!(!matches(mutated, signature));
        let fixed = restore(mutated, signature, true);
        assert!(matches(&fixed, signature), "{fixed}");
        assert_eq!(
            header_for("fn step(value: i64) -> i64", true),
            "pub fn step(value: i64) -> i64"
        );
    }

    #[test]
    fn requires_declared_struct_for_struct_signatures() {
        let signature = "pub struct SpscRing";
        assert_eq!(struct_name(signature).as_deref(), Some("SpscRing"));
        let function_only = "pub fn solution(value: i64) -> i64 {\n    value\n}\n";
        assert!(!matches(function_only, signature));
        assert!(!restore(function_only, signature, true).contains("struct SpscRing"));
        let declared = "pub struct SpscRing {\n    head: usize,\n}\n";
        assert!(matches(declared, signature));
        assert!(matches("struct SpscRing;", signature));
        assert!(!matches("pub struct OtherRing;", signature));
    }
}
