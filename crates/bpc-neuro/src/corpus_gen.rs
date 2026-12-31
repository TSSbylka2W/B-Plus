use crate::verify_bplus::verify_bplus;
use crate::{NeuroError, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_GENERATED_BPLUS: usize = 180;
pub const GENERATED_DIR: &str = "corpus/generated";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CorpusGenReport {
    pub requested: usize,
    pub written: usize,
    pub rejected: usize,
    pub dir: String,
    pub first_error: String,
}

pub fn generated_dir(root: &Path) -> PathBuf {
    root.join("corpus").join("generated")
}

fn template(index: usize) -> String {
    let base = 7 + (index % 5);
    let weight = 2 + (index % 4);
    let threshold = 9 + (index % 7);
    let rounds = 4 + (index % 5);
    let bias = 1 + (index % 6);
    let offset = 2 + (index % 5);
    match index % 6 {
        0 => format!(
            "const BASE_{index}: i64 = {base}\n\nfn compute_{index}(first_value: i64, second_value: i64) -> i64 {{\n    let partial: i64 = first_value * {weight} + second_value\n    return partial + BASE_{index}\n}}\n"
        ),
        1 => format!(
            "const THRESHOLD_{index}: i64 = {threshold}\n\nfn classify_{index}(value_0: i64) -> i64 {{\n    return when {{\n        value_0 < 0 => -1,\n        value_0 == 0 => 0,\n        value_0 < THRESHOLD_{index} => 1,\n        _ => 2\n    }}\n}}\n"
        ),
        2 => format!(
            "const ROUNDS_{index}: i64 = {rounds}\n\nfn accumulate_{index}(count_value: i64) -> i64 {{\n    var total: i64 = 0\n    for index in 0..ROUNDS_{index} {{\n        total += index + count_value\n    }}\n    return total\n}}\n"
        ),
        3 => format!(
            "const LENGTH_{index}: i64 = 4\n\nfn sum_array_{index}(values: [4]i64) -> i64 {{\n    var total: i64 = 0\n    for index in 0..4 {{\n        total += values[index]\n    }}\n    return total + LENGTH_{index}\n}}\n"
        ),
        4 => format!(
            "var TOTAL_{index}: i64 = {bias}\n\nfn add_pair_{index}(first_value: i64, second_value: i64) -> i64 {{\n    return first_value + second_value\n}}\n\nfn mix_global_{index}(cap: Global, delta_value: i64) -> i64 {{\n    if cap == cap {{\n        TOTAL_{index} += delta_value\n        return TOTAL_{index}\n    }}\n    return 0\n}}\n\nfn entry_{index}(left_value: i64, right_value: i64) -> i64 {{\n    return add_pair_{index}(first_value: left_value, second_value: right_value)\n}}\n"
        ),
        _ => format!(
            "const OFFSET_{index}: i64 = {offset}\n\nfn pipeline_{index}(values: [4]i64, bias_value: i64) -> i64 {{\n    var total: i64 = bias_value\n    for index in 0..4 {{\n        total += values[index] + OFFSET_{index}\n    }}\n    return when {{\n        total < 0 => -total,\n        _ => total\n    }}\n}}\n"
        ),
    }
}

fn remove_stale(dir: &Path, count: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let name = entry.file_name();
        let Some(text) = name.to_str() else {
            continue;
        };
        if !text.starts_with("gen_")
            || entry.path().extension().and_then(|value| value.to_str()) != Some("bplus")
        {
            continue;
        }
        let digits = text
            .trim_start_matches("gen_")
            .trim_end_matches(".bplus");
        if let Ok(index) = digits.parse::<usize>()
            && index >= count
        {
            let _ = crate::safety_guard::safe_remove_file(&entry.path());
        }
    }
}

pub fn generate_bplus_corpus(dir: &Path, count: usize) -> Result<CorpusGenReport> {
    if count == 0 {
        return Err(NeuroError::Model("corpus count must be positive".to_owned()));
    }
    fs::create_dir_all(dir)
        .map_err(|error| NeuroError::Io(format!("cannot create corpus dir: {error}")))?;
    remove_stale(dir, count);
    let mut report = CorpusGenReport {
        requested: count,
        dir: dir.to_string_lossy().into_owned(),
        ..CorpusGenReport::default()
    };
    for index in 0..count {
        let name = format!("gen_{index:03}.bplus");
        let source = template(index);
        let diagnostics = verify_bplus(&name, &source);
        if diagnostics.is_empty() {
            fs::write(dir.join(&name), source.as_bytes())
                .map_err(|error| NeuroError::Io(format!("cannot write corpus file: {error}")))?;
            report.written = report.written.saturating_add(1);
        } else {
            report.rejected = report.rejected.saturating_add(1);
            if report.first_error.is_empty()
                && let Some(item) = diagnostics.first()
            {
                report.first_error = format!("{name}:{}:{}", item.code, item.message);
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::generate_bplus_corpus;
    use std::fs;

    #[test]
    fn generates_clean_strict_bplus_modules() {
        let dir = std::env::temp_dir().join(format!("bpc-corpus-gen-{}", std::process::id()));
        let report = generate_bplus_corpus(&dir, 12).expect("generate");
        assert_eq!(report.written, 12);
        assert_eq!(report.rejected, 0, "{}", report.first_error);
        let text = fs::read_to_string(dir.join("gen_000.bplus")).expect("read");
        assert!(text.contains("const BASE_0"));
        let _ = fs::remove_dir_all(&dir);
    }
}
