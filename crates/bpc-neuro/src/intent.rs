use crate::neuromod::NeuromodulatorState;
use crate::senses::SensoryEvent;
use crate::somatic::{IMPULSE_COUNT, ImpulseKind, SomaticDecision, decision_from_scores};

const HEAVY_MARKERS: &[&str] = &[
    "устал",
    "тяжело",
    "плохо",
    "выгор",
    "груст",
    "болит",
    "тревог",
    "страх",
    "tired",
    "sad",
];

const JOY_MARKERS: &[&str] = &[
    "получилось",
    "победа",
    "ура",
    "круто",
    "рад",
    "счаст",
    "люблю",
    "супер",
    "great",
    "win",
];

const GREETING_MARKERS: &[&str] = &[
    "привет",
    "здравствуй",
    "доброе утро",
    "добрый день",
    "добрый вечер",
    "доброй ночи",
    "hello",
    "hi",
];

const FAREWELL_MARKERS: &[&str] = &[
    "пока",
    "до свидания",
    "до встречи",
    "прощай",
    "увидимся",
    "спокойной ночи",
    "bye",
];

const GRATITUDE_MARKERS: &[&str] = &["спасибо", "благодар", "благодарю", "спс", "thanks"];

const PERSONAL_MARKERS: &[&str] = &[
    "кто ты",
    "ты кто",
    "что делаешь",
    "что ты делаешь",
    "чем занимаешься",
    "как дела",
    "как настроение",
    "как жизнь",
    "как тебя зовут",
    "расскажи о себе",
    "что нового",
];

const ENGINEERING_MARKERS: &[&str] = &[
    "fn ",
    "cargo",
    "rustc",
    "compiler",
    "error",
    "ошибк",
    "компил",
    "крейт",
    "тест",
    "код",
    "баг",
    ".rs",
    ".bplus",
    "bpc ",
];

