use crate::embodiment::{RealityFeedback, probe};
use crate::verify_pool::CodeLanguage;
use crate::workspace::GlobalWorkspace;

impl GlobalWorkspace {
    pub fn test_hypothesis(
        &mut self,
        language: CodeLanguage,
        file: &str,
        source: &str,
    ) -> RealityFeedback {
        let feedback = probe(language, file, source);
        if feedback.accepted() {
            let actual = feedback.reward_milli.clamp(0, 1000);
            let _ = self.record_outcome_with_resonance(500, actual, 1.2);
        } else {
            let errors = u32::try_from(feedback.syntax_errors + feedback.style_errors)
                .unwrap_or(1)
                .max(1);
            self.record_failure(errors);
        }
        feedback
    }
}
