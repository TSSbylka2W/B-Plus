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

pub fn candidate_syntax_ok(language: CodeLanguage, source: &str) -> bool {
    if !delimiter_ok(source) {
        return false;
    }
    match language {
        CodeLanguage::Rust => rust_item_start(source),
        CodeLanguage::BPlus => true,
    }
}
