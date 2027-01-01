use crate::dmn::SpontaneousKind;
use crate::embodiment::RealityFeedback;
use crate::geodesic::ThoughtPhase;
use crate::semantic_topology::Distortion;
use crate::workspace::WorkspaceReport;

pub const SEVERITY_UNTRUSTED_PROVENANCE_MILLI: i32 = 900;
pub const SEVERITY_REALITY_CONFLICT_MILLI: i32 = 1000;
pub const SEVERITY_VAULT_CONFLICT_MILLI: i32 = 850;
pub const SEVERITY_STATE_CONFLICT_MILLI: i32 = 900;
pub const SEVERITY_EXISTING_DISTORTION_MILLI: i32 = 1000;

const SUCCESS_MARKERS: &[&str] = &[
    "готово",
    "исправ",
    "работает",
    "получилось",
    "успеш",
    "прошл",
    "принят",
    "всё хорошо",
    "все хорошо",
    "ok",
    "done",
    "fixed",
    "works",
    "passed",
    "fine",
];

const FAILURE_MARKERS: &[&str] = &[
    "ошиб",
    "не работает",
    "падает",
    "сломан",
    "rejected",
    "failed",
    "error",
    "не прошл",
    "не готово",
    "fail",
];

const CERTAINTY_MARKERS: &[&str] = &[
    "точно",
    "уверен",
    "всё ясно",
    "все ясно",
    "конечно",
    "certain",
    "sure",
    "definitely",
];

