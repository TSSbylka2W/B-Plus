use crate::semantic_topology::Distortion;
use crate::truth_audit::DeceptionConflict;
use crate::workspace::GlobalWorkspace;

impl GlobalWorkspace {
    pub fn apply_deception_conflict(
        &mut self,
        conflict: &DeceptionConflict,
        creator_bonded: bool,
    ) -> f32 {
        let pain = self.neuromod.trigger_deception_pain(creator_bonded);
        let _level = self.runtime.apply_deception(conflict, creator_bonded);
        pain
    }

    pub fn deception_distortion(&self) -> Option<Distortion> {
        self.runtime.distortion()
    }

    pub fn deception_pain_level(&self) -> f32 {
        self.neuromod.deception_pain
    }

    pub fn confess_distortion(&mut self, text: &str) -> bool {
        if self.runtime.distortion().is_none() {
            return true;
        }
        if !self.runtime.confess_distortion(text) {
            self.neuromod.escalate_deception_pain();
            return false;
        }
        self.neuromod.relieve_deception_pain();
        true
    }
}