const ANGER_MARKERS: &[&str] = &[
    "бесит",
    "злюсь",
    "надоел",
    "тупит",
    "сломал",
    "не работает",
    "падает",
    "fails",
    "broken",
    "ненавиж",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntentKind {
    Greeting,
    Farewell,
    Gratitude,
    Personal,
    Heavy,
    Joy,
    AngryAtBug,
    EngineeringRequest,
    Question,
    Neutral,
}

impl IntentKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Greeting => "greeting",
            Self::Farewell => "farewell",
            Self::Gratitude => "gratitude",
            Self::Personal => "personal",
            Self::Heavy => "heavy",
            Self::Joy => "joy",
            Self::AngryAtBug => "angry_at_bug",
            Self::EngineeringRequest => "engineering_request",
            Self::Question => "question",
            Self::Neutral => "neutral",
        }
    }

    pub const fn speech_need(self) -> &'static str {
        match self {
            Self::Greeting => "connect",
            Self::Farewell => "say_goodbye",
            Self::Gratitude => "acknowledge_thanks",
            Self::Personal => "share_self",
            Self::Heavy => "stay_close",
            Self::Joy => "share_joy",
            Self::AngryAtBug => "give_fix_without_comfort",
            Self::EngineeringRequest => "solve",
            Self::Question => "answer",
            Self::Neutral => "listen",
        }
    }

    pub const fn is_everyday(self) -> bool {
        matches!(
            self,
            Self::Greeting | Self::Neutral | Self::Farewell | Self::Gratitude | Self::Personal
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntentPrediction {
    pub kind: IntentKind,
    pub confidence: f32,
    pub about_task: bool,
    pub needs_comfort: bool,
    pub next_step: &'static str,
    pub forecast: [&'static str; 3],
}

fn intent_forecast(kind: IntentKind) -> [&'static str; 3] {
    match kind {
        IntentKind::Greeting => ["connect", "check_mood", "offer_presence"],
        IntentKind::Farewell => ["say_goodbye", "keep_warmth", "leave_door_open"],
        IntentKind::Gratitude => ["acknowledge_thanks", "share_gladness", "stay_close"],
        IntentKind::Personal => ["share_self", "stay_grounded", "ask_back"],
        IntentKind::Heavy => ["stay_close", "hold_feeling", "ask_one_gentle_question"],
        IntentKind::Joy => ["share_joy", "name_effort", "celebrate_result"],
        IntentKind::AngryAtBug => ["give_fix_without_comfort", "name_fact", "verify_next_step"],
        IntentKind::EngineeringRequest => ["solve", "show_fact", "verify_result"],
        IntentKind::Question => ["answer", "give_reason", "check_understanding"],
        IntentKind::Neutral => ["listen", "reflect_signal", "follow_attention"],
    }
}

fn hits(lower: &str, markers: &[&str]) -> usize {
    markers
        .iter()
        .filter(|marker| lower.contains(*marker))
        .count()
}

fn word_hits(lower: &str, markers: &[&str]) -> usize {
    let words: Vec<&str> = lower
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    markers
        .iter()
        .filter(|marker| {
            if marker.contains(' ') {
                lower.contains(*marker)
            } else {
                words.contains(marker)
            }
        })
        .count()
}

fn score_of(count: usize, base: f32) -> f32 {
    let clamped = u16::try_from(count.min(8)).unwrap_or(0);
    f32::from(clamped).mul_add(0.18, base)
}

fn event_text(events: &[SensoryEvent]) -> String {
    let mut text = String::new();
    for event in events.iter().filter(|event| event.is_interrupt()) {
        text.push_str(&event.detail);
        text.push(' ');
    }
    text
}

pub fn predict_intent(
    query: &str,
    events: &[SensoryEvent],
    neuromod: &NeuromodulatorState,
) -> IntentPrediction {
    let mut combined = query.to_lowercase();
    combined.push(' ');
    combined.push_str(&event_text(events).to_lowercase());
    let heavy = hits(&combined, HEAVY_MARKERS);
    let joy = hits(&combined, JOY_MARKERS);
    let greeting = word_hits(&combined, GREETING_MARKERS);
    let farewell = word_hits(&combined, FAREWELL_MARKERS);
    let gratitude = word_hits(&combined, GRATITUDE_MARKERS);
    let personal = word_hits(&combined, PERSONAL_MARKERS);
    let engineering = hits(&combined, ENGINEERING_MARKERS);
    let anger = hits(&combined, ANGER_MARKERS);
    let question = usize::from(combined.contains('?'));
    let scores = [
        (IntentKind::Greeting, score_of(greeting, 0.0)),
        (IntentKind::Farewell, score_of(farewell, 0.02)),
        (IntentKind::Gratitude, score_of(gratitude, 0.02)),
        (IntentKind::Personal, score_of(personal, 0.02)),
        (IntentKind::Heavy, score_of(heavy, 0.0)),
        (IntentKind::Joy, score_of(joy, 0.0)),
        (
            IntentKind::AngryAtBug,
            neuromod
                .effort_charge()
                .mul_add(0.45, score_of(anger + engineering, 0.0))
                + if anger > 0 { 0.2 } else { 0.0 },
        ),
        (
            IntentKind::EngineeringRequest,
            f32::from(u16::try_from(neuromod.frustration.min(8)).unwrap_or(8))
                .mul_add(0.01, score_of(engineering, 0.05)),
        ),
        (IntentKind::Question, score_of(question, 0.0)),
    ];
    let (kind, score) =
        scores
            .iter()
            .copied()
            .fold((IntentKind::Neutral, 0.0_f32), |best, candidate| {
                if candidate.1 > best.1 {
                    candidate
                } else {
                    best
                }
            });
    let confidence = (score / (1.0 + score)).clamp(0.0, 1.0);
    let about_task = engineering > 0;
    let needs_comfort = kind == IntentKind::Heavy && engineering == 0;
    IntentPrediction {
        kind,
        confidence,
        about_task,
        needs_comfort,
        next_step: kind.speech_need(),
        forecast: intent_forecast(kind),
    }
}

fn boost_for(kind: IntentKind) -> Option<(usize, f32)> {
    match kind {
        IntentKind::AngryAtBug => Some((ImpulseKind::FocusedFix.index(), 0.25)),
        IntentKind::EngineeringRequest => Some((ImpulseKind::FocusedFix.index(), 0.12)),
        IntentKind::Heavy => Some((ImpulseKind::GentleSupport.index(), 0.20)),
        IntentKind::Joy => Some((ImpulseKind::Celebrate.index(), 0.22)),
        IntentKind::Question => Some((ImpulseKind::DirectTruth.index(), 0.12)),
        IntentKind::Greeting
        | IntentKind::Farewell
        | IntentKind::Gratitude
        | IntentKind::Personal
        | IntentKind::Neutral => None,
    }
}

pub fn refine_somatic(mut decision: SomaticDecision, intent: IntentPrediction) -> SomaticDecision {
    if let Some((index, boost)) = boost_for(intent.kind)
        && let Some(slot) = decision.scores.get_mut(index)
    {
        *slot = (*slot + boost).clamp(0.0, 1.0);
    }
    if intent.kind == IntentKind::AngryAtBug && intent.about_task {
        let focused = ImpulseKind::FocusedFix.index();
        for (index, slot) in decision.scores.iter_mut().enumerate() {
            if index == focused {
                *slot = (*slot + 0.45).clamp(0.0, 1.0);
            } else {
                *slot = (*slot * 0.4).clamp(0.0, 1.0);
            }
        }
    }
    let mut scores = [0.0_f32; IMPULSE_COUNT];
    for (slot, value) in scores.iter_mut().zip(decision.scores.iter()) {
        *slot = *value;
    }
    decision_from_scores(scores, decision.threat, decision.reward, decision.safety)
}
