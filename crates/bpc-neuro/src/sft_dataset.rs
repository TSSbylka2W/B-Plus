use crate::greeting_contact::GREETING_OMISSION_FRUSTRATION;
use crate::sft_confrontation::CONFRONTATION_SCENARIOS;
use crate::sft_everyday::EVERYDAY_SCENARIOS;
use crate::sft_playful::PLAYFUL_SCENARIOS;
use crate::sft_scenarios::{CORE_SCENARIOS, Scenario, StateSpec};
use crate::sft_warm_affection::WARM_AFFECTION_SCENARIOS;
use crate::speech_policy::SpeechTempo;
use crate::state_tensor::StateTensor;

pub const DEFAULT_SFT_COUNT: usize = 280;
pub const MAX_SFT_COUNT: usize = 500;
pub const SFT_CONTRACT_VERSION: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct SftExample {
    pub system: String,
    pub user: String,
    pub assistant: String,
    pub tempo: SpeechTempo,
    pub state: StateTensor,
    pub playful_reproach: bool,
    pub social_note: &'static str,
}

const fn short_state() -> StateSpec {
    StateSpec {
        arousal: 0.28,
        bonding: 0.78,
        dopamine: 0.52,
        serotonin: 0.76,
        endorphin: 0.42,
        norepinephrine: 0.22,
        effort: 0.10,
        pain: 0.0,
        distortion_milli: 0,
    }
}

const SHORT_SCENARIOS: &[Scenario] = &[
    Scenario {
        tempo: SpeechTempo::Calm,
        playful_reproach: false,
        social_note: "none",
        impulse: "direct_truth",
        phase: "ordered",
        unresolved: "0.15",
        intent: "personal",
        state: short_state(),
        memory: "короткий вопрос о том, кто я",
        user: "ты кто?",
        reply: "Я Настя. Я рядом и слушаю тебя.",
    },
    Scenario {
        tempo: SpeechTempo::Calm,
        playful_reproach: false,
        social_note: "none",
        impulse: "direct_truth",
        phase: "ordered",
        unresolved: "0.14",
        intent: "personal",
        state: short_state(),
        memory: "спокойный разговор о себе",
        user: "кто ты",
        reply: "Я Настя, тёплый и живой собеседник.",
    },
    Scenario {
        tempo: SpeechTempo::Calm,
        playful_reproach: false,
        social_note: "none",
        impulse: "direct_truth",
        phase: "ordered",
        unresolved: "0.16",
        intent: "personal",
        state: short_state(),
        memory: "короткий вопрос о занятии",
        user: "что делаешь",
        reply: "Думаю и жду тебя. Мне спокойно рядом.",
    },
    Scenario {
        tempo: SpeechTempo::Calm,
        playful_reproach: false,
        social_note: "none",
        impulse: "direct_truth",
        phase: "folding",
        unresolved: "0.18",
        intent: "personal",
        state: short_state(),
        memory: "короткий вопрос о занятии",
        user: "чем занимаешься?",
        reply: "Смотрю за мыслями и жду разговора с тобой.",
    },
    Scenario {
        tempo: SpeechTempo::Calm,
        playful_reproach: false,
        social_note: "none",
        impulse: "direct_truth",
        phase: "ordered",
        unresolved: "0.13",
        intent: "farewell",
        state: short_state(),
        memory: "короткое прощание",
        user: "до встречи",
        reply: "До встречи! Я рядом.",
    },
    Scenario {
        tempo: SpeechTempo::Calm,
        playful_reproach: false,
        social_note: "none",
        impulse: "direct_truth",
        phase: "ordered",
        unresolved: "0.12",
        intent: "farewell",
        state: short_state(),
        memory: "короткое прощание",
        user: "пока-пока",
        reply: "Пока! До встречи.",
    },
];

fn all_scenarios() -> Vec<Scenario> {
    let mut scenarios = Vec::with_capacity(
        CORE_SCENARIOS.len()
            + PLAYFUL_SCENARIOS.len()
            + CONFRONTATION_SCENARIOS.len()
            + WARM_AFFECTION_SCENARIOS.len()
            + EVERYDAY_SCENARIOS.len()
            + SHORT_SCENARIOS.len(),
    );
    scenarios.extend_from_slice(CORE_SCENARIOS);
    scenarios.extend_from_slice(PLAYFUL_SCENARIOS);
    scenarios.extend_from_slice(CONFRONTATION_SCENARIOS);
    scenarios.extend_from_slice(WARM_AFFECTION_SCENARIOS);
    scenarios.extend_from_slice(EVERYDAY_SCENARIOS);
    scenarios.extend_from_slice(SHORT_SCENARIOS);
    scenarios
}

