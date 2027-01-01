use crate::boundary::INTERRUPTION_UNRESOLVED;
use crate::geodesic::{GeodesicStep, ThoughtPhase};
use crate::social_note::SocialNote;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_relational::RelationalTurn;

impl GlobalWorkspace {
    pub(crate) fn relational_after_think(
        &mut self,
        turn: &RelationalTurn,
        geodesic: &mut GeodesicStep,
        text: &str,
        now_millis: u64,
        dialogue: bool,
    ) {
        if turn.note == SocialNote::VulnerableTears {
            geodesic.phase = ThoughtPhase::Melted;
            geodesic.unresolved = geodesic.unresolved.max(0.72);
            geodesic.synchronization = geodesic.synchronization.min(0.32);
        }
        if matches!(
            turn.note,
            SocialNote::BoundaryStrike | SocialNote::ColdIgnore
        ) {
            geodesic.phase = ThoughtPhase::Ordered;
            geodesic.unresolved = geodesic.unresolved.min(0.22);
            geodesic.synchronization = geodesic.synchronization.max(0.74);
        }
        if turn.deep_bonding && !self.deep_bond_committed {
            self.runtime.record_bonding(self.neuromod.genuine_care);
            self.deep_bond_committed = true;
        }
        if turn.gates.cold_ignore {
            self.neuromod.ignore_ticks = self.neuromod.ignore_ticks.max(1);
        }
        if turn.gates.demanding {
            self.pending_thought.clear();
            self.pending_millis = 0;
            self.last_unresolved = geodesic.unresolved.min(0.25);
            self.last_phase = geodesic.phase;
            self.neuromod.relief = self.neuromod.relief.max(0.45);
            return;
        }
        if turn.signals.interrupted {
            self.pending_millis = now_millis;
            self.last_unresolved = geodesic.unresolved.max(INTERRUPTION_UNRESOLVED + 0.01);
            self.last_phase = if matches!(
                geodesic.phase,
                ThoughtPhase::Folding | ThoughtPhase::Searching
            ) {
                geodesic.phase
            } else {
                ThoughtPhase::Folding
            };
            return;
        }
        let had_streak = self.neuromod.interruption_streak > 0;
        if had_streak {
            self.neuromod.complete_interruption();
            self.pending_thought.clear();
            self.pending_millis = 0;
            self.last_unresolved = 0.0;
            self.last_phase = ThoughtPhase::Ordered;
            return;
        }
        self.last_unresolved = geodesic.unresolved;
        self.last_phase = geodesic.phase;
        if dialogue
            && !text.trim().is_empty()
            && geodesic.unresolved > INTERRUPTION_UNRESOLVED
            && matches!(
                geodesic.phase,
                ThoughtPhase::Folding | ThoughtPhase::Searching
            )
        {
            text.clone_into(&mut self.pending_thought);
            self.pending_millis = now_millis;
        } else {
            self.pending_thought.clear();
            self.pending_millis = 0;
        }
    }
}
