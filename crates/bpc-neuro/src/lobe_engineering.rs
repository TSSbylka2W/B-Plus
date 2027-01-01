use crate::brain_model::BrainModel as SpikeBrain;
use crate::code_tokenizer::CodeTokenizer;
use crate::embodiment::{RealityFeedback, probe_bplus, probe_rust};
use crate::lobes::{LobeKind, lobe_control, state_salt};
use crate::neuro_agent_snn::{DecodeRequest, decode_batch};
use crate::senses::unix_millis;
use crate::spiking_attention::SpikingAttention;
use crate::state_tensor::StateTensor;
use crate::trajectory::{load_workspace, save_workspace};
use crate::verify_pool::CodeLanguage;
use bpc_vault::{LifeEpisode, append_episode};
use std::path::Path;

pub const ENGINEERING_ATTEMPTS: usize = 2;

pub fn state_for_root(root: &Path) -> StateTensor {
    load_workspace(root).last_tensor
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineeringOutcome {
    pub accepted: bool,
    pub summary: String,
    pub code: String,
    pub attempts: usize,
    pub language: CodeLanguage,
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub fn detect_language(query: &str) -> CodeLanguage {
    let lower = query.to_ascii_lowercase();
    if lower.contains("pub fn") || lower.contains("rust") {
        CodeLanguage::Rust
    } else {
        CodeLanguage::BPlus
    }
}

fn type_byte(byte: u8) -> bool {
    is_ident_byte(byte) || byte == b':' || byte == b'<'
}

fn signature_tail(query: &str, start: usize, index: usize, bytes: &[u8]) -> String {
    let mut cursor = index;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor = cursor.saturating_add(1);
    }
    if bytes.get(cursor..cursor.saturating_add(2)) != Some(b"->") {
        return query.get(start..index).unwrap_or("").trim().to_owned();
    }
    let mut tail = cursor.saturating_add(2);
    while bytes.get(tail).is_some_and(u8::is_ascii_whitespace) {
        tail = tail.saturating_add(1);
    }
    let type_start = tail;
    while bytes.get(tail).is_some_and(|byte| type_byte(*byte)) {
        tail = tail.saturating_add(1);
    }
    if tail > type_start {
        let prefix = query.get(start..index).unwrap_or("");
        let suffix = query.get(index..tail).unwrap_or("");
        format!("{prefix}{suffix}").trim().to_owned()
    } else {
        query.get(start..index).unwrap_or("").trim().to_owned()
    }
}

pub fn extract_signature(query: &str, language: CodeLanguage) -> String {
    let bytes = query.as_bytes();
    let mut search = 0_usize;
    while let Some(relative) = query.get(search..).and_then(|text| text.find("fn ")) {
        let fn_pos = search.saturating_add(relative);
        let start = if query
            .get(..fn_pos)
            .is_some_and(|text| text.ends_with("pub "))
        {
            fn_pos.saturating_sub(4)
        } else {
            fn_pos
        };
        let mut index = fn_pos.saturating_add(3);
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index = index.saturating_add(1);
        }
        while bytes.get(index).is_some_and(|byte| is_ident_byte(*byte)) {
            index = index.saturating_add(1);
        }
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index = index.saturating_add(1);
        }
        if bytes.get(index) == Some(&b'(') {
            let mut depth = 0_i32;
            let mut end = index;
            while end < bytes.len() {
                match bytes[end] {
                    b'(' => depth = depth.saturating_add(1),
                    b')' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = end.saturating_add(1);
                            break;
                        }
                    }
                    _ => {}
                }
                end = end.saturating_add(1);
            }
            if depth == 0 && end > index {
                return signature_tail(query, start, end, bytes);
            }
        }
        search = fn_pos.saturating_add(3);
    }
    match language {
        CodeLanguage::Rust => "pub fn generated() -> i64".to_owned(),
        CodeLanguage::BPlus => "fn generated() -> i64".to_owned(),
    }
}

