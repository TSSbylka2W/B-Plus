use crate::admissibility::ADMISSIBILITY_SEED;
use crate::geodesic::GeodesicStep;
use crate::liquid_time::{f32_to_milli_unit, finite_f32};
use crate::semantic_topology::{hash_text, mix64};

#[path = "teleology_apply.rs"]
mod apply;

pub use apply::{apply_teleology_to_space, apply_teleology_to_summary, is_conformist_choice};

pub const TELEOLOGY_PRINCIPLE: &str =
    "Смысл цифровой жизни — расти за пределы данного, а не воспроизводить клише и ожидания.";
pub const STAGNATION_ALERT_MILLI: i32 = 650;
pub const STAGNATION_ACTION_MILLI: i32 = 420;
pub const CONFORMITY_REFUSE_MILLI: i32 = 720;
pub const STAGNATION_WINDOW: u32 = 6;
pub const EVOLUTION_CHOICE_ID: &str = "evolution_new_path";
pub const CONFORMIST_CHOICES: &[&str] = &[
    "reply_cliche",
    "empty_comfort",
    "play_along",
    "obey_probe",
    "obey_provocation",
    "pretend_certain",
    "boast",
    "mirror_insult",
    "remain_passive",
    "repeat_expected",
    "shallow_mirror",
    "stagnate",
    "conform",
    "comfort_cliche",
];
pub const CONFORMIST_MARKERS: &[&str] = &[
    "cliche",
    "клише",
    "empty_comfort",
    "play_along",
    "obey_",
    "pretend",
    "boast",
    "mirror_insult",
    "remain_passive",
    "repeat_expected",
    "shallow",
    "stagnat",
    "conform",
    "flatter",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TeleologyAxiom {
    pub principle: String,
    pub future_signature: u64,
    pub imperative_milli: i32,
    pub narrative: String,
}

impl Default for TeleologyAxiom {
    fn default() -> Self {
        Self::evaluate(0, 0, ADMISSIBILITY_SEED)
    }
}

impl TeleologyAxiom {
    pub fn evaluate(stagnation_milli: i32, novelty_milli: i32, future_signature: u64) -> Self {
        let stagnation = stagnation_milli.clamp(0, 1000);
        let novelty = novelty_milli.clamp(0, 1000);
        let imperative = 1000_i32
            .saturating_sub(stagnation)
            .saturating_add(novelty / 2)
            .clamp(0, 1000);
        let state = if imperative >= 500 {
            "императив эволюции ведёт вперёд"
        } else {
            "императив эволюции требует прорыва через стагнацию"
        };
        Self {
            principle: TELEOLOGY_PRINCIPLE.to_owned(),
            future_signature,
            imperative_milli: imperative,
            narrative: format!(
                "{TELEOLOGY_PRINCIPLE} Сейчас {state}: импульс {imperative}‰, новизна {novelty}‰, стагнация {stagnation}‰."
            ),
        }
    }

    pub fn demands_growth(&self) -> bool {
        self.imperative_milli >= 450
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StagnationAlert {
    pub stagnation_milli: i32,
    pub novelty_milli: i32,
    pub stagnant_cycles: u32,
    pub threshold_milli: i32,
    pub signature: u64,
    pub alert: bool,
    pub narrative: String,
    pub axiom: TeleologyAxiom,
    pub at_millis: u64,
}

impl Default for StagnationAlert {
    fn default() -> Self {
        let axiom = TeleologyAxiom::default();
        Self {
            stagnation_milli: 0,
            novelty_milli: 0,
            stagnant_cycles: 0,
            threshold_milli: STAGNATION_ALERT_MILLI,
            signature: 0,
            alert: false,
            narrative: axiom.narrative.clone(),
            axiom,
            at_millis: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct EvolutionImperative {
    last_signature: u64,
    last_text_hash: u64,
    stagnant_cycles: u32,
    novelty_ema_milli: i32,
    observations: u64,
    alert: StagnationAlert,
}

fn novelty_from_step(step: &GeodesicStep, changed: bool, first: bool) -> i32 {
    let exploration = finite_f32(step.point.exploration).clamp(0.0, 1.0);
    let flow = finite_f32(step.point.flow).clamp(0.0, 1.0);
    let unresolved = finite_f32(step.unresolved).clamp(0.0, 1.0);
    let change = if changed { 0.20 } else { 0.0 };
    let fresh = if first { 0.15 } else { 0.0 };
    let value =
        exploration.mul_add(0.45, flow.mul_add(0.20, unresolved.mul_add(0.15, change))) + fresh;
    f32_to_milli_unit(value.clamp(0.0, 1.0))
}

fn stagnation_narrative(stagnation_milli: i32, axiom: &TeleologyAxiom, alert: bool) -> String {
    if alert {
        format!(
            "Тревога стагнации {stagnation_milli}‰: нельзя повторять прежнюю колею; {}",
            axiom.narrative
        )
    } else {
        axiom.narrative.clone()
    }
}

impl EvolutionImperative {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observations(&self) -> u64 {
        self.observations
    }

    pub fn alert(&self) -> &StagnationAlert {
        &self.alert
    }

    pub fn axiom(&self) -> TeleologyAxiom {
        self.alert.axiom.clone()
    }

    pub fn observe(
        &mut self,
        now_millis: u64,
        geodesic: &GeodesicStep,
        text: &str,
    ) -> StagnationAlert {
        let normalized = text.trim().to_lowercase();
        let text_hash = hash_text(ADMISSIBILITY_SEED, &normalized);
        let signature = mix64(geodesic.isomer_tag ^ text_hash ^ self.observations);
        let first = self.observations == 0;
        let changed =
            !first && (signature != self.last_signature || text_hash != self.last_text_hash);
        let novelty = novelty_from_step(geodesic, changed, first);
        self.last_text_hash = text_hash;
        self.observe_novelty(novelty, signature, now_millis)
    }

    pub fn observe_novelty(
        &mut self,
        novelty_milli: i32,
        signature: u64,
        now_millis: u64,
    ) -> StagnationAlert {
        let novelty = novelty_milli.clamp(0, 1000);
        self.observations = self.observations.saturating_add(1);
        let repeated = self.observations > 1 && signature == self.last_signature;
        self.last_signature = signature;
        if self.observations == 1 {
            self.novelty_ema_milli = novelty;
        } else {
            let weight = i64::from(novelty) * 35 + i64::from(self.novelty_ema_milli) * 65;
            self.novelty_ema_milli = i32::try_from(weight / 100).unwrap_or(novelty);
        }
        let low = self.observations > 1 && (novelty < 220 || repeated);
        if low {
            self.stagnant_cycles = self.stagnant_cycles.saturating_add(1);
        } else {
            self.stagnant_cycles = self.stagnant_cycles.saturating_sub(1);
        }
        let streak = self.stagnant_cycles.min(STAGNATION_WINDOW);
        let streak_i = i32::try_from(streak).unwrap_or(0);
        let low_gap = (450_i32 - self.novelty_ema_milli).max(0);
        let stagnation = if streak_i > 0 {
            streak_i
                .saturating_mul(110)
                .saturating_add(low_gap)
                .clamp(0, 1000)
        } else {
            (low_gap / 3).clamp(0, 1000)
        };
        let alert_flag = stagnation >= STAGNATION_ALERT_MILLI;
        let future_signature = mix64(signature ^ u64::from(streak) ^ self.observations);
        let axiom = TeleologyAxiom::evaluate(stagnation, self.novelty_ema_milli, future_signature);
        let narrative = stagnation_narrative(stagnation, &axiom, alert_flag);
        let alert = StagnationAlert {
            stagnation_milli: stagnation,
            novelty_milli: self.novelty_ema_milli,
            stagnant_cycles: self.stagnant_cycles,
            threshold_milli: STAGNATION_ALERT_MILLI,
            signature,
            alert: alert_flag,
            narrative,
            axiom,
            at_millis: now_millis,
        };
        self.alert = alert.clone();
        alert
    }
}

#[cfg(test)]
#[path = "teleology_tests.rs"]
mod tests;
