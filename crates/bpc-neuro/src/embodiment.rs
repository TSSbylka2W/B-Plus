use crate::verify_pool::{CodeLanguage, VerifyRequest};

pub const WORLD_FILE: &str = "hypothesis.bplus";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RealityVerdict {
    Accepted,
    Rejected,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RealityFeedback {
    pub verdict: RealityVerdict,
    pub reward_milli: i32,
    pub pain: f32,
    pub syntax_errors: usize,
    pub style_errors: usize,
    pub summary: String,
}

impl RealityFeedback {
    pub const fn accepted(&self) -> bool {
        matches!(self.verdict, RealityVerdict::Accepted)
    }
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

pub fn probe(language: CodeLanguage, file: &str, source: &str) -> RealityFeedback {
    let request = VerifyRequest::new(language, file, source);
    let reward = crate::verify_pool::verify_one(&request);
    let verdict = if reward.passed {
        RealityVerdict::Accepted
    } else {
        RealityVerdict::Rejected
    };
    let first = reward
        .diagnostics
        .first()
        .map_or_else(|| "ok".to_owned(), |item| {
            format!("{}: {}", item.code, clip(&item.message, 120))
        });
    let pain = if reward.passed {
        0.0
    } else {
        let magnitude = i64::from(reward.value_milli.saturating_abs());
        let scaled = f32::from(u16::try_from(magnitude.min(4000) / 4).unwrap_or(1000)) / 100.0;
        scaled.clamp(0.15, 1.0)
    };
    RealityFeedback {
        verdict,
        reward_milli: reward.value_milli,
        pain,
        syntax_errors: reward.syntax_errors,
        style_errors: reward.style_errors,
        summary: first,
    }
}

pub fn probe_bplus(source: &str) -> RealityFeedback {
    probe(CodeLanguage::BPlus, WORLD_FILE, source)
}

pub fn probe_rust(source: &str) -> RealityFeedback {
    probe(CodeLanguage::Rust, "hypothesis.rs", source)
}
