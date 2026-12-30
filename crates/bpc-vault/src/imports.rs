use crate::scanutil::{collapse_ws, mask_line};

const MAX_IMPORT_CHARS: usize = 220;

pub fn extract_imports(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < lines.len() {
        let raw = lines.get(index).map_or("", |line| *line);
        let trimmed = raw.trim();
        let masked = mask_line(raw);
        let code = masked.trim();
        let rust_use = code.starts_with("use ")
            || code.starts_with("pub use ")
            || code.starts_with("pub(crate) use ")
            || code.starts_with("pub(super) use ");
        let bplus_import = trimmed.starts_with("import ");
        if rust_use || bplus_import {
            let mut text = trimmed.to_owned();
            let mut cursor = index;
            while rust_use && !text.ends_with(';') && cursor + 1 < lines.len() && cursor < index + 8
            {
                cursor += 1;
                if let Some(next) = lines.get(cursor) {
                    text.push(' ');
                    text.push_str(next.trim());
                }
            }
            let collapsed = collapse_ws(&text, MAX_IMPORT_CHARS);
            if !collapsed.is_empty() && !out.iter().any(|item| item == &collapsed) {
                out.push(collapsed);
            }
            index = cursor + 1;
            continue;
        }
        index += 1;
    }
    out
}
