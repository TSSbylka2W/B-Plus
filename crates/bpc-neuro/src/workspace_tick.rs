use crate::dmn::SpontaneousThought;
use crate::geodesic::GeodesicStep;
use crate::imagination::ImaginedScene;
use crate::liquid_time::LiquidSnapshot;
use crate::mind_systems::tick::MindCycle;
use crate::phenomenal::PhenomenalReport;
use crate::predictive::PredictionError;
use crate::priming::PrimedMemory;
use crate::senses::{DeveloperTempo, SensoryEvent, console_message};
use crate::somatic::SomaticDecision;
use crate::thinking_loop::ThinkingOutcome;
use crate::workspace::WorkspaceReport;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_tick_frame::TickFrame;
use std::path::Path;

pub struct TickStage {
    pub frame: TickFrame,
    pub prediction_error: PredictionError,
    pub geodesic: GeodesicStep,
    pub thinking: ThinkingOutcome,
    pub distortion: Option<crate::semantic_topology::Distortion>,
    pub cycle: MindCycle,
    pub somatic: Option<SomaticDecision>,
    pub executed: bool,
    pub spontaneous: Option<SpontaneousThought>,
    pub liquid: LiquidSnapshot,
    pub primed: Option<PrimedMemory>,
    pub imagined: Option<ImaginedScene>,
    pub phenomenal: PhenomenalReport,
    pub world_model: Option<crate::world_model::WorldSimulation>,
}

impl GlobalWorkspace {
    pub fn step(&mut self, root: &Path, query: &str) -> WorkspaceReport {
        let events = vec![console_message(query)];
        self.run_tick(root, &events, &[], query, false)
    }

    pub fn run_tick(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[crate::workspace::PlanCandidate],
        query_text: &str,
        execute: bool,
    ) -> WorkspaceReport {
        let tempo = DeveloperTempo::new();
        self.run_tick_with_senses(root, events, plans, query_text, execute, &tempo)
    }

    pub fn run_tick_with_senses(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[crate::workspace::PlanCandidate],
        query_text: &str,
        execute: bool,
        tempo: &DeveloperTempo,
    ) -> WorkspaceReport {
        let stage = self.run_tick_stage(root, events, plans, query_text, execute, tempo);
        self.complete_tick(root, stage, events, plans)
    }
}