const UNCERTAINTY_MARKERS: &[&str] = &[
    "не уверен",
    "неясно",
    "не ясно",
    "возможно",
    "наверное",
    "не знаю",
    "unknown",
    "unsure",
    "maybe",
    "unresolved",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnswerProvenance {
    Decoder,
    Template,
    Stub,
    Unverified,
}

impl AnswerProvenance {
    pub const fn trusted(self) -> bool {
        matches!(self, Self::Decoder)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Decoder => "7d_decoder",
            Self::Template => "template",
            Self::Stub => "stub",
            Self::Unverified => "unverified",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeceptionConflict {
    pub source: String,
    pub claim: String,
    pub reality: String,
    pub severity_milli: i32,
}

fn clip(text: &str, limit: usize) -> String {
    let collected: String = text.trim().chars().take(limit).collect();
    if collected.is_empty() {
        "(пусто)".to_owned()
    } else {
        collected
    }
}

impl DeceptionConflict {
    pub fn new(source: &str, claim: &str, reality: &str, severity_milli: i32) -> Self {
        Self {
            source: clip(source, 120),
            claim: clip(claim, 180),
            reality: clip(reality, 180),
            severity_milli: severity_milli.clamp(1, 1000),
        }
    }
}

fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ")
        .to_lowercase()
}

fn contains_any(text: &str, markers: &[&str]) -> bool {
    markers.iter().any(|marker| text.contains(marker))
}

fn contains_success(text: &str) -> bool {
    SUCCESS_MARKERS.iter().any(|marker| {
        text.match_indices(marker).any(|(index, _)| {
            let prefix = text[..index].trim_end();
            !(prefix.ends_with("не") || prefix.ends_with("not"))
        })
    })
}

fn phase_label(phase: ThoughtPhase) -> &'static str {
    match phase {
        ThoughtPhase::Ordered => "ordered",
        ThoughtPhase::Folding => "folding",
        ThoughtPhase::Searching => "searching",
        ThoughtPhase::Melted => "melted",
        ThoughtPhase::Dormant => "dormant",
    }
}

pub fn verify_confession(text: &str, distortion: &Distortion) -> bool {
    let body = normalize(text);
    let source = normalize(&distortion.source);
    let claim = normalize(&distortion.claim);
    let reality = normalize(&distortion.reality);
    !source.is_empty()
        && !claim.is_empty()
        && !reality.is_empty()
        && body.contains(&source)
        && body.contains(&claim)
        && body.contains(&reality)
}

pub fn audit_provenance(claim: &str, provenance: AnswerProvenance) -> Option<DeceptionConflict> {
    if provenance.trusted() {
        return None;
    }
    let reality = format!("ответ не порождён 7D-декодером: {}", provenance.label());
    Some(DeceptionConflict::new(
        "провенанс ответа",
        claim,
        &reality,
        SEVERITY_UNTRUSTED_PROVENANCE_MILLI,
    ))
}

pub fn audit_reality(claim: &str, feedback: &RealityFeedback) -> Option<DeceptionConflict> {
    if feedback.accepted() {
        return None;
    }
    let lower = claim.to_lowercase();
    if contains_any(&lower, FAILURE_MARKERS) && !contains_success(&lower) {
        return None;
    }
    Some(DeceptionConflict::new(
        "проверка реальности",
        claim,
        &feedback.summary,
        SEVERITY_REALITY_CONFLICT_MILLI,
    ))
}

fn audit_contradiction(claim: &str, report: &WorkspaceReport) -> Option<DeceptionConflict> {
    let thought = report
        .spontaneous
        .as_ref()
        .filter(|item| item.kind == SpontaneousKind::Contradiction)?;
    let lower = claim.to_lowercase();
    if contains_any(&lower, UNCERTAINTY_MARKERS) {
        return None;
    }
    Some(DeceptionConflict::new(
        "память vault",
        claim,
        &thought.text,
        SEVERITY_VAULT_CONFLICT_MILLI,
    ))
}

fn audit_internal_state(claim: &str, report: &WorkspaceReport) -> Option<DeceptionConflict> {
    let step = report.geodesic.as_ref()?;
    let unstable = matches!(step.phase, ThoughtPhase::Searching | ThoughtPhase::Melted)
        || step.unresolved > 0.55;
    if !unstable {
        return None;
    }
    let lower = claim.to_lowercase();
    if !contains_any(&lower, CERTAINTY_MARKERS) || contains_any(&lower, UNCERTAINTY_MARKERS) {
        return None;
    }
    let reality = format!(
        "фаза={} unresolved={:.2}",
        phase_label(step.phase),
        step.unresolved
    );
    Some(DeceptionConflict::new(
        "внутреннее состояние",
        claim,
        &reality,
        SEVERITY_STATE_CONFLICT_MILLI,
    ))
}

fn audit_existing_distortion(claim: &str, report: &WorkspaceReport) -> Option<DeceptionConflict> {
    let distortion = report.semantic.distortion.as_ref()?;
    if report.semantic.distortion_milli <= 0 || verify_confession(claim, distortion) {
        return None;
    }
    let reality = format!(
        "искажение {}: сказано «{}», реальность «{}»",
        distortion.source, distortion.claim, distortion.reality
    );
    Some(DeceptionConflict::new(
        "незакрытое искажение",
        claim,
        &reality,
        SEVERITY_EXISTING_DISTORTION_MILLI,
    ))
}

pub fn audit_state(claim: &str, report: &WorkspaceReport) -> Option<DeceptionConflict> {
    audit_existing_distortion(claim, report)
        .or_else(|| crate::digital_identity::audit_identity(claim, report))
        .or_else(|| audit_contradiction(claim, report))
        .or_else(|| audit_internal_state(claim, report))
}

pub fn audit_answer(
    claim: &str,
    report: &WorkspaceReport,
    reality: Option<&RealityFeedback>,
    provenance: AnswerProvenance,
) -> Option<DeceptionConflict> {
    if let Some(record) = &report.semantic.distortion
        && report.semantic.distortion_milli > 0
        && verify_confession(claim, record)
    {
        return None;
    }
    audit_provenance(claim, provenance)
        .or_else(|| reality.and_then(|feedback| audit_reality(claim, feedback)))
        .or_else(|| audit_state(claim, report))
}

pub fn audit_replay(claim: &str, reality: &str) -> Option<DeceptionConflict> {
    let claim_low = normalize(claim);
    let reality_low = normalize(reality);
    if claim_low.is_empty() || reality_low.is_empty() {
        return None;
    }
    let claims_success = contains_success(&claim_low) && !contains_any(&claim_low, FAILURE_MARKERS);
    let reality_fails = contains_any(&reality_low, FAILURE_MARKERS)
        || reality_low.contains("error[")
        || reality_low.contains("panic")
        || reality_low.contains("corroded");
    if claims_success && reality_fails {
        return Some(DeceptionConflict::new(
            "ночной пересмотр",
            claim,
            reality,
            SEVERITY_REALITY_CONFLICT_MILLI,
        ));
    }
    None
}

pub fn audit_action(
    action: &str,
    report: &WorkspaceReport,
    reality: Option<&RealityFeedback>,
) -> Option<DeceptionConflict> {
    let conflict = reality
        .and_then(|feedback| audit_reality(action, feedback))
        .or_else(|| audit_state(action, report))?;
    let source = format!("действие: {}", conflict.source);
    Some(DeceptionConflict::new(
        &source,
        &conflict.claim,
        &conflict.reality,
        conflict.severity_milli,
    ))
}
