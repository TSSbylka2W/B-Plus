use super::*;
pub fn list_files(
    root: &Path,
    prefix: Option<&str>,
    pattern: Option<&str>,
    limit: Option<usize>,
) -> String {
    let max = limit.unwrap_or(80).clamp(1, 200);
    let scope = scope_filter(prefix);
    let mut files = Vec::new();
    walk(root, root, 0, &mut files);
    files.sort();
    let mut body = String::new();
    let mut shown = 0_usize;
    let mut total = 0_usize;
    for rel in files {
        if let Some(prefix) = &scope
            && !rel.starts_with(prefix.as_str())
        {
            continue;
        }
        if !matches_pattern(&rel, pattern) {
            continue;
        }
        total += 1;
        if shown >= max || body.chars().count() >= 8000 {
            continue;
        }
        let lines = fs::read_to_string(root.join(&rel))
            .map_or(0, |text| text.lines().count());
        let _ = writeln!(body, "{rel} [lines={lines}]");
        shown += 1;
    }
    if total == 0 {
        return format!("no files match path={prefix:?} pattern={pattern:?}");
    }
    let header = format!("FILES: {shown} shown of {total} match(es)");
    clip_chars(&format!("{header}\n{body}"), 8400)
}
