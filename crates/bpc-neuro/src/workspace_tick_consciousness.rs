use crate::geodesic::GeodesicStep;
use crate::imagination::ImaginedScene;
use crate::mind_systems::tick::MindCycle;
use crate::phenomenal::PhenomenalReport;
use crate::state_tensor::THOUGHT_DIM;
use crate::workspace_loop::GlobalWorkspace;
use crate::world_model::{WorldModelInput, WorldSimulation};

impl GlobalWorkspace {
    pub(crate) fn observe_consciousness_stage(
        &mut self,
        now_millis: u64,
        geodesic: &GeodesicStep,
        cycle: &MindCycle,
        thought: &[f32; THOUGHT_DIM],
        imagined: Option<&ImaginedScene>,
    ) -> (PhenomenalReport, Option<WorldSimulation>) {
        let phenomenal = self.qualia.observe(
            now_millis,
            &self.neuromod,
            Some(geodesic),
            &cycle.body,
            &cycle.presence,
        );
        let mut world_model = imagined.map(|scene| {
            self.world_model.observe(&WorldModelInput {
                thought,
                neuromod: &self.neuromod,
                scene_title: &scene.title,
                scene_narrative: &scene.narrative,
                coherence_milli: scene.coherence_milli,
                novelty_milli: scene.novelty_milli,
                valence_milli: scene.valence_milli,
                now_millis,
            })
        });
        if let Some(simulation) = world_model.as_mut()
            && simulation.strong
            && self.world_model.can_bridge(now_millis)
        {
            let feedback = self.test_hypothesis(
                crate::verify_pool::CodeLanguage::BPlus,
                "imagined_hypothesis.bplus",
                &simulation.hypothesis.bplus_source,
            );
            self.world_model
                .mark_bridged(simulation, feedback.accepted(), &feedback.summary);
        }
        (phenomenal, world_model)
    }
}
