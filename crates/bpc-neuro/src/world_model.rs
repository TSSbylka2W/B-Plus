use crate::liquid_time::f32_to_milli_unit;
use crate::neuromod::NeuromodulatorState;
use crate::semantic_topology::{hash_text, mix64};
use crate::state_tensor::THOUGHT_DIM;

#[path = "world_model_math.rs"]
mod math;
use math::{EvolveState, evolve, jitter, rms, step_count, step_narrative, unit};

pub const WORLD_MODEL_MIN_STEPS: usize = 3;
pub const WORLD_MODEL_MAX_STEPS: usize = 5;
pub const WORLD_MODEL_BRIDGE_MILLI: i32 = 620;
pub const WORLD_MODEL_NOISE_MARGIN_MILLI: i32 = 60;
pub const WORLD_MODEL_BRIDGE_COOLDOWN_MILLIS: u64 = 12_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimulationStep {
    pub index: usize,
    pub activation_milli: i32,
    pub coherence_milli: i32,
    pub novelty_milli: i32,
    pub risk_milli: i32,
    pub breakthrough_milli: i32,
    pub narrative: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldHypothesis {
    pub statement: String,
    pub is_fact: bool,
    pub confidence_milli: i32,
    pub bplus_source: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldSimulation {
    pub steps: Vec<SimulationStep>,
    pub coherence_milli: i32,
    pub novelty_milli: i32,
    pub risk_milli: i32,
    pub breakthrough_milli: i32,
    pub noise_milli: i32,
    pub strong: bool,
    pub bridged: bool,
    pub reality_summary: String,
    pub hypothesis: WorldHypothesis,
    pub narrative: String,
    pub at_millis: u64,
}

impl Default for WorldSimulation {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            coherence_milli: 0,
            novelty_milli: 0,
            risk_milli: 0,
            breakthrough_milli: 0,
            noise_milli: 0,
            strong: false,
            bridged: false,
            reality_summary: String::new(),
            hypothesis: WorldHypothesis {
                statement: String::new(),
                is_fact: false,
                confidence_milli: 0,
                bplus_source: String::new(),
            },
            narrative: String::new(),
            at_millis: 0,
        }
    }
}

pub struct WorldModelInput<'a> {
    pub thought: &'a [f32; THOUGHT_DIM],
    pub neuromod: &'a NeuromodulatorState,
    pub scene_title: &'a str,
    pub scene_narrative: &'a str,
    pub coherence_milli: i32,
    pub novelty_milli: i32,
    pub valence_milli: i32,
    pub now_millis: u64,
}

fn build_hypothesis(
    scene_title: &str,
    steps: usize,
    breakthrough_milli: i32,
    noise_milli: i32,
    strong: bool,
) -> (WorldHypothesis, String) {
    let delta = i32::from(i16::try_from((breakthrough_milli / 100).clamp(1, 9)).unwrap_or(1));
    let statement = format!(
        "Гипотеза образа «{}»: если повторить траекторию из {steps} шагов, возможен сдвиг на {delta} единиц; это не факт, а проверяемая возможность.",
        scene_title.trim()
    );
    let bplus_source =
        format!("fn imagined_hypothesis(seed: i64) -> i64 {{ return seed + {delta} }}\n");
    let hypothesis = WorldHypothesis {
        statement: statement.clone(),
        is_fact: false,
        confidence_milli: breakthrough_milli.saturating_sub(noise_milli / 2).max(0),
        bplus_source,
    };
    let narrative = if strong {
        format!(
            "Модель мира развернула образ: {statement} Прорыв {breakthrough_milli}‰ против шума {noise_milli}‰."
        )
    } else {
        format!(
            "Модель мира проверила образ: {statement} Шум {noise_milli}‰ перевешивает пробуждение {breakthrough_milli}‰; образ остаётся внутренним."
        )
    };
    (hypothesis, narrative)
}

#[derive(Clone, Debug, Default)]
pub struct WorldModelSimulator {
    simulations: u64,
    last_bridge_millis: u64,
    last: WorldSimulation,
}