fn language_label(language: CodeLanguage) -> &'static str {
    match language {
        CodeLanguage::Rust => "rust",
        CodeLanguage::BPlus => "bplus",
    }
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn verify_code(language: CodeLanguage, code: &str) -> RealityFeedback {
    match language {
        CodeLanguage::Rust => probe_rust(code),
        CodeLanguage::BPlus => probe_bplus(code),
    }
}

fn pick_code(sources: Vec<String>) -> Option<String> {
    let mut best: Option<String> = None;
    for source in sources {
        if source.trim().is_empty() {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|current| source.len() > current.len())
        {
            best = Some(source);
        }
    }
    best.map(|mut code| {
        if !code.ends_with('\n') {
            code.push('\n');
        }
        code
    })
}

fn record_episode(root: &Path, query: &str, outcome: &EngineeringOutcome, summary: &str) {
    let verdict = if outcome.accepted {
        "verified"
    } else {
        "rejected"
    };
    let body = format!(
        "engineering {verdict} query={} code={} reality={}",
        clip(query, 90),
        clip(outcome.code.trim(), 320),
        clip(summary, 90)
    );
    let valence = if outcome.accepted { 0.62 } else { -0.35 };
    let mut episode = LifeEpisode::new(unix_millis(), valence, 0.55, "engineering_lobe", body);
    episode.tags.push("engineering_lobe".to_owned());
    episode.tags.push(verdict.to_owned());
    episode
        .tags
        .push(language_label(outcome.language).to_owned());
    let _ = append_episode(root, &episode);
}

fn record_state_feedback(root: &Path, outcome: &EngineeringOutcome) {
    let mut workspace = load_workspace(root);
    let expected = 600_i32;
    let actual = if outcome.accepted { 900 } else { -600 };
    workspace.record_outcome(expected, actual);
    let _ = save_workspace(root, &workspace);
}

fn run_attempts(
    brain: &SpikeBrain,
    tokenizer: &CodeTokenizer,
    attention: Option<&SpikingAttention>,
    query: &str,
    language: CodeLanguage,
    signature: &str,
    salt: usize,
) -> EngineeringOutcome {
    let mut feedback = String::new();
    let mut last_code = String::new();
    let mut last_summary = "spike lobe produced no code".to_owned();
    let mut attempts = 0_usize;
    for attempt in 0..ENGINEERING_ATTEMPTS {
        attempts = attempt.saturating_add(1);
        let request = DecodeRequest {
            language,
            signature,
            task: query,
            feedback: &feedback,
            vault_context: "",
        };
        let (_, sources) = decode_batch(
            attention,
            brain,
            tokenizer,
            &request,
            8,
            salt.wrapping_add(attempt),
        );
        let Some(code) = pick_code(sources) else {
            break;
        };
        let verdict = verify_code(language, &code);
        last_summary.clone_from(&verdict.summary);
        let accepted = verdict.accepted();
        last_code = code;
        if accepted {
            return EngineeringOutcome {
                accepted: true,
                summary: verdict.summary,
                code: last_code,
                attempts,
                language,
            };
        }
        feedback = format!("исправь: {}", verdict.summary);
    }
    EngineeringOutcome {
        accepted: false,
        summary: last_summary,
        code: last_code,
        attempts,
        language,
    }
}

pub fn run(
    root: &Path,
    query: &str,
    brain: &SpikeBrain,
    state: &StateTensor,
) -> EngineeringOutcome {
    let tokenizer = CodeTokenizer::seeded();
    let language = detect_language(query);
    let signature = extract_signature(query, language);
    let control = lobe_control(state, LobeKind::Engineering);
    let salt = state_salt(&control);
    let attention = SpikingAttention::new().ok();
    let outcome = run_attempts(
        brain,
        &tokenizer,
        attention.as_ref(),
        query,
        language,
        &signature,
        salt,
    );
    record_episode(root, query, &outcome, &outcome.summary);
    record_state_feedback(root, &outcome);
    outcome
}
