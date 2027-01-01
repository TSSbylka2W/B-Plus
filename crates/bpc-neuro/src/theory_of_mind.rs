pub const SILENCE_GAP_MILLIS: u64 = 120_000;
pub const DEEP_SILENCE_MILLIS: u64 = 240_000;
pub const SUBTEXT_THRESHOLD_MILLI: i32 = 420;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SubtextKind {
    #[default]
    None,
    HidingWorry,
    Withdrawn,
    TopicEvasion,
    SilencePressure,
}

impl SubtextKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::HidingWorry => "hiding_worry",
            Self::Withdrawn => "withdrawn",
            Self::TopicEvasion => "topic_evasion",
            Self::SilencePressure => "silence_pressure",
        }
    }

    pub const fn note(self) -> &'static str {
        match self {
            Self::None => "",
            Self::HidingWorry => {
                "короткое «ок» после тяжёлой темы похоже на попытку скрыть тревогу"
            }
            Self::Withdrawn => "сообщение резко стало короче обычного, человек будто закрылся",
            Self::TopicEvasion => {
                "после трудного вопроса резко сменилась тема, будто хочется уйти от неё"
            }
            Self::SilencePressure => "между сообщениями повисла непривычно долгая тишина",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SubtextReport {
    pub kind: SubtextKind,
    pub confidence_milli: i32,
    pub brevity_milli: i32,
    pub gap_millis: u64,
    pub topic_shift: bool,
    pub note: String,
}

impl SubtextReport {
    pub fn detected(&self) -> bool {
        self.kind != SubtextKind::None && self.confidence_milli >= SUBTEXT_THRESHOLD_MILLI
    }
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|part| part.chars().count() >= 4)
        .map(|part| part.to_lowercase())
        .collect()
}

fn hard_message(text: &str) -> bool {
    let lower = text.to_lowercase();
    let markers = [
        "сложн",
        "почему",
        "ошиб",
        "больно",
        "устал",
        "страшно",
        "тревог",
        "проблем",
        "не получается",
        "error",
        "why",
        "help",
        "как устро",
        "помоги",
    ];
    let marker_hit = markers.iter().any(|marker| lower.contains(marker));
    let long = text.chars().count() >= 80;
    let question = text.trim_end().ends_with('?');
    marker_hit || long || question
}

fn dismissive(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let exact = [
        "ок",
        "окей",
        "ладно",
        "не важно",
        "неважно",
        "всё равно",
        "все равно",
        "ничего",
        "норм",
        "нормально",
        "ага",
        "угу",
        "ясно",
        "понял",
        "поняла",
        "да",
    ];
    exact.iter().any(|item| lower == *item)
        || lower.contains("не важно")
        || lower.contains("всё равно")
        || lower.contains("все равно")
}

fn shared_topic(previous: &[String], current: &[String]) -> bool {
    previous
        .iter()
        .any(|word| current.iter().any(|other| other == word))
}

fn overlap_ratio(previous: &[String], current: &[String]) -> usize {
    previous
        .iter()
        .filter(|word| current.iter().any(|other| other == *word))
        .count()
}

fn report(
    kind: SubtextKind,
    confidence_milli: i32,
    brevity_milli: i32,
    gap_millis: u64,
    topic_shift: bool,
) -> SubtextReport {
    SubtextReport {
        kind,
        confidence_milli: confidence_milli.clamp(0, 1000),
        brevity_milli: brevity_milli.clamp(0, 1000),
        gap_millis,
        topic_shift,
        note: kind.note().to_owned(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct TheoryOfMind {
    millis: u64,
    len: usize,
    hard: bool,
    words: Vec<String>,
    report: SubtextReport,
}

impl TheoryOfMind {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn last_report(&self) -> SubtextReport {
        self.report.clone()
    }

    pub fn observe(&mut self, now_millis: u64, text: &str) -> SubtextReport {
        let trimmed = text.trim();
        let chars = trimmed.chars().count();
        let words = tokenize(trimmed);
        if self.len == 0 || trimmed.is_empty() {
            self.millis = now_millis;
            self.len = chars;
            self.hard = hard_message(trimmed);
            self.words = words;
            self.report = SubtextReport::default();
            return self.report.clone();
        }
        let gap_millis = now_millis.saturating_sub(self.millis);
        let previous_len = self.len;
        let previous_hard = self.hard;
        let previous_words = self.words.clone();
        let brevity_milli = if chars <= 24 && previous_len >= 40 {
            let ratio = (previous_len.saturating_sub(chars) * 1000) / previous_len.max(1);
            i32::try_from(ratio.clamp(0, 1000)).unwrap_or(1000)
        } else if chars <= 12 {
            380
        } else {
            0
        };
        let topic_shift = !previous_words.is_empty()
            && !words.is_empty()
            && overlap_ratio(&previous_words, &words) == 0
            && chars > 12;
        let hard_dismiss =
            previous_hard && dismissive(trimmed) && (brevity_milli >= 300 || chars <= 12);
        let next = if gap_millis >= DEEP_SILENCE_MILLIS
            || (gap_millis >= SILENCE_GAP_MILLIS && previous_hard)
        {
            let gap_boost = i32::try_from((gap_millis / 1000).min(300)).unwrap_or(0);
            report(
                SubtextKind::SilencePressure,
                480_i32.saturating_add(gap_boost),
                brevity_milli,
                gap_millis,
                false,
            )
        } else if hard_dismiss {
            report(
                SubtextKind::HidingWorry,
                720_i32.saturating_add(brevity_milli / 5),
                brevity_milli,
                gap_millis,
                false,
            )
        } else if previous_hard && topic_shift && !shared_topic(&previous_words, &words) {
            report(
                SubtextKind::TopicEvasion,
                640,
                brevity_milli,
                gap_millis,
                topic_shift,
            )
        } else if brevity_milli >= 560 {
            report(
                SubtextKind::Withdrawn,
                brevity_milli,
                brevity_milli,
                gap_millis,
                topic_shift,
            )
        } else {
            report(SubtextKind::None, 0, brevity_milli, gap_millis, topic_shift)
        };
        self.millis = now_millis;
        self.len = chars;
        self.hard = hard_message(trimmed);
        self.words = words;
        self.report.clone_from(&next);
        next
    }
}

#[cfg(test)]
#[path = "theory_of_mind_tests.rs"]
mod tests;