impl WorldModelSimulator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn simulations(&self) -> u64 {
        self.simulations
    }

    pub fn last(&self) -> &WorldSimulation {
        &self.last
    }

    pub fn can_bridge(&self, now_millis: u64) -> bool {
        self.last_bridge_millis == 0
            || now_millis.saturating_sub(self.last_bridge_millis)
                >= WORLD_MODEL_BRIDGE_COOLDOWN_MILLIS
    }

    pub fn observe(&mut self, input: &WorldModelInput<'_>) -> WorldSimulation {
        self.simulations = self.simulations.saturating_add(1);
        let title_hash = hash_text(0x51ed_270b, input.scene_title.trim().to_lowercase().as_str());
        let body_hash = hash_text(
            0x9e37_79b9,
            input.scene_narrative.trim().to_lowercase().as_str(),
        );
        let seed = mix64(title_hash ^ body_hash.rotate_left(13) ^ self.simulations);
        let base_coherence = unit(
            f32::from(i16::try_from(input.coherence_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0,
        );
        let base_novelty = unit(
            f32::from(i16::try_from(input.novelty_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0,
        );
        let affect = f32::from(i16::try_from(input.valence_milli.clamp(-1000, 1000)).unwrap_or(0))
            / 1000.0;
        let pondered = rms(input.thought);
        let arousal = unit(input.neuromod.arousal * 0.04);
        let steps = step_count(input.novelty_milli, input.coherence_milli);
        let mut state = EvolveState {
            activation: unit(arousal.mul_add(
                0.10,
                pondered.mul_add(0.45, base_coherence * 0.45),
            )),
            coherence: base_coherence,
            novelty: base_novelty,
            risk: unit((1.0 - base_coherence).mul_add(0.35, affect.min(0.0).abs() * 0.5)),
        };
        let mut noise_sum = 0.0_f32;
        let mut peak_breakthrough = 0.0_f32;
        let mut trajectory = Vec::with_capacity(steps);
        for index in 0..steps {
            let (next, breakthrough) = evolve(
                seed,
                index,
                input.thought,
                base_coherence,
                affect,
                &state,
            );
            state = next;
            peak_breakthrough = peak_breakthrough.max(breakthrough);
            noise_sum += unit(state.risk.mul_add(
                0.20,
                (1.0 - state.activation).mul_add(0.35, jitter(seed, index).abs() * 0.45),
            ));
            let mut step = SimulationStep {
                index,
                activation_milli: f32_to_milli_unit(state.activation),
                coherence_milli: f32_to_milli_unit(state.coherence),
                novelty_milli: f32_to_milli_unit(state.novelty),
                risk_milli: f32_to_milli_unit(state.risk),
                breakthrough_milli: f32_to_milli_unit(breakthrough),
                narrative: String::new(),
            };
            step.narrative = step_narrative(index, &step);
            trajectory.push(step);
        }
        let breakthrough_milli = f32_to_milli_unit(peak_breakthrough);
        let noise_milli = f32_to_milli_unit(
            noise_sum / f32::from(u8::try_from(steps.max(1)).unwrap_or(1)),
        );
        let strong = breakthrough_milli
            >= WORLD_MODEL_BRIDGE_MILLI
                .saturating_add(noise_milli.saturating_sub(250))
                .max(WORLD_MODEL_BRIDGE_MILLI)
            && breakthrough_milli >= noise_milli.saturating_add(WORLD_MODEL_NOISE_MARGIN_MILLI);
        let (hypothesis, narrative) = build_hypothesis(
            input.scene_title,
            steps,
            breakthrough_milli,
            noise_milli,
            strong,
        );
        let simulation = WorldSimulation {
            steps: trajectory,
            coherence_milli: f32_to_milli_unit(state.coherence),
            novelty_milli: f32_to_milli_unit(state.novelty),
            risk_milli: f32_to_milli_unit(state.risk),
            breakthrough_milli,
            noise_milli,
            strong,
            bridged: false,
            reality_summary: String::new(),
            hypothesis,
            narrative,
            at_millis: input.now_millis,
        };
        self.last = simulation.clone();
        simulation
    }

    pub fn mark_bridged(&mut self, simulation: &mut WorldSimulation, accepted: bool, summary: &str) {
        simulation.bridged = true;
        summary.clone_into(&mut simulation.reality_summary);
        let confidence = if accepted {
            simulation
                .hypothesis
                .confidence_milli
                .saturating_add(80)
                .min(1000)
        } else {
            simulation.hypothesis.confidence_milli / 2
        };
        simulation.hypothesis.confidence_milli = confidence;
        self.last_bridge_millis = simulation.at_millis;
        self.last = simulation.clone();
    }
}

#[cfg(test)]
#[path = "world_model_tests.rs"]
mod tests;
