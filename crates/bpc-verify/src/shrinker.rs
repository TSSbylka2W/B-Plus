pub fn line_count(source: &str) -> usize {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
}

fn split_lines(source: &str) -> Vec<String> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.trim_end().to_owned())
        .collect()
}

fn join_lines(lines: &[String]) -> String {
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

fn shrink_lines<F>(mut current: String, still_fails: &mut F) -> String
where
    F: FnMut(&str) -> bool,
{
    let mut granularity = 2_usize;
    loop {
        let lines = split_lines(&current);
        let total = lines.len();
        if total < 2 || granularity > total {
            break;
        }
        let chunk = total.div_ceil(granularity);
        let mut reduced = false;
        let mut start = 0_usize;
        while start < total {
            let end = (start + chunk).min(total);
            let mut kept = Vec::with_capacity(total - (end - start));
            kept.extend_from_slice(&lines[..start]);
            kept.extend_from_slice(&lines[end..]);
            let candidate = join_lines(&kept);
            if !candidate.trim().is_empty() && still_fails(&candidate) {
                current = candidate;
                reduced = true;
                break;
            }
            start = end;
        }
        if reduced {
            granularity = 2;
        } else if granularity >= total {
            break;
        } else {
            granularity = (granularity * 2).min(total);
        }
    }
    current
}

fn merge_once<F>(current: &str, still_fails: &mut F) -> Option<String>
where
    F: FnMut(&str) -> bool,
{
    let lines = split_lines(current);
    if lines.len() < 2 {
        return None;
    }
    for index in 0..lines.len() - 1 {
        let mut merged = Vec::with_capacity(lines.len() - 1);
        merged.extend_from_slice(&lines[..index]);
        let joined = format!("{} {}", lines[index].trim(), lines[index + 1].trim());
        merged.push(joined);
        merged.extend_from_slice(&lines[index + 2..]);
        let candidate = join_lines(&merged);
        if still_fails(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn shrink<F>(source: &str, max_lines: usize, mut still_fails: F) -> String
where
    F: FnMut(&str) -> bool,
{
    let mut current = join_lines(&split_lines(source));
    current = shrink_lines(current, &mut still_fails);
    while line_count(&current) > max_lines {
        let Some(merged) = merge_once(&current, &mut still_fails) else {
            break;
        };
        current = merged;
    }
    current
}
