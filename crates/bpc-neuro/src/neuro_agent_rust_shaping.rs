use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};

pub struct RustShape {
    pub syntax_clean: bool,
    pub typecheck_clean: bool,
    pub bonus: i32,
}

fn lowercase(message: &str) -> String {
    message.to_ascii_lowercase()
}

fn is_parse_diag(item: &VerifyDiagnostic) -> bool {
    if item.syntax {
        return true;
    }
    if matches!(
        item.code.as_str(),
        "E-RUST" | "E-SYNTAX" | "E-DELIM" | "E-STRING" | "E-COMMENT"
    ) {
        return true;
    }
    let text = lowercase(&item.message);
    [
        "expected `",
        "expected one of",
        "unexpected token",
        "unclosed delimiter",
        "mismatched closing",
        "unterminated",
        "invalid token",
        "unknown start of token",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn is_borrow_code(code: &str) -> bool {
    matches!(
        code,
        "E0373"
            | "E0382"
            | "E0499"
            | "E0502"
            | "E0503"
            | "E0505"
            | "E0506"
            | "E0507"
            | "E0515"
            | "E0596"
            | "E0597"
            | "E0699"
            | "E0716"
            | "E0759"
    )
}

fn is_rustc_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    bytes.len() >= 2 && bytes[0] == b'E' && bytes[1].is_ascii_digit()
}

fn is_infra(item: &VerifyDiagnostic) -> bool {
    (item.code.starts_with("E-ORACLE") && !matches!(item.code.as_str(), "E-ORACLE-TEST"))
        || item.code.starts_with("E-CARGO")
}

pub fn rust_shape(task: &AgentTask, reward: &Reward) -> RustShape {
    if task.language != CodeLanguage::Rust {
        return RustShape {
            syntax_clean: reward.syntax_errors == 0,
            typecheck_clean: false,
            bonus: 0,
        };
    }
    if reward.passed {
        return RustShape {
            syntax_clean: true,
            typecheck_clean: true,
            bonus: 0,
        };
    }
    let parse_bad = reward.syntax_errors > 0 || reward.diagnostics.iter().any(is_parse_diag);
    let borrow_bad = reward
        .diagnostics
        .iter()
        .any(|item| is_borrow_code(&item.code));
    let type_bad = reward.diagnostics.iter().any(|item| {
        !is_parse_diag(item) && !is_borrow_code(&item.code) && is_rustc_code(&item.code)
    });
    let syntax_clean = !parse_bad;
    let typecheck_clean = syntax_clean && !type_bad;
    let borrow_clean = typecheck_clean && !borrow_bad;
    if reward.diagnostics.iter().any(is_infra) {
        return RustShape {
            syntax_clean,
            typecheck_clean,
            bonus: 0,
        };
    }
    let mut bonus = 0_i32;
    if syntax_clean {
        bonus = bonus.saturating_add(60);
    }
    if typecheck_clean {
        bonus = bonus.saturating_add(110);
    }
    if borrow_clean {
        bonus = bonus.saturating_add(70);
    }
    RustShape {
        syntax_clean,
        typecheck_clean,
        bonus,
    }
}

fn signed_number_after(text: &str, marker: &str) -> Option<i64> {
    let pos = text.find(marker)?;
    let rest = text.get(pos.saturating_add(marker.len())..)?;
    let bytes = rest.as_bytes();
    let mut index = 0_usize;
    while index < bytes.len() && index < 16 {
        let byte = bytes[index];
        if byte.is_ascii_digit() || byte == b'-' {
            break;
        }
        index += 1;
    }
    if index >= bytes.len() {
        return None;
    }
    let start = index;
    if bytes[index] == b'-' {
        index += 1;
    }
    let digits = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == digits {
        return None;
    }
    rest.get(start..index)?.parse::<i64>().ok()
}

pub fn closeness_penalty(reward: &Reward) -> i32 {
    if reward.passed {
        return 0;
    }
    let mut best: Option<i64> = None;
    for item in &reward.diagnostics {
        let message = item.message.as_str();
        let (Some(left), Some(right)) = (
            signed_number_after(message, "left:"),
            signed_number_after(message, "right:"),
        ) else {
            continue;
        };
        let gap = left.abs_diff(right);
        let distance = i64::try_from(gap).map_or(1000_i64, |value| value.min(1000));
        best = Some(best.map_or(distance, |current| current.min(distance)));
    }
    best.map_or(0, |distance| -i32::try_from(distance).unwrap_or(1000))
}

fn count_fraction(text: &str, marker: &str) -> Option<(usize, usize)> {
    let pos = text.find(marker)?;
    let rest = text.get(pos.saturating_add(marker.len())..)?;
    let slash = rest.find('/')?;
    let passed: String = rest
        .get(..slash)?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let tail = rest.get(slash.saturating_add(1)..)?;
    let total: String = tail.chars().take_while(char::is_ascii_digit).collect();
    Some((passed.parse().ok()?, total.parse().ok()?))
}

fn passed_tests(reward: &Reward) -> i32 {
    let mut best = 0_usize;
    for item in &reward.diagnostics {
        if let Some((passed, total)) = count_fraction(&item.message, "rust tests failed: ")
            && total > 0
        {
            best = best.max(passed);
        }
    }
    i32::try_from(best.min(16)).unwrap_or(0)
}

pub fn test_stage_bonus(reward: &Reward) -> i32 {
    if reward.passed {
        return 0;
    }
    passed_tests(reward).saturating_mul(30)
}

pub fn source_progress(reward: &Reward) -> i32 {
    if reward.passed {
        return 0;
    }
    let prefix = reward.prefix_milli.clamp(0, 1000) / 5;
    let structure = reward.structure_milli.clamp(0, 200) / 2;
    prefix.saturating_add(structure)
}

fn count_ops(source: &str) -> i32 {
    const MARKERS: [&str; 28] = [
        "if ", "while ", "for ", "return ", "let ", "var ", "match ", "when ", "loop ", "else ",
        "+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "==", "!=", "<", ">", "&&", "||", "(",
        ";",
    ];
    let mut total = 0_usize;
    for marker in MARKERS {
        total = total.saturating_add(source.matches(marker).count());
    }
    i32::try_from(total.min(80)).unwrap_or(80)
}

fn count_words(prefix: &str) -> i32 {
    let total = prefix
        .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .filter(|item| !item.is_empty())
        .count();
    i32::try_from(total.min(80)).unwrap_or(80)
}

pub fn bplus_progress(task: &AgentTask, source: &str, reward: &Reward) -> i32 {
    if task.language != CodeLanguage::BPlus || reward.passed {
        return 0;
    }
    let len = source.len();
    let first = reward
        .diagnostics
        .iter()
        .map(|item| usize::try_from(item.start).unwrap_or(len))
        .min()
        .unwrap_or(len)
        .min(len);
    let prefix = source.get(..first).unwrap_or("");
    let lines_before = i32::try_from(prefix.bytes().filter(|byte| *byte == b'\n').count())
        .unwrap_or(0)
        .min(32);
    let words_before = count_words(prefix);
    let ops = count_ops(source);
    let stage: i32 = if reward.syntax_errors == 0 { 120 } else { 0 };
    let passed = passed_tests(reward).saturating_mul(20);
    let oracle_progress = reward.progress_milli.clamp(0, 1000) / 2;
    let diag_penalty = i32::try_from(reward.diagnostics.len().min(8))
        .unwrap_or(8)
        .saturating_mul(10);
    let lines_bonus = lines_before.saturating_mul(4);
    let words_bonus = words_before.saturating_mul(2);
    let ops_bonus = ops.saturating_mul(2);
    let total: i32 = stage
        .saturating_add(lines_bonus)
        .saturating_add(words_bonus)
        .saturating_add(ops_bonus)
        .saturating_add(passed)
        .saturating_add(oracle_progress)
        .saturating_sub(diag_penalty);
    total.clamp(0, 900)
}

#[cfg(test)]
#[path = "neuro_agent_rust_shaping_tests.rs"]
mod tests;
