pub const REWARD_SUCCESS_MILLI: i32 = 1000;
pub const REWARD_SYNTAX_MILLI: i32 = -500;
pub const REWARD_STYLE_MILLI: i32 = -200;
pub const REWARD_FLOOR_MILLI: i32 = -4000;
pub use crate::verify_progress::{
    diagnostic_item, diagnostic_progress, partial_progress_milli,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodeLanguage {
    Rust,
    BPlus,
}

impl CodeLanguage {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "rust" | "rs" => Some(Self::Rust),
            "bplus" | "b-plus" | "b+" => Some(Self::BPlus),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::BPlus => "bplus",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifyRequest {
    pub language: CodeLanguage,
    pub file: String,
    pub source: String,
    pub cargo_check: bool,
}

impl VerifyRequest {
    pub fn new(language: CodeLanguage, file: &str, source: &str) -> Self {
        Self {
            language,
            file: file.to_owned(),
            source: source.to_owned(),
            cargo_check: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifyDiagnostic {
    pub code: String,
    pub message: String,
    pub start: u32,
    pub end: u32,
    pub penalty_milli: i32,
    pub syntax: bool,
    pub progress_milli: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Reward {
    pub value_milli: i32,
    pub prefix_milli: i32,
    pub structure_milli: i32,
    pub progress_milli: i32,
    pub passed: bool,
    pub syntax_errors: usize,
    pub style_errors: usize,
    pub diagnostics: Vec<VerifyDiagnostic>,
}

fn brace_balance(source: &str) -> bool {
    let opens = source.bytes().filter(|byte| *byte == b'{').count();
    let closes = source.bytes().filter(|byte| *byte == b'}').count();
    opens == closes && opens > 0
}

fn param_names(source: &str) -> Vec<String> {
    let Some(fn_pos) = source.find("fn ") else {
        return Vec::new();
    };
    let rest = source.get(fn_pos.saturating_add(3)..).unwrap_or("");
    let Some(open) = rest.find('(') else {
        return Vec::new();
    };
    let Some(close) = rest.get(open..).and_then(|tail| tail.find(')')) else {
        return Vec::new();
    };
    let inside = rest.get(open + 1..open + close).unwrap_or("");
    inside
        .split(',')
        .filter_map(|part| {
            let name = part.split(':').next()?.trim();
            if name.is_empty() || name == "self" {
                None
            } else {
                Some(name.to_owned())
            }
        })
        .collect()
}

fn structural_bonus(source: &str, language: CodeLanguage) -> i32 {
    let mut total = 0_i32;
    if source.lines().count() <= 300 {
        total = total.saturating_add(40);
    }
    if brace_balance(source) {
        total = total.saturating_add(40);
    }
    let _ = language;
    if source.contains("const ") {
        total = total.saturating_add(40);
    }
    let names = param_names(source);
    if !names.is_empty()
        && names
            .iter()
            .all(|name| source.matches(name.as_str()).count() > 1)
    {
        total = total.saturating_add(40);
    }
    if source.trim_end().ends_with('}') {
        total = total.saturating_add(40);
    }
    total.min(200)
}

impl Reward {
    pub fn passed() -> Self {
        Self {
            value_milli: REWARD_SUCCESS_MILLI,
            passed: true,
            ..Self::default()
        }
    }

    pub fn from_diagnostics(diagnostics: Vec<VerifyDiagnostic>) -> Self {
        if diagnostics.is_empty() {
            return Self::passed();
        }
        let mut syntax_errors = 0_usize;
        let mut style_errors = 0_usize;
        let mut total = 0_i32;
        let mut progress = 0_i32;
        for item in &diagnostics {
            if item.syntax {
                syntax_errors = syntax_errors.saturating_add(1);
            } else {
                style_errors = style_errors.saturating_add(1);
            }
            total = total.saturating_add(item.penalty_milli);
            progress = progress.max(item.progress_milli);
        }
        let value = total.saturating_add(progress).clamp(
            REWARD_FLOOR_MILLI,
            REWARD_SUCCESS_MILLI.saturating_sub(1),
        );
        Self {
            value_milli: value,
            progress_milli: progress,
            passed: false,
            syntax_errors,
            style_errors,
            diagnostics,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_dense(mut self, source: &str, language: CodeLanguage) -> Self {
        if self.passed || self.diagnostics.is_empty() {
            return self;
        }
        let first_start = self
            .diagnostics
            .iter()
            .map(|item| usize::try_from(item.start).unwrap_or(0))
            .min()
            .unwrap_or(0)
            .min(source.len());
        let newlines = source
            .as_bytes()
            .iter()
            .take(first_start)
            .filter(|byte| **byte == b'\n')
            .count();
        if newlines < 2 {
            return self;
        }
        let total_lines = source.lines().count().max(1);
        let prefix_milli = i32::try_from(newlines.saturating_mul(1000) / total_lines)
            .unwrap_or(0)
            .clamp(0, 1000);
        let structure = structural_bonus(source, language);
        self.prefix_milli = prefix_milli;
        self.structure_milli = structure;
        let bonus = prefix_milli.saturating_mul(500) / 1000 + structure;
        self.value_milli = self
            .value_milli
            .saturating_add(bonus)
            .clamp(REWARD_FLOOR_MILLI, REWARD_SUCCESS_MILLI.saturating_sub(1));
        self
    }

    pub fn dense_span_rewards(&self, token_spans: &[(u32, u32)]) -> Vec<i32> {
        if token_spans.is_empty() {
            return Vec::new();
        }
        if self.passed {
            let base = 120_i32.saturating_add(
                self.value_milli
                    .saturating_sub(REWARD_SUCCESS_MILLI)
                    .max(0)
                    / 25,
            );
            return vec![base; token_spans.len()];
        }
        let Some(first) = self.diagnostics.iter().min_by_key(|item| item.start) else {
            return vec![0_i32; token_spans.len()];
        };
        let error_start = first.start;
        let error_end = first.end.max(first.start.saturating_add(1));
        let progress_bonus = self.progress_milli / 10;
        let positive = 80_i32
            .saturating_add(self.prefix_milli / 20)
            .saturating_add(progress_bonus)
            .min(400);
        let negative = 300_i32
            .saturating_add(first.penalty_milli.abs() / 2)
            .min(900)
            .saturating_neg();
        token_spans
            .iter()
            .map(|&(start, end)| {
                if end <= error_start {
                    positive
                } else if start < error_end && end > error_start {
                    negative
                } else if start >= error_end {
                    -10_i32
                } else {
                    0_i32
                }
            })
            .collect()
    }

    pub fn span_penalties(&self, token_count: usize) -> Vec<i32> {
        let mut out = vec![0_i32; token_count];
        if token_count == 0 {
            return out;
        }
        for item in &self.diagnostics {
            let start = usize::try_from(item.start).unwrap_or(0);
            let end = usize::try_from(item.end).unwrap_or(start);
            let first = start.min(token_count.saturating_sub(1));
            let last = end.max(first.saturating_add(1)).min(token_count);
            for slot in out.iter_mut().take(last).skip(first) {
                *slot = slot.saturating_add(item.penalty_milli);
            }
        }
        out
    }

    pub fn diagnostic_summary(&self) -> String {
        self.diagnostics
            .iter()
            .map(|item| {
                format!(
                    "{}@{}..{}:{}",
                    item.code, item.start, item.end, item.message
                )
            })
            .collect::<Vec<String>>()
            .join("; ")
    }
}


