use crate::workspace::PlanCandidate;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_plan::execute_plan;
use std::path::Path;

impl GlobalWorkspace {
    pub(crate) fn execute_plans(
        &mut self,
        dialogue: bool,
        execute: bool,
        root: &Path,
        chosen: Option<&PlanCandidate>,
        creator_resonance: f32,
    ) -> bool {
        if dialogue || !execute {
            return false;
        }
        let Some(plan) = chosen else {
            return false;
        };
        if execute_plan(root, plan).is_ok() {
            self.record_outcome_with_resonance(
                plan.expected_success_milli,
                1000,
                creator_resonance,
            );
            true
        } else {
            self.record_failure(1);
            false
        }
    }
}
