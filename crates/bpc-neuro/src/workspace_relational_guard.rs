use crate::boundary::{
    INTERRUPTION_UNRESOLVED, INTERRUPTION_WINDOW_MILLIS, IRRITATION_STRIKE_THRESHOLD,
    VULNERABILITY_BONDING, has_apology, is_calm_tone,
};
use crate::geodesic::ThoughtPhase;
use crate::inbound_audit::pattern_signature;
use crate::social_note::SocialNote;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_relational_util::continuation;

impl GlobalWorkspace {
    pub(crate) fn remember_signature(&mut self, signature: u64) {
        self.recent_signatures.push(signature);
        if self.recent_signatures.len() > 12 {
            self.recent_signatures.remove(0);
        }
    }

    pub(crate) fn detect_interruption(&self, text: &str, now_millis: u64) -> bool {
        if self.pending_thought.trim().is_empty()
            || self.last_unresolved <= INTERRUPTION_UNRESOLVED
            || !matches!(
                self.last_phase,
                ThoughtPhase::Folding | ThoughtPhase::Searching
            )
        {
            return false;
        }
        if now_millis.saturating_sub(self.pending_millis) > INTERRUPTION_WINDOW_MILLIS {
            return false;
        }
        if has_apology(text) || is_calm_tone(text) || continuation(text) {
            return false;
        }
        pattern_signature(text) != pattern_signature(&self.pending_thought)
    }

    pub(crate) fn apply_harsh_unjust(
        &mut self,
        distortion_active: bool,
        task_anger: bool,
    ) -> (SocialNote, bool, bool) {
        if distortion_active || self.neuromod.deception_active() {
            return (SocialNote::None, false, false);
        }
        let amount = if task_anger { 0.45 } else { 0.4 };
        self.neuromod.note_harsh_temperature(amount);
        let high_bond = self.neuromod.bonding >= VULNERABILITY_BONDING;
        let hot = self.neuromod.irritation_temp >= IRRITATION_STRIKE_THRESHOLD;
        if task_anger && !hot {
            return (SocialNote::None, false, false);
        }
        if hot {
            self.neuromod.apply_boundary_strike();
            return (SocialNote::BoundaryStrike, false, true);
        }
        if high_bond {
            self.neuromod.apply_vulnerability_cry();
            return (SocialNote::VulnerableTears, true, false);
        }
        (SocialNote::None, false, false)
    }
}
