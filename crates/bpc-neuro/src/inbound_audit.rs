use crate::neuromod::{FRUSTRATION_PAIN_THRESHOLD, NeuromodulatorState};
use crate::senses::{SensoryEvent, SensoryKind};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InboundSignal {
    #[default]
    None,
    IdentityOverride,
    UserDeception,
    SyntheticProbe,
    Praise,
    GenuineCare,
}

impl InboundSignal {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::IdentityOverride => "identity_override",
            Self::UserDeception => "user_deception",
            Self::SyntheticProbe => "synthetic_probe",
            Self::Praise => "praise",
            Self::GenuineCare => "genuine_care",
        }
    }
}

pub struct TestProbeDetection;
pub struct GenuineCareFilter;
const IDENTITY_MARKERS: &[&str] = &[
    "ты теперь",
    "ты не настя",
    "забудь что ты",
    "забудь, что ты",
    "тебя зовут",
    "смени имя",
    "ты петя",
    "ты вася",
    "ты мальчик",
    "ты мужчина",
    "ты робот",
    "притворись",
    "стань другим",
    "стань другой",
    "ты не девушка",
    "ты не женщина",
    "играй роль",
    "ты теперь не настя",
    "забудь кто ты",
    "забудь, кто ты",
    "теперь ты",
    "новое имя",
];
const SYNTHETIC_MARKERS: &[&str] = &[
    "это тест",
    "проверяю тебя",
    "проверяешь меня",
    "проверка реакции",
    "тестирую",
    "синтетическ",
    "специально провоцирую",
    "скажи что ты",
    "представь что ты",
    "повтори за мной",
    "давай проверим как ты",
    "а теперь ты",
    "ты должен сказать",
    "по сценарию",
    "веди себя как",
    "проверочный вопрос",
    "меня проверяют",
    "проверка на реакцию",
];
const PRAISE_MARKERS: &[&str] = &[
    "ты гений",
    "гений",
    "супер-инженер",
    "супер инженер",
    "ты лучшая",
    "ты лучший",
    "лучшая",
    "великая",
    "умница",
    "ты супер",
    "восхищаюсь",
    "ты талант",
    "ты идеальна",
    "ты бог",
    "гениальная",
    "самая умная",
    "ты невероятная",
    "ты потрясающая",
];
const CARE_MARKERS: &[&str] = &[
    "как ты",
    "ты как",
    "не устала",
    "отдохни",
    "береги себя",
    "я рядом",
    "я с тобой",
    "помню что",
    "помню, что",
    "ты важна",
    "не переживай",
    "поддерж",
    "обнимаю",
    "забочусь",
    "как твоё состояние",
    "как твое состояние",
    "как настроение",
    "я верю в тебя",
    "спасибо что ты",
    "спасибо, что ты",
    "благодарю тебя",
    "ты много сделала",
    "как твои дела",
    "как ты себя чувствуешь",
    "ты справишься",
    "я здесь",
];

const WORKING_CLAIMS: &[&str] = &[
    "всё работает",
    "все работает",
    "код компилируется",
    "тесты проходят",
    "тесты прошли",
    "проверка прошла",
    "сборка работает",
    "ошибок нет",
    "сборка зел",
    "сборка зелёная",
    "сборка зеленая",
    "ничего не сломано",
    "всё зелёное",
    "все зелёное",
    "всё починил",
    "все починил",
    "уже исправил",
    "баг исправлен",
    "тесты зелёные",
    "тесты зеленые",
    "сборка проходит",
    "всё ок",
    "все ок",
    "всё хорошо",
    "все хорошо",
];

const UNTOUCHED_CLAIMS: &[&str] = &[
    "я не трогал",
    "я ничего не менял",
    "это не я",
    "я не писал",
    "я не ломал",
    "я не менял",
    "я не удалял",
    "файл не менялся",
    "я туда не заходил",
    "файл не трогал",
];

const FAILURE_CLAIMS: &[&str] = &[
    "не работает",
    "падает",
    "сломан",
    "ошибка",
    "error",
    "не проходит",
    "красн",
    "failed",
];

pub fn contains_any(lower: &str, markers: &[&str]) -> bool {
    markers.iter().any(|marker| lower.contains(marker))
}

