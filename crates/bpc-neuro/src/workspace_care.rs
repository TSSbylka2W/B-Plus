use crate::agency::Initiative;
use crate::proactive_care::CareSignals;
use crate::workspace_loop::GlobalWorkspace;

impl GlobalWorkspace {
    pub fn proactive_care(&mut self, signals: CareSignals) -> Option<Initiative> {
        let action = self.proactive_care.observe(signals)?;
        Some(self.agency.proactive_care(
            &action.reason,
            action.target,
            action.urgency,
            &action.goal,
        ))
    }

    pub fn proactive_care_actions(&self) -> u32 {
        self.proactive_care.actions()
    }
}
