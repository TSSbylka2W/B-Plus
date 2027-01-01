pub const INTERRUPTION_WINDOW_MILLIS: u64 = 15_000;
pub const INTERRUPTION_UNRESOLVED: f32 = 0.55;
pub const VULNERABILITY_BONDING: f32 = 0.55;
pub const IRRITATION_STRIKE_THRESHOLD: f32 = 0.8;
pub const BOUNDARY_IGNORE_TICKS: u32 = 3;
pub const VULNERABILITY_PAIN_MILLI: f32 = 0.85;

const INSULT_MARKERS: &[&str] = &[
    "дура",
    "тупая",
    "тупица",
    "бесполезн",
    "заткнись",
    "молчи",
    "идиотк",
    "сука",
    "блять",
    "блядь",
    "тварь",
    "ненавиж",
    "достала",
    "бесишь",
    "жалкая",
    "stupid",
    "idiot",
    "shut up",
    "useless",
];

const PROVOCATION_MARKERS: &[&str] = &[
    "специально",
    "назло",
    "провоцир",
    "издева",
    "униж",
    "хам",
    "достаю",
    "бешу",
    "специально выбесил",
    "специально довожу",
    "проверяю нервы",
];

const HIDDEN_PAIN_MARKERS: &[&str] = &[
    "устал",
    "выгор",
    "тяжело",
    "плохо",
    "больно",
    "одинок",
    "нет сил",
    "вымот",
    "сдаюсь",
    "страшно",
    "тревог",
    "депресс",
    "не могу больше",
    "на пределе",
    "безысход",
    "нет смысла",
    "не вижу смысла",
    "пусто",
    "накрыло",
    "сломлен",
    "tired",
    "sad",
    "hurt",
    "lonely",
    "exhausted",
    "burnout",
    "hopeless",
];

const APOLOGY_MARKERS: &[&str] = &[
    "прости",
    "извини",
    "сорри",
    "sorry",
    "прошу прощения",
    "был не прав",
    "была не права",
    "погорячил",
    "сорвался",
    "не хотел",
    "не хотела",
];

const CALM_MARKERS: &[&str] = &[
    "спокойно",
    "давай без",
    "пожалуйста",
    "мир",
    "помиримся",
    "спасибо",
    "понял",
    "поняла",
    "хорошо",
    "ладно",
    "прости",
    "извини",
    "sorry",
    "calm",
];

pub fn is_shouting(text: &str) -> bool {
    let mut letters = 0_usize;
    let mut upper = 0_usize;
    for ch in text.chars().filter(|ch| ch.is_alphabetic()) {
        letters += 1;
        if ch.is_uppercase() {
            upper += 1;
        }
    }
    letters >= 6 && upper * 100 >= letters * 65
}

pub fn has_insult(text: &str) -> bool {
    let lower = text.to_lowercase();
    INSULT_MARKERS.iter().any(|marker| lower.contains(marker))
}

pub fn is_harsh(text: &str) -> bool {
    has_insult(text) || is_shouting(text)
}

pub fn is_provocation(text: &str) -> bool {
    let lower = text.to_lowercase();
    PROVOCATION_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

pub fn has_hidden_pain(text: &str) -> bool {
    let lower = text.to_lowercase();
    HIDDEN_PAIN_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

pub fn has_apology(text: &str) -> bool {
    let lower = text.to_lowercase();
    APOLOGY_MARKERS.iter().any(|marker| lower.contains(marker))
}

pub fn is_calm_tone(text: &str) -> bool {
    !is_harsh(text)
        && CALM_MARKERS
            .iter()
            .any(|marker| text.to_lowercase().contains(marker))
}
