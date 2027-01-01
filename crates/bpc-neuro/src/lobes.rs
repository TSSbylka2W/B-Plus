use crate::lsh_embed7d::project_vector;
use crate::spike7d::SpikeState7D;
use crate::state_conditioning::STATE_PREFIX_SEED;
use crate::state_tensor::{MEMORY_DIM, MEMORY_SLOTS, StateTensor};
use crate::workspace::WorkspaceReport;

pub const LOBE_ENGINEERING_THRESHOLD: f32 = 0.45;
pub const LOBE_DREAM_THRESHOLD: f32 = 0.45;
pub const LOBE_WORLD_THRESHOLD: f32 = 0.45;
pub const LOBE_OPT_THRESHOLD: f32 = 0.45;

const SPEECH_BASE: f32 = 0.45;
const KEYWORD_WEIGHT: f32 = 0.20;
const LOBE_SALT: u64 = 0x4c4f_4245_3744_0001;

const ENGINEERING_MARKERS: &[&str] = &[
    "код",
    "функци",
    "алгоритм",
    "rust",
    "bplus",
    "b+",
    "компил",
    "cargo",
    "ошибк",
    "error[",
    "debug",
    "тест",
    "simd",
    "gpu",
    "оптимиз",
    "fn ",
    "pub fn",
    "struct ",
    "impl ",
    "```",
    "сгенерир",
    "исправ",
    "программ",
];

const DREAM_MARKERS: &[&str] = &[
    "метафор",
    "ассоциац",
    "воображ",
    "творч",
    "придума",
    "неочевид",
    "похож",
    "аналог",
    "идея",
    "связь",
    "сон",
    "снит",
    "фантаз",
];

const WORLD_MARKERS: &[&str] = &[
    "что если",
    "последств",
    "риск",
    "прогноз",
    "симуляц",
    "стратег",
    "сценари",
    "план",
    "опасн",
    "выгод",
    "решен",
    "выбор",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum LobeKind {
    Speech,
    Engineering,
    Dream,
    World,
    Opt,
}

impl LobeKind {
    pub const ALL: [Self; 5] = [
        Self::Speech,
        Self::Engineering,
        Self::Dream,
        Self::World,
        Self::Opt,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Speech => "speech",
            Self::Engineering => "engineering",
            Self::Dream => "dream",
            Self::World => "world",
            Self::Opt => "opt",
        }
    }

    pub const fn seed(self) -> u64 {
        match self {
            Self::Speech => 0,
            Self::Engineering => 0x454e_4731,
            Self::Dream => 0x4452_4541,
            Self::World => 0x574f_524c,
            Self::Opt => 0x4f50_5431,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LobeActivation {
    pub speech: f32,
    pub engineering: f32,
    pub dream: f32,
    pub world: f32,
    pub opt: f32,
}

fn clamp_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn keyword_score(lower: &str, markers: &[&str]) -> f32 {
    let hits = markers
        .iter()
        .filter(|marker| lower.contains(**marker))
        .count()
        .min(8);
    f32::from(u16::try_from(hits).unwrap_or(8)) * KEYWORD_WEIGHT
}

fn signal(condition: bool, weight: f32) -> f32 {
    if condition { weight } else { 0.0 }
}

impl LobeActivation {
    pub fn score(&self, kind: LobeKind) -> f32 {
        match kind {
            LobeKind::Speech => self.speech,
            LobeKind::Engineering => self.engineering,
            LobeKind::Dream => self.dream,
            LobeKind::World => self.world,
            LobeKind::Opt => self.opt,
        }
    }

    pub fn dominant(&self) -> LobeKind {
        let mut best = LobeKind::Speech;
        let mut top = self.speech;
        for kind in [
            LobeKind::Engineering,
            LobeKind::Dream,
            LobeKind::World,
            LobeKind::Opt,
        ] {
            let value = self.score(kind);
            if value > top {
                top = value;
                best = kind;
            }
        }
        best
    }

    pub fn engineering_requested(&self) -> bool {
        self.engineering >= LOBE_ENGINEERING_THRESHOLD
    }

    pub fn dream_requested(&self) -> bool {
        self.dream >= LOBE_DREAM_THRESHOLD
    }

    pub fn world_requested(&self) -> bool {
        self.world >= LOBE_WORLD_THRESHOLD
    }

    pub fn opt_requested(&self) -> bool {
        self.opt >= LOBE_OPT_THRESHOLD
    }

    pub fn grounding_line(&self) -> String {
        format!(
            "lobes: dominant={} speech={:.2} engineering={:.2} dream={:.2} world={:.2} opt={:.2}",
            self.dominant().label(),
            self.speech,
            self.engineering,
            self.dream,
            self.world,
            self.opt
        )
    }
}

pub fn activation_from_query(query: &str) -> LobeActivation {
    let lower = query.to_lowercase();
    LobeActivation {
        speech: SPEECH_BASE,
        engineering: clamp_unit(keyword_score(&lower, ENGINEERING_MARKERS)),
        dream: clamp_unit(keyword_score(&lower, DREAM_MARKERS)),
        world: clamp_unit(keyword_score(&lower, WORLD_MARKERS)),
        opt: 0.0,
    }
}

pub fn activation(query: &str, report: &WorkspaceReport) -> LobeActivation {
    let base = activation_from_query(query);
    let rejected = report
        .reality
        .as_ref()
        .is_some_and(|feedback| !feedback.accepted());
    let engineering = clamp_unit(
        base.engineering
            + signal(rejected, 0.25)
            + signal(report.stagnation.alert, 0.15),
    );
    let dream = clamp_unit(
        base.dream
            + signal(report.spontaneous.is_some(), 0.30)
            + signal(report.imagined.is_some(), 0.15)
            + signal(report.initiative.is_some(), 0.10),
    );
    let tension = clamp_unit(report.parliament.tension) * 0.25;
    let world = clamp_unit(
        base.world
            + signal(report.thinking.ambivalent, 0.25)
            + signal(
                report.parliament.dilemma || !report.parliament.doubt.trim().is_empty(),
                0.15,
            )
            + tension
            + signal(report.world_model.is_some(), 0.20),
    );
    LobeActivation {
        speech: base.speech,
        engineering,
        dream,
        world,
        opt: base.opt,
    }
}

pub fn lobe_control(tensor: &StateTensor, kind: LobeKind) -> SpikeState7D {
    let seed = if kind == LobeKind::Speech {
        STATE_PREFIX_SEED
    } else {
        STATE_PREFIX_SEED ^ kind.seed()
    };
    project_vector(&tensor.to_vector(), seed)
}

pub fn lobe_bridge_embedding(
    tensor: &StateTensor,
    memory: &[[f32; MEMORY_DIM]; MEMORY_SLOTS],
    kind: LobeKind,
) -> SpikeState7D {
    let mut values = tensor.to_vector();
    for slot in memory {
        values.extend_from_slice(slot.as_slice());
    }
    project_vector(&values, LOBE_SALT ^ kind.seed())
}

pub fn state_salt(state: &SpikeState7D) -> usize {
    let mut hash = LOBE_SALT;
    for bit in state.active_bits() {
        let value = u64::try_from(bit).unwrap_or(0);
        hash ^= value.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash = hash.rotate_left(7).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    usize::try_from(hash & 0x7fff_ffff).unwrap_or(0)
}

#[cfg(test)]
#[path = "lobes_tests.rs"]
mod tests;
