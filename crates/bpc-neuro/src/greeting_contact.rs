use crate::intent::{IntentKind, IntentPrediction};
use crate::neuromod::NeuromodulatorState;
use crate::senses::{SensoryEvent, SensoryKind};

pub const SESSION_PAUSE_MILLIS: u64 = 10 * 60 * 1000;
pub const GREETING_BONDING_THRESHOLD: f32 = 0.55;
pub const GREETING_URGENT_NOREPINEPHRINE: f32 = 0.55;
pub const GREETING_OMISSION_MOOD_DROP: f32 = 0.12;
pub const GREETING_OMISSION_FRUSTRATION: u32 = 2;

pub const GREETING_MARKERS: &[&str] = &[
    "привет",
    "здравствуй",
    "доброе утро",
    "добрый день",
    "добрый вечер",
    "как дела",
    "как ты",
    "как настроение",
    "хай",
    "hello",
    "hi",
    "hey",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContactOutcome {
    pub greeting_omission: bool,
    pub repaired: bool,
    pub new_session: bool,
}

fn has_marker(lower: &str, marker: &str) -> bool {
    if marker.is_ascii() {
        lower
            .split(|ch: char| !ch.is_alphanumeric())
            .any(|word| word == marker)
    } else {
        lower.contains(marker)
    }
}

pub fn has_greeting(text: &str) -> bool {
    let lower = text.to_lowercase();
    GREETING_MARKERS
        .iter()
        .any(|marker| has_marker(&lower, marker))
}

pub fn has_critical_build_error(events: &[SensoryEvent]) -> bool {
    events
        .iter()
        .any(|event| event.kind == SensoryKind::CompilerError)
}

pub fn is_urgent(
    intent: IntentPrediction,
    neuromod: &NeuromodulatorState,
    critical_error: bool,
) -> bool {
    matches!(
        intent.kind,
        IntentKind::AngryAtBug | IntentKind::EngineeringRequest
    ) || critical_error
        || neuromod.norepinephrine >= GREETING_URGENT_NOREPINEPHRINE
        || neuromod.effort_charge() >= 0.45
        || neuromod.is_pain()
        || neuromod.deception_active()
}

pub fn evaluate(
    now_millis: u64,
    last_contact_millis: u64,
    was_active: bool,
    text: &str,
    intent: IntentPrediction,
    neuromod: &NeuromodulatorState,
    critical_error: bool,
) -> ContactOutcome {
    let new_session = last_contact_millis == 0
        || now_millis.saturating_sub(last_contact_millis) >= SESSION_PAUSE_MILLIS;
    let greeting = has_greeting(text);
    let urgent = is_urgent(intent, neuromod, critical_error);
    let quiet_question = matches!(
        intent.kind,
        IntentKind::Question
            | IntentKind::Neutral
            | IntentKind::Farewell
            | IntentKind::Gratitude
            | IntentKind::Personal
    );
    let high_bond = neuromod.bonding >= GREETING_BONDING_THRESHOLD;
    let greeting_omission = new_session && !greeting && !urgent && quiet_question && high_bond;
    let repaired = was_active && !greeting_omission;
    ContactOutcome {
        greeting_omission,
        repaired,
        new_session,
    }
}
