use std::time::{SystemTime, UNIX_EPOCH};

pub use crate::senses_scan::{
    FileWatcher, build_event, compiler_events, console_message, message_events,
};
pub use crate::senses_tempo::{DeveloperTempo, SensoryBus, TempoState};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SensoryKind {
    FileCreated,
    FileModified,
    FileRemoved,
    CompilerError,
    DirectMessage,
    Build,
    Idle,
}

impl SensoryKind {
    pub const fn priority(self) -> u8 {
        match self {
            Self::DirectMessage => 100,
            Self::CompilerError => 85,
            Self::FileRemoved => 70,
            Self::Build => 50,
            Self::FileModified => 30,
            Self::FileCreated => 20,
            Self::Idle => 0,
        }
    }

    pub const fn is_interrupt(self) -> bool {
        matches!(self, Self::DirectMessage)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FileCreated => "file_created",
            Self::FileModified => "file_modified",
            Self::FileRemoved => "file_removed",
            Self::CompilerError => "compiler_error",
            Self::DirectMessage => "direct_message",
            Self::Build => "build",
            Self::Idle => "idle",
        }
    }
}

pub fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

fn resonance_for(kind: SensoryKind) -> f32 {
    match kind {
        SensoryKind::DirectMessage => 2.5,
        SensoryKind::FileModified | SensoryKind::FileCreated => 1.2,
        SensoryKind::CompilerError | SensoryKind::Build => 1.1,
        _ => 0.8,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SensoryEvent {
    pub kind: SensoryKind,
    pub path: String,
    pub detail: String,
    pub priority: u8,
    pub creator_resonance: f32,
    pub timestamp_millis: u64,
}

impl SensoryEvent {
    pub fn new(kind: SensoryKind, path: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::at(kind, path, detail, unix_millis())
    }

    pub fn at(
        kind: SensoryKind,
        path: impl Into<String>,
        detail: impl Into<String>,
        timestamp_millis: u64,
    ) -> Self {
        Self {
            kind,
            path: path.into(),
            detail: detail.into(),
            priority: kind.priority(),
            creator_resonance: resonance_for(kind),
            timestamp_millis,
        }
    }

    #[must_use]
    pub fn with_creator_resonance(mut self, creator_resonance: f32) -> Self {
        self.creator_resonance = creator_resonance.clamp(0.0, 3.0);
        self
    }

    pub const fn is_interrupt(&self) -> bool {
        self.kind.is_interrupt()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConversationMode {
    Engineering,
    Dialogue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumanContext {
    pub score: f32,
    pub mode: ConversationMode,
}

impl HumanContext {
    pub const fn is_dialogue(&self) -> bool {
        matches!(self.mode, ConversationMode::Dialogue)
    }
}

const ENGINEERING_MARKERS: &[&str] = &[
    "fn ",
    "cargo",
    "rustc",
    "compiler",
    ".rs",
    ".bplus",
    "error[",
    "tests/",
    "bpc ",
    "struct ",
    "impl ",
    "compile",
    "компил",
    "крейт",
    "тест",
    "код",
    "баг",
    "ошибк",
];

const HEAVY_MARKERS: &[&str] = &[
    "устал",
    "выгор",
    "тяжело",
    "плохо",
    "поруга",
    "груст",
    "болит",
    "пережив",
    "тревог",
    "страх",
    "tired",
    "sad",
    "burnout",
];

const JOY_MARKERS: &[&str] = &[
    "рад",
    "счаст",
    "получилось",
    "победа",
    "круто",
    "драйв",
    "хорошо",
    "люблю",
    "happy",
    "win",
    "love",
    "great",
];

const FAST_MARKERS: &[&str] = &[
    "срочно",
    "быстро",
    "горим",
    "давай",
    "скорей",
    "now",
    "asap",
];

fn denominator(count: usize) -> f32 {
    let clamped = count.clamp(1, 16);
    let small = u16::try_from(clamped).unwrap_or(1);
    f32::from(small)
}

pub fn detect_human_context(events: &[SensoryEvent], tempo_state: TempoState) -> HumanContext {
    let mut code_events = 0_i32;
    let mut direct = 0_i32;
    let mut engineering_hits = 0_i32;
    let mut personal_hits = 0_i32;
    for event in events {
        match event.kind {
            SensoryKind::FileCreated
            | SensoryKind::FileModified
            | SensoryKind::FileRemoved
            | SensoryKind::CompilerError
            | SensoryKind::Build => code_events = code_events.saturating_add(1),
            SensoryKind::DirectMessage => {
                direct = direct.saturating_add(1);
                let lower = event.detail.to_lowercase();
                if ENGINEERING_MARKERS
                    .iter()
                    .any(|marker| lower.contains(marker))
                {
                    engineering_hits = engineering_hits.saturating_add(1);
                }
                if HEAVY_MARKERS.iter().any(|marker| lower.contains(marker))
                    || JOY_MARKERS.iter().any(|marker| lower.contains(marker))
                {
                    personal_hits = personal_hits.saturating_add(1);
                }
                if event.path == "console" {
                    personal_hits = personal_hits.saturating_add(1);
                }
            }
            SensoryKind::Idle => {}
        }
    }
    let mut score = 0.0_f32;
    if direct > 0 {
        score += 0.35;
    }
    if personal_hits > 0 {
        score += 0.35;
    }
    if code_events == 0 {
        score += 0.25;
    }
    if engineering_hits > 0 {
        score -= 0.45;
    }
    if code_events > 2 {
        score -= 0.15;
    }
    if matches!(
        tempo_state,
        TempoState::IntenseDebug | TempoState::Refactoring
    ) && code_events > 0
    {
        score -= 0.2;
    }
    if matches!(
        tempo_state,
        TempoState::Calm | TempoState::Paused | TempoState::Idle
    ) && code_events == 0
        && direct > 0
    {
        score += 0.15;
    }
    let score = score.clamp(0.0, 1.0);
    let mode = if score >= 0.5 {
        ConversationMode::Dialogue
    } else {
        ConversationMode::Engineering
    };
    HumanContext { score, mode }
}

pub fn affect_from_text(text: &str) -> (f32, f32) {
    let lower = text.to_lowercase();
    let mut valence = 0.0_f32;
    let mut energy = 0.35_f32;
    for marker in HEAVY_MARKERS {
        if lower.contains(marker) {
            valence -= 0.3;
            energy -= 0.1;
        }
    }
    for marker in JOY_MARKERS {
        if lower.contains(marker) {
            valence += 0.3;
            energy += 0.1;
        }
    }
    for marker in FAST_MARKERS {
        if lower.contains(marker) {
            energy += 0.2;
        }
    }
    (valence.clamp(-1.0, 1.0), energy.clamp(0.0, 1.0))
}

pub fn affect_from_events(events: &[SensoryEvent]) -> (f32, f32) {
    let mut valence = 0.0_f32;
    let mut energy = 0.35_f32;
    let mut count = 0_usize;
    for event in events
        .iter()
        .filter(|event| event.kind == SensoryKind::DirectMessage)
    {
        let (text_valence, text_energy) = affect_from_text(&event.detail);
        valence += text_valence;
        energy += text_energy;
        count += 1;
    }
    if count == 0 {
        return (0.0, 0.35);
    }
    let divisor = denominator(count);
    (
        (valence / divisor).clamp(-1.0, 1.0),
        (energy / divisor).clamp(0.0, 1.0),
    )
}