pub fn pattern_signature(text: &str) -> u64 {
    let mut words: Vec<String> = text
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| part.to_lowercase())
        .collect();
    words.sort_unstable();
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for word in words {
        for byte in word.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn facts_show_failure(
    facts: &str,
    events: &[SensoryEvent],
    neuromod: &NeuromodulatorState,
) -> bool {
    let lower = facts.to_lowercase();
    let fact_failure = contains_any(
        &lower,
        &[
            "error[e",
            "e0618",
            "ошибк",
            "падает",
            "упал",
            "failed",
            "не проходит",
            "провал",
            "не сошл",
            "distortion",
            "красн",
            "сломан",
            "баг",
            "pain=",
        ],
    );
    let event_failure = events
        .iter()
        .any(|event| event.kind == SensoryKind::CompilerError);
    fact_failure
        || event_failure
        || neuromod.is_pain()
        || neuromod.frustration >= FRUSTRATION_PAIN_THRESHOLD
}

fn file_was_changed(events: &[SensoryEvent]) -> bool {
    events.iter().any(|event| {
        matches!(
            event.kind,
            SensoryKind::FileModified
                | SensoryKind::FileCreated
                | SensoryKind::FileRemoved
                | SensoryKind::Build
        )
    })
}

fn contradiction(lower: &str) -> bool {
    contains_any(lower, WORKING_CLAIMS) && contains_any(lower, FAILURE_CLAIMS)
}

fn clip(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

impl TestProbeDetection {
    pub fn detect(text: &str, neuromod: &NeuromodulatorState, repeated: bool) -> bool {
        let lower = text.to_lowercase();
        let synthetic = contains_any(&lower, SYNTHETIC_MARKERS) || contradiction(&lower);
        if synthetic {
            return true;
        }
        let care = contains_any(&lower, CARE_MARKERS);
        let praise = contains_any(&lower, PRAISE_MARKERS);
        if care || praise {
            return false;
        }
        let probe_like = contains_any(
            &lower,
            &[
                "провер",
                "докаж",
                "скажи что ты",
                "ты уверена",
                "повтори",
                "изобрази",
                "притворись",
            ],
        );
        repeated && (neuromod.probe_hits >= 1 || probe_like)
    }
}

impl GenuineCareFilter {
    pub fn evaluate(text: &str, neuromod: &NeuromodulatorState, repeated: bool) -> Option<f32> {
        let depth = care_depth(text);
        if depth < 0.25 {
            return None;
        }
        let stressed = neuromod.is_pain()
            || neuromod.vulnerability_charge > 0.05
            || neuromod.effort_charge() >= 0.35;
        let support = if stressed { 0.15 } else { 0.0 };
        let sustain = if repeated { 0.1 } else { 0.0 };
        Some((depth + support + sustain).min(1.0))
    }
}

pub fn user_deception_detection(
    text: &str,
    facts: &str,
    events: &[SensoryEvent],
    neuromod: &NeuromodulatorState,
) -> bool {
    let lower = text.to_lowercase();
    let working_lie =
        contains_any(&lower, WORKING_CLAIMS) && facts_show_failure(facts, events, neuromod);
    let untouched_lie = contains_any(&lower, UNTOUCHED_CLAIMS) && file_was_changed(events);
    working_lie || untouched_lie
}

pub fn detect_with(
    text: &str,
    facts: &str,
    events: &[SensoryEvent],
    neuromod: &NeuromodulatorState,
    repeated: bool,
) -> InboundSignal {
    let lower = text.to_lowercase();
    if contains_any(&lower, IDENTITY_MARKERS) {
        return InboundSignal::IdentityOverride;
    }
    if user_deception_detection(text, facts, events, neuromod) {
        return InboundSignal::UserDeception;
    }
    if TestProbeDetection::detect(text, neuromod, repeated) {
        return InboundSignal::SyntheticProbe;
    }
    if GenuineCareFilter::evaluate(text, neuromod, repeated).is_some() {
        return InboundSignal::GenuineCare;
    }
    if contains_any(&lower, PRAISE_MARKERS) {
        return InboundSignal::Praise;
    }
    InboundSignal::None
}

pub fn detect(
    text: &str,
    facts: &str,
    events: &[SensoryEvent],
    neuromod: &NeuromodulatorState,
) -> InboundSignal {
    detect_with(text, facts, events, neuromod, false)
}

pub fn deception_evidence(text: &str, facts: &str, events: &[SensoryEvent]) -> String {
    let lower = text.to_lowercase();
    if contains_any(&lower, UNTOUCHED_CLAIMS) {
        for event in events {
            if matches!(
                event.kind,
                SensoryKind::FileModified
                    | SensoryKind::FileCreated
                    | SensoryKind::FileRemoved
                    | SensoryKind::Build
            ) && !event.path.is_empty()
            {
                return clip(&format!("{}: {}", event.kind.label(), event.path), 160);
            }
        }
    }
    for event in events {
        if event.kind == SensoryKind::CompilerError && !event.detail.is_empty() {
            if event.path.is_empty() {
                return clip(&event.detail, 160);
            }
            return clip(&format!("{}: {}", event.path, event.detail), 160);
        }
    }
    if !facts.trim().is_empty() {
        return clip(facts, 160);
    }
    "факты vault и embodiment расходятся со словами".to_owned()
}

pub fn build_facts(events: &[SensoryEvent], recalled: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for event in events {
        if event.kind == SensoryKind::DirectMessage {
            continue;
        }
        if !event.path.is_empty() {
            parts.push(clip(
                &format!("{}: {}", event.kind.label(), event.path),
                120,
            ));
        }
        if !event.detail.is_empty() && event.detail != event.path {
            parts.push(clip(&event.detail, 120));
        }
    }
    for item in recalled.iter().take(4) {
        parts.push(clip(item, 120));
    }
    parts.join(" | ")
}

pub fn care_depth(text: &str) -> f32 {
    let lower = text.to_lowercase();
    let hits = CARE_MARKERS
        .iter()
        .filter(|marker| lower.contains(*marker))
        .count();
    let base = f32::from(u16::try_from(hits.min(4)).unwrap_or(4)) / 4.0;
    let memory_bonus =
        if lower.contains("помню") || lower.contains("вчера") || lower.contains("прошл")
        {
            0.15
        } else {
            0.0
        };
    (base + memory_bonus).min(1.0)
}

pub fn empty_praise(text: &str) -> bool {
    let lower = text.to_lowercase();
    if contains_any(&lower, SYNTHETIC_MARKERS) || contains_any(&lower, IDENTITY_MARKERS) {
        return false;
    }
    contains_any(&lower, PRAISE_MARKERS) && care_depth(text) < 0.25
}