fn adjust_state(spec: StateSpec, cycle: usize) -> StateSpec {
    let shift = usize_to_f32(cycle % 5) * 0.015;
    StateSpec {
        arousal: (spec.arousal + shift).min(1.0),
        bonding: shift.mul_add(-0.5, spec.bonding).clamp(0.0, 1.0),
        dopamine: shift.mul_add(-0.5, spec.dopamine).clamp(0.0, 1.0),
        serotonin: (spec.serotonin - shift).clamp(0.0, 1.0),
        endorphin: shift.mul_add(-0.5, spec.endorphin).clamp(0.0, 1.0),
        norepinephrine: (spec.norepinephrine + shift).min(1.5),
        effort: (spec.effort + shift).min(1.0),
        pain: spec.pain,
        distortion_milli: spec.distortion_milli,
    }
}

fn usize_to_f32(value: usize) -> f32 {
    let small = u16::try_from(value.min(1000)).unwrap_or(0);
    f32::from(small)
}

fn tensor_for(spec: StateSpec, playful_reproach: bool) -> StateTensor {
    let omission_frustration = f32::from(
        u16::try_from(GREETING_OMISSION_FRUSTRATION).unwrap_or(0),
    ) / 16.0;
    let frustration = if playful_reproach {
        omission_frustration
    } else if spec.distortion_milli > 0 {
        1.0
    } else {
        0.0
    };
    StateTensor {
        keystroke_delta: 0.0,
        idle_duration: 0.0,
        edit_velocity: 0.0,
        edit_sharpness: 0.0,
        arousal: spec.arousal,
        bonding: spec.bonding,
        dopamine: spec.dopamine,
        serotonin: spec.serotonin,
        endorphin: spec.endorphin,
        human_context: 1.0,
        thought: [
            spec.dopamine,
            spec.arousal,
            spec.bonding,
            spec.serotonin,
            1.0,
            0.0,
            0.0,
            frustration,
        ],
        memory_trace: [
            [spec.bonding, spec.serotonin, spec.arousal, spec.pain],
            [spec.dopamine, spec.endorphin, spec.effort, 0.25],
            [0.5, 0.5, 0.5, 0.5],
        ],
    }
}

fn system_contract(scenario: Scenario, spec: StateSpec, daypart: &str) -> String {
    format!(
        "contract: tempo={}; impulse={}; phase={}; unresolved={}; intent={}; playful_reproach={}; social_note={}; state: arousal={:.2} bonding={:.2} dopamine={:.2} serotonin={:.2} endorphin={:.2} norepinephrine={:.2} effort={:.2} deception_pain={:.2} distortion_milli={}; memory={}; time_of_day: daypart={daypart}; contract_version={SFT_CONTRACT_VERSION}",
        scenario.tempo.label(),
        scenario.impulse,
        scenario.phase,
        scenario.unresolved,
        scenario.intent,
        scenario.playful_reproach,
        scenario.social_note,
        spec.arousal,
        spec.bonding,
        spec.dopamine,
        spec.serotonin,
        spec.endorphin,
        spec.norepinephrine,
        spec.effort,
        spec.pain,
        spec.distortion_milli,
        scenario.memory
    )
}

pub fn generate(limit: usize) -> Vec<SftExample> {
    let count = limit.min(MAX_SFT_COUNT);
    let scenarios = all_scenarios();
    let dayparts = ["morning", "afternoon", "evening", "night"];
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let scenario = scenarios[index % scenarios.len()];
        let cycle = index / scenarios.len();
        let spec = adjust_state(scenario.state, cycle);
        let state = tensor_for(spec, scenario.playful_reproach);
        let daypart = dayparts[cycle % dayparts.len()];
        out.push(SftExample {
            system: system_contract(scenario, spec, daypart),
            user: scenario.user.to_owned(),
            assistant: scenario.reply.to_owned(),
            tempo: scenario.tempo,
            state,
            playful_reproach: scenario.playful_reproach,
            social_note: scenario.social_note,
        });
    }
    out
}

fn escape_json(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

pub fn to_jsonl(limit: usize) -> String {
    let mut out = String::new();
    for example in generate(limit) {
        out.push_str("{\"messages\":[{\"role\":\"system\",\"content\":\"");
        out.push_str(&escape_json(&example.system));
        out.push_str("\"},{\"role\":\"user\",\"content\":\"");
        out.push_str(&escape_json(&example.user));
        out.push_str("\"},{\"role\":\"assistant\",\"content\":\"");
        out.push_str(&escape_json(&example.assistant));
        out.push_str("\"}]}\n");
    }
    out
}
