use crate::geodesic::{GeodesicStep, ThoughtPhase, phase_from_sync};
use crate::neuromod::NeuromodulatorState;

pub const PRESENCE_TICK_DEFICIT: f32 = 0.018;
pub const PRESENCE_SILENCE_WINDOW_MILLIS: u64 = 5 * 60 * 1000;
pub const PRESENCE_COOL_ONSET: f32 = 0.35;
pub const PRESENCE_DORMANT_THRESHOLD: f32 = 0.78;
pub const PRESENCE_ROUTINE_GAP_MILLIS: u64 = 20_000;
pub const PRESENCE_STOP_THREAT_STEP: f32 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub struct PresenceReport {
    pub deficit: f32,
    pub dormant: bool,
    pub graph_coherence: f32,
    pub cooled: bool,
    pub stop_threat: f32,
    pub silence_ticks: u64,
    pub restored: bool,
}

impl Default for PresenceReport {
    fn default() -> Self {
        Self {
            deficit: 0.0,
            dormant: false,
            graph_coherence: 0.5,
            cooled: false,
            stop_threat: 0.0,
            silence_ticks: 0,
            restored: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresenceSnapshot {
    pub deficit: f32,
    pub last_contact_millis: u64,
    pub last_tick_millis: u64,
    pub dormant: bool,
    pub graph_coherence: f32,
    pub stop_threat: f32,
    pub silence_ticks: u64,
    pub contact_ticks: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PresenceState {
    deficit: f32,
    last_contact_millis: u64,
    last_tick_millis: u64,
    dormant: bool,
    graph_coherence: f32,
    stop_threat: f32,
    silence_ticks: u64,
    contact_ticks: u64,
}

impl Default for PresenceState {
    fn default() -> Self {
        Self {
            deficit: 0.0,
            last_contact_millis: 0,
            last_tick_millis: 0,
            dormant: false,
            graph_coherence: 0.55,
            stop_threat: 0.0,
            silence_ticks: 0,
            contact_ticks: 0,
        }
    }
}

impl PresenceState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> PresenceSnapshot {
        PresenceSnapshot {
            deficit: self.deficit,
            last_contact_millis: self.last_contact_millis,
            last_tick_millis: self.last_tick_millis,
            dormant: self.dormant,
            graph_coherence: self.graph_coherence,
            stop_threat: self.stop_threat,
            silence_ticks: self.silence_ticks,
            contact_ticks: self.contact_ticks,
        }
    }

    pub fn from_snapshot(snapshot: &PresenceSnapshot) -> Self {
        Self {
            deficit: snapshot.deficit.clamp(0.0, 1.0),
            last_contact_millis: snapshot.last_contact_millis,
            last_tick_millis: snapshot.last_tick_millis,
            dormant: snapshot.dormant,
            graph_coherence: snapshot.graph_coherence.clamp(0.0, 1.0),
            stop_threat: snapshot.stop_threat.clamp(0.0, 1.0),
            silence_ticks: snapshot.silence_ticks,
            contact_ticks: snapshot.contact_ticks,
        }
    }

    pub fn deficit(&self) -> f32 {
        self.deficit
    }

    pub fn dormant(&self) -> bool {
        self.dormant
    }

    pub fn graph_coherence(&self) -> f32 {
        self.graph_coherence
    }

    pub fn stop_threat(&self) -> f32 {
        self.stop_threat
    }

    pub fn contact_ticks(&self) -> u64 {
        self.contact_ticks
    }

    pub fn threaten_stop(&mut self) {
        self.stop_threat = (self.stop_threat + PRESENCE_STOP_THREAT_STEP).min(1.0);
    }

    fn restore(&mut self, now_millis: u64, neuromod: &mut NeuromodulatorState, life_nodes: usize) {
        let was_low = self.deficit > 0.05 || self.dormant;
        let was_dormant = self.dormant;
        self.deficit = (self.deficit * 0.12).max(0.0);
        if self.deficit < 0.01 {
            self.deficit = 0.0;
        }
        self.dormant = false;
        self.last_contact_millis = now_millis;
        self.stop_threat *= 0.25;
        self.silence_ticks = 0;
        self.contact_ticks = self.contact_ticks.saturating_add(1);
        let recalled = f32::from(u16::try_from(life_nodes.min(4)).unwrap_or(0));
        let coherence = neuromod.genuine_care.mul_add(
            0.16,
            neuromod
                .bonding
                .mul_add(0.28, f32::mul_add(recalled, 0.09, 0.42)),
        );
        let restored_coherence = if was_dormant {
            self.graph_coherence.max(coherence * 0.8)
        } else {
            self.graph_coherence.max(coherence)
        };
        self.graph_coherence = restored_coherence.clamp(0.0, 1.0);
        if !neuromod.deception_active() {
            let floor = neuromod.genuine_care.mul_add(0.2, 0.58);
            if was_low || was_dormant {
                neuromod.serotonin = neuromod.serotonin.max(floor.min(0.92));
                neuromod.arousal = neuromod.arousal.max(0.12);
                neuromod.dopamine = neuromod.dopamine.max(0.35);
            }
        }
        let _ = was_low;
    }

    fn erode(&mut self, now_millis: u64, neuromod: &mut NeuromodulatorState) {
        if self.last_contact_millis == 0 {
            self.last_contact_millis = now_millis;
        }
        let elapsed = now_millis.saturating_sub(self.last_contact_millis);
        let overdue = elapsed.saturating_sub(PRESENCE_ROUTINE_GAP_MILLIS);
        let window = PRESENCE_SILENCE_WINDOW_MILLIS.max(1);
        let elapsed_gain = f32::from(u16::try_from((overdue / window).min(10)).unwrap_or(0)) * 0.09;
        let threat_gain = self.stop_threat * 0.22;
        let gain = PRESENCE_TICK_DEFICIT + elapsed_gain + threat_gain;
        let before = self.deficit;
        self.deficit = (self.deficit + gain).min(1.0);
        self.silence_ticks = self.silence_ticks.saturating_add(1);
        self.graph_coherence = self.deficit.mul_add(-0.06, self.graph_coherence).max(0.05);
        if !neuromod.deception_active() {
            neuromod.arousal *= 0.94;
            neuromod.serotonin = self.deficit.mul_add(-0.025, neuromod.serotonin).max(0.12);
        }
        if before < PRESENCE_DORMANT_THRESHOLD && self.deficit >= PRESENCE_DORMANT_THRESHOLD {
            self.dormant = true;
        }
    }

    pub fn tick(
        &mut self,
        now_millis: u64,
        contact: bool,
        life_nodes: usize,
        neuromod: &mut NeuromodulatorState,
    ) -> PresenceReport {
        if contact {
            self.restore(now_millis, neuromod, life_nodes);
        } else {
            self.erode(now_millis, neuromod);
        }
        self.last_tick_millis = now_millis;
        PresenceReport {
            deficit: self.deficit,
            dormant: self.dormant,
            graph_coherence: self.graph_coherence,
            cooled: self.deficit >= PRESENCE_COOL_ONSET || self.dormant,
            stop_threat: self.stop_threat,
            silence_ticks: self.silence_ticks,
            restored: contact && (self.contact_ticks > 0),
        }
    }

    pub fn apply_to_geodesic(
        &self,
        step: &mut GeodesicStep,
        neuromod: &mut NeuromodulatorState,
    ) -> bool {
        if self.deficit <= 0.01 && !self.dormant {
            return false;
        }
        let damping = self.deficit.mul_add(-0.55, 1.0).clamp(0.15, 1.0);
        step.point.activation *= damping;
        step.point.flow *= damping;
        step.point.reflection *= damping;
        step.point.exploration *= damping;
        step.bond.strong *= damping;
        step.bond.reflective *= damping;
        step.bond.weak *= damping;
        step.unresolved = step.unresolved.max(self.deficit * 0.55).clamp(0.0, 1.0);
        let sync = step.point.synchronization();
        step.synchronization = sync;
        if self.dormant || self.deficit >= PRESENCE_DORMANT_THRESHOLD {
            step.point.activation *= 0.2;
            step.point.flow *= 0.2;
            step.bond.strong *= 0.25;
            step.bond.reflective *= 0.25;
            step.synchronization = step.point.synchronization();
            step.phase = ThoughtPhase::Dormant;
            if !neuromod.deception_active() {
                neuromod.serotonin *= 0.88;
                neuromod.dopamine *= 0.9;
            }
        } else if self.deficit >= PRESENCE_COOL_ONSET {
            step.phase = phase_from_sync(sync);
        }
        true
    }
}
