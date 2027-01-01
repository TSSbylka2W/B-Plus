use crate::verify_pool_types::CodeLanguage;

fn delimiter_ok(source: &str) -> bool {
    crate::decoder_guard::delimiter_balance(source) == Some(0)
}

fn rust_item_start(source: &str) -> bool {
    let trimmed = source.trim_start();
    [
        "pub ",
        "fn ",
        "struct ",
        "impl ",
        "enum ",
        "trait ",
        "mod ",
        "const ",
        "static ",
        "use ",
        "type ",
        "unsafe ",
        "extern ",
        "#[",
        "//",
    ]
    .iter()
    .any(|prefix| trimmed.starts_with(prefix))
}

pub fn trivial_expression(expression: &str) -> bool {
    let collapsed: String = expression
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    if collapsed.is_empty()
        || collapsed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return true;
    }
    matches!(
        collapsed.as_str(),
        "()"
            | "vec![]"
            | "Vec::new()"
            | "String::new()"
            | "Default::default()"
            | "unimplemented!()"
            | "todo!()"
            | "unreachable!()"
    )
}

fn bplus_item_start(source: &str) -> bool {
    let trimmed = source.trim_start();
    [
        "pub ",
        "fn ",
        "pure ",
        "struct ",
        "impl ",
        "enum ",
        "trait ",
        "mod ",
        "const ",
        "static ",
        "var ",
        "let ",
        "use ",
        "import ",
        "type ",
        "view ",
        "unsafe ",
        "extern ",
        "#[",
    ]
    .iter()
    .any(|prefix| trimmed.starts_with(prefix))
}

pub fn candidate_syntax_ok(language: CodeLanguage, source: &str) -> bool {
    if !delimiter_ok(source) {
        return false;
    }
    match language {
        CodeLanguage::Rust => rust_item_start(source),
        CodeLanguage::BPlus => bplus_item_start(source),
    }
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn function_position(source: &str, name: &str) -> Option<usize> {
    let mut offset = 0_usize;
    while let Some(found) = source.get(offset..).and_then(|rest| rest.find("fn ")) {
        let position = offset.saturating_add(found);
        let previous_ok = source
            .get(..position)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|ch| !is_ident_char(ch));
        let tail = source.get(position.saturating_add(3)..)?;
        let length: usize = tail
            .chars()
            .take_while(|ch| is_ident_char(*ch))
            .map(char::len_utf8)
            .sum();
        let candidate = tail.get(..length)?;
        let next = tail.get(length..).and_then(|rest| rest.chars().next());
        if previous_ok
            && candidate == name
            && next.is_none_or(|ch| ch == '(' || ch.is_whitespace())
        {
            return Some(position);
        }
        offset = position.saturating_add(3);
    }
    None
}

pub fn function_open(source: &str, position: usize) -> Option<usize> {
    source
        .get(position..)?
        .find('{')
        .map(|offset| position.saturating_add(offset))
}

pub fn function_body(source: &str, position: usize) -> Option<&str> {
    let open = function_open(source, position)?;
    let mut depth = 0_usize;
    for (offset, ch) in source.get(open..)?.char_indices() {
        if ch == '{' {
            depth = depth.saturating_add(1);
        } else if ch == '}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                let start = open.saturating_add(1);
                let end = open.saturating_add(offset);
                return source.get(start..end);
            }
        }
    }
    None
}
