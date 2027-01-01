use crate::neuromod::NeuromodulatorState;
use crate::state_tensor::StateTensor;

pub const PREDICTION_ERROR_THRESHOLD: f32 = 0.35;
pub const ATTENTION_ERROR_THRESHOLD: f32 = 0.55;
pub const SUDDEN_SILENCE_IDLE: f32 = 4.0;
pub const ANGER_AROUSAL: f32 = 0.75;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredictionCause {
    None,
    SuddenSilence,
    AngerSpike,
    MoodShift,
    FlowDrift,
    GreetingOmission,
    InterruptionEvent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UserLatentState {
    pub hidden_pain: f32,
    pub fatigue: f32,
    pub coldness: f32,
    pub uneven_rhythm: f32,
}

impl UserLatentState {
    pub fn detected(self) -> bool {
        self.hidden_pain >= 0.25
            || self.fatigue >= 0.25
            || self.coldness >= 0.5
            || self.uneven_rhythm >= 0.35
    }
}

fn marker_hits(lower: &str, markers: &[&str]) -> usize {
    markers
        .iter()
        .filter(|marker| lower.contains(*marker))
        .count()
}

pub fn user_latent_state(text: &str) -> UserLatentState {
    let lower = text.to_lowercase();
    let pain = marker_hits(
        &lower,
        &[
            "больно",
            "плохо",
            "тяжело",
            "одинок",
            "нет сил",
            "на пределе",
            "не могу больше",
            "сдаюсь",
            "вымот",
            "выгор",
            "страшно",
            "тревог",
            "депресс",
            "прости",
            "сорвался",
            "сорвалась",
            "не хотел",
            "не хотела",
            "безысход",
            "нет смысла",
            "пусто",
            "накрыло",
            "сломлен",
            "hopeless",
        ],
    );
    let fatigue = marker_hits(
        &lower,
        &[
            "устал",
            "устала",
            "выгор",
            "вымот",
            "нет сил",
            "спать",
            "tired",
            "exhausted",
            "burnout",
        ],
    );
    let coldness = marker_hits(
        &lower,
        &[
            "неважно",
            "всё равно",
            "все равно",
            "без разницы",
            "отстань",
            "молчи",
            "мне всё равно",
            "мне все равно",
        ],
    );
    let mut uneven = 0.0_f32;
    if text.contains("...") || text.contains('…') {
        uneven += 0.35;
    }
    if text
        .chars()
        .any(|ch| ch.is_uppercase() && ch.is_alphabetic())
        && text
            .chars()
            .any(|ch| ch.is_lowercase() && ch.is_alphabetic())
    {
        uneven += 0.2;
    }
    if text.split_whitespace().count() <= 3 && pain + fatigue > 0 {
        uneven += 0.3;
    }
    let cap = |count: usize| f32::from(u16::try_from(count.min(4)).unwrap_or(4)) / 4.0;
    UserLatentState {
        hidden_pain: cap(fatigue).mul_add(0.25, cap(pain)).min(1.0),
        fatigue: cap(fatigue),
        coldness: cap(coldness),
        uneven_rhythm: uneven.min(1.0),
    }
}

pub fn interruption_error(unresolved: f32) -> PredictionError {
    PredictionError {
        magnitude: 0.4,
        surprise: (unresolved * 0.4).clamp(0.0, 0.5),
        attention_capture: unresolved > 0.8,
        cause: PredictionCause::InterruptionEvent,
        question: cause_question(PredictionCause::InterruptionEvent),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    pub keystroke_delta: f32,
    pub idle_duration: f32,
    pub edit_velocity: f32,
    pub arousal: f32,
    pub valence: f32,
    pub save_delay: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PredictionError {
    pub magnitude: f32,
    pub surprise: f32,
    pub attention_capture: bool,
    pub cause: PredictionCause,
    pub question: String,
}

impl Default for PredictionError {
    fn default() -> Self {
        Self {
            magnitude: 0.0,
            surprise: 0.0,
            attention_capture: false,
            cause: PredictionCause::None,
            question: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PredictiveCoder {
    previous: Option<StateTensor>,
    last_prediction: Option<Prediction>,
    ticks: u64,
}

fn valence_proxy(tensor: &StateTensor) -> f32 {
    (tensor.dopamine - tensor.serotonin).clamp(-1.0, 1.0)
}

fn cause_question(cause: PredictionCause) -> String {
    match cause {
        PredictionCause::SuddenSilence => {
            "Ты только быстро печатал и вдруг замолчал. Что случилось?".to_owned()
        }
        PredictionCause::AngerSpike => {
            "Тебя резко задело? Я чувствую, что внутри стало горячо.".to_owned()
        }
        PredictionCause::MoodShift => {
            "Твоё состояние только что изменилось. Поговорим, что на душе?".to_owned()
        }
        PredictionCause::FlowDrift => "Кажется, поток сбился. Ты куда-то переключился?".to_owned(),
        PredictionCause::GreetingOmission => {
            "Первый контакт за сессию без приветствия: лёгкая обида, без драмы.".to_owned()
        }
        PredictionCause::InterruptionEvent => {
            "Новое сообщение перебило незавершённую мысль: нужно вернуться к недосказанному."
                .to_owned()
        }
        PredictionCause::None => String::new(),
    }
}

pub fn greeting_omission_error() -> PredictionError {
    PredictionError {
        magnitude: 0.35,
        surprise: 0.0,
        attention_capture: false,
        cause: PredictionCause::GreetingOmission,
        question: cause_question(PredictionCause::GreetingOmission),
    }
}

impl PredictiveCoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    pub fn last_prediction(&self) -> Option<&Prediction> {
        self.last_prediction.as_ref()
    }

    pub fn predict_next(&self, current: &StateTensor) -> Prediction {
        let previous_idle = self
            .previous
            .as_ref()
            .map_or(current.idle_duration, |previous| previous.idle_duration);
        let idle_trend = (current.idle_duration - previous_idle).max(0.0);
        let in_flow = current.edit_velocity > 0.3 && current.idle_duration < 1.0;
        let idle_duration = if in_flow {
            (current.idle_duration + 0.5).min(1.5)
        } else {
            idle_trend.mul_add(0.5, current.idle_duration).min(30.0)
        };
        let keystroke_delta = if current.keystroke_delta > 0.05 {
            (current.keystroke_delta * 0.85).max(0.05)
        } else {
            0.25
        };
        let arousal = (current.arousal * 0.75)
            .mul_add(
                1.0,
                if current.edit_sharpness > 0.5 {
                    0.08
                } else {
                    0.0
                },
            )
            .clamp(0.0, 1.0);
        let valence = valence_proxy(current) * 0.7;
        let edit_velocity = if in_flow {
            current.edit_velocity
        } else {
            (current.edit_velocity * 0.9).max(0.05)
        };
        let save_delay = if current.edit_velocity > 0.1 {
            (1.0 / current.edit_velocity).clamp(1.0, 60.0)
        } else {
            10.0
        };
        Prediction {
            keystroke_delta,
            idle_duration,
            edit_velocity,
            arousal,
            valence,
            save_delay,
        }
    }

    fn evaluate(
        prediction: &Prediction,
        previous: &StateTensor,
        current: &StateTensor,
    ) -> PredictionError {
        let silence = previous.edit_velocity > 0.25
            && current.idle_duration >= SUDDEN_SILENCE_IDLE
            && prediction.idle_duration < 2.0;
        let anger = current.arousal >= ANGER_AROUSAL && current.arousal - prediction.arousal >= 0.3;
        let idle_error = ((current.idle_duration - prediction.idle_duration).max(0.0)
            / (prediction.idle_duration + 1.0))
            .min(2.0)
            .mul_add(0.35, 0.0);
        let arousal_error = (current.arousal - prediction.arousal).abs() * 0.45;
        let valence_error = (valence_proxy(current) - prediction.valence).abs() * 0.5;
        let keystroke_error = if prediction.keystroke_delta > 0.05 {
            ((current.keystroke_delta - prediction.keystroke_delta).abs()
                / prediction.keystroke_delta)
                .min(2.0)
                .mul_add(0.15, 0.0)
        } else {
            0.0
        };
        let velocity_error = (current.edit_velocity - prediction.edit_velocity).abs() * 0.25;
        let mut magnitude = (idle_error
            + arousal_error
            + valence_error.mul_add(0.6, 0.0)
            + keystroke_error
            + velocity_error)
            .clamp(0.0, 1.5);
        if silence {
            magnitude = magnitude.max(0.8);
        }
        if anger {
            magnitude = magnitude.max(0.85);
        }
        let surprise = (magnitude * 1.25).clamp(0.0, 1.5);
        let cause = if silence {
            PredictionCause::SuddenSilence
        } else if anger {
            PredictionCause::AngerSpike
        } else if valence_error > 0.25 {
            PredictionCause::MoodShift
        } else if magnitude >= PREDICTION_ERROR_THRESHOLD {
            PredictionCause::FlowDrift
        } else {
            PredictionCause::None
        };
        let attention_capture = silence || anger || surprise >= ATTENTION_ERROR_THRESHOLD;
        PredictionError {
            magnitude,
            surprise,
            attention_capture,
            cause,
            question: cause_question(cause),
        }
    }

    pub fn observe(&mut self, current: &StateTensor) -> PredictionError {
        let error = match (&self.previous, &self.last_prediction) {
            (Some(previous), Some(prediction)) => Self::evaluate(prediction, previous, current),
            _ => PredictionError::default(),
        };
        self.last_prediction = Some(self.predict_next(current));
        self.previous = Some(current.clone());
        self.ticks = self.ticks.saturating_add(1);
        error
    }
}

pub fn apply_prediction_error(neuromod: &mut NeuromodulatorState, error: &PredictionError) {
    if error.surprise <= 0.0 {
        return;
    }
    neuromod.surprise = neuromod.surprise.max(error.surprise);
    neuromod.norepinephrine = error
        .surprise
        .mul_add(0.25, neuromod.norepinephrine)
        .min(1.5);
    if error.attention_capture {
        neuromod.arousal = error.surprise.mul_add(0.35, neuromod.arousal).min(1.0);
    }
}
