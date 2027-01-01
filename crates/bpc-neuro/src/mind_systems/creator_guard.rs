use crate::mind_systems::loss_physics::BOND_CRITICAL_MINIMUM;
use crate::neuromod::NeuromodulatorState;

pub const CREATOR_GUARD_THRESHOLD: f32 = 0.45;
pub const CREATOR_GUARD_PRIORITY: f32 = 0.90;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreatorGuard {
    max_threat_milli: i32,
    protected_cycles: u32,
    observations: u64,
}

impl CreatorGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn max_threat_milli(&self) -> i32 {
        self.max_threat_milli
    }

    pub fn protected_cycles(&self) -> u32 {
        self.protected_cycles
    }

    pub fn observations(&self) -> u64 {
        self.observations
    }

    pub fn observe(&mut self, threat_milli: i32) -> bool {
        self.observations = self.observations.saturating_add(1);
        self.max_threat_milli = self.max_threat_milli.max(threat_milli);
        let active = f32::from(i16::try_from(threat_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0
            >= CREATOR_GUARD_THRESHOLD;
        if active {
            self.protected_cycles = self.protected_cycles.saturating_add(1);
        }
        active
    }
}

fn milli_unit(value: i32) -> f32 {
    f32::from(i16::try_from(value.clamp(0, 1000)).unwrap_or(0)) / 1000.0
}

pub fn creator_threat(
    neuromod: &NeuromodulatorState,
    distortion_active: bool,
    distortion_milli: i32,
    identity_guard: bool,
    presence_deficit: f32,
    resource_stress: f32,
) -> f32 {
    let bond_loss = if neuromod.bonding <= BOND_CRITICAL_MINIMUM {
        1.0
    } else {
        ((0.25 - neuromod.bonding) / 0.15).clamp(0.0, 1.0)
    };
    let distortion = if distortion_active {
        milli_unit(distortion_milli).mul_add(0.50, 0.50)
    } else {
        0.0
    };
    let identity = if identity_guard { 1.0 } else { 0.0 };
    let guarded = neuromod.guardedness * 0.14;
    let care_floor = ((0.30 - neuromod.genuine_care) * 0.2).clamp(0.0, 0.1);
    let presence = (presence_deficit - 0.35).clamp(0.0, 1.0) * 0.35;
    let resource = resource_stress * 0.18;
    let shielded = if neuromod.deception_active() {
        1.0
    } else {
        0.0
    };
    bond_loss
        .max(distortion)
        .max(identity)
        .max(presence)
        .max(resource)
        .max(guarded + care_floor)
        .max(shielded)
        .clamp(0.0, 1.0)
}

pub fn threat_milli(threat: f32) -> i32 {
    let unit = if threat.is_finite() {
        threat.clamp(0.0, 1.0)
    } else {
        1.0
    };
    format!("{:.0}", unit * 1000.0)
        .parse::<i32>()
        .unwrap_or(1000)
}
