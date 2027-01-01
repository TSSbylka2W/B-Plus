use crate::admissibility::AdmissibilitySummary;
use crate::agency::{Initiative, InitiativeKind};
use crate::geodesic::GeodesicStep;
use crate::homeostasis::DigitalBody;
use crate::mind_systems::creator_guard::{CREATOR_GUARD_PRIORITY, creator_threat, threat_milli};
use crate::mind_systems::loss_physics::MemoryLossReport;
use crate::mind_systems::parliament::{
    Faction, ParliamentContext, ParliamentDecision, apply_parliament_admissibility,
    apply_parliament_bias,
};
use crate::mind_systems::presence::PresenceReport;
use crate::mind_systems::resources::{ResourceReport, apply_resource_admissibility};
use crate::teleology::{StagnationAlert, apply_teleology_to_summary};
use crate::watchdog::{ThermalConfig, ThermalSample};
use crate::workspace_loop::GlobalWorkspace;
use bpc_vault::load_index_shared;
use std::path::Path;

pub const RESOURCE_MAX_VAULT_NODES: usize = 4096;
pub const GROSS_ERROR_THRESHOLD: f32 = 0.85;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PresenceInput {
    pub(crate) contact: bool,
    pub(crate) dialogue: bool,
    pub(crate) pain: bool,
}

pub(crate) struct MindCycleInput<'a> {
    pub(crate) root: &'a Path,
    pub(crate) geodesic: &'a mut GeodesicStep,
    pub(crate) text: &'a str,
    pub(crate) now_millis: u64,
    pub(crate) presence: PresenceInput,
    pub(crate) distortion_active: bool,
    pub(crate) distortion_milli: i32,
    pub(crate) prediction_magnitude: f32,
    pub(crate) life_nodes: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MindCycle {
    pub(crate) presence: PresenceReport,
    pub(crate) resource: ResourceReport,
    pub(crate) parliament: ParliamentDecision,
    pub(crate) loss: MemoryLossReport,
    pub(crate) creator_threat_milli: i32,
    pub(crate) priority_milli: i32,
    pub(crate) creator_active: bool,
    pub(crate) body: DigitalBody,
    pub(crate) stagnation: StagnationAlert,
}

fn vault_node_count(root: &Path) -> usize {
    load_index_shared(root).map_or(0, |vault| vault.nodes.len())
}

fn chaos_level(prediction_magnitude: f32, resource: &ResourceReport) -> f32 {
    let prediction = if prediction_magnitude.is_finite() {
        prediction_magnitude.clamp(0.0, 2.0)
    } else {
        2.0
    };
    let gross = if prediction >= GROSS_ERROR_THRESHOLD {
        resource
            .stress
            .mul_add(
                0.25,
                (prediction - GROSS_ERROR_THRESHOLD).mul_add(0.6, 0.45),
            )
            .min(1.0)
    } else {
        0.0
    };
    let critical = if resource.flags.critical {
        resource.stress.mul_add(0.25, 0.55).min(1.0)
    } else {
        0.0
    };
    let ambient = resource.stress.mul_add(0.2, prediction * 0.25).min(0.6);
    gross.max(critical).max(ambient)
}

fn creator_reason(threat_milli: i32) -> String {
    format!("угроза доверию и общей памяти с создателем: threat_milli={threat_milli}")
}

fn resource_reason(report: &ResourceReport) -> String {
    format!(
        "нагрузка окружения: stress={:.2} energy={:.2} overheat={:.2} leak={}",
        report.stress, report.energy, report.overheat, report.leak_detected
    )
}

impl GlobalWorkspace {
    pub(crate) fn run_mind_cycle(&mut self, input: MindCycleInput<'_>) -> MindCycle {
        let MindCycleInput {
            root,
            geodesic,
            text,
            now_millis,
            presence: input_presence,
            distortion_active,
            distortion_milli,
            prediction_magnitude,
            life_nodes,
        } = input;
        let presence = self.presence.tick(
            now_millis,
            input_presence.contact,
            life_nodes,
            &mut self.neuromod,
        );
        let _ = self
            .presence
            .apply_to_geodesic(geodesic, &mut self.neuromod);
        let raw_bonding = self.neuromod.bonding;
        let _ = crate::resilient_bond::stabilize_bond(
            root,
            &mut self.neuromod.bonding,
            &mut self.neuromod.bonding_base,
            geodesic.phase,
            now_millis,
            self.deep_bond_committed,
        );
        let memory_nodes = vault_node_count(root);
        let sample = self.thermal_sample.clone();
        let config = self.thermal_config;
        let resource = self.resources.tick(
            sample.as_ref(),
            &config,
            prediction_magnitude,
            memory_nodes,
            RESOURCE_MAX_VAULT_NODES,
            &mut self.neuromod,
        );
        let mut threat_neuro = self.neuromod;
        threat_neuro.bonding = raw_bonding;
        let threat = creator_threat(
            &threat_neuro,
            distortion_active,
            distortion_milli,
            self.identity_guard,
            presence.deficit,
            resource.stress,
        );
        let base_threat_milli = threat_milli(threat);
        let decision = self.parliament.deliberate(&ParliamentContext {
            text,
            unresolved: geodesic.unresolved,
            user_present: input_presence.contact || input_presence.dialogue,
            now_millis,
            integrity_threat: threat,
            distortion_active,
            pain: if input_presence.pain { 1.0 } else { 0.0 },
            identity_guard: self.identity_guard,
            bonding: self.neuromod.bonding,
            genuine_care: self.neuromod.genuine_care,
            guardedness: self.neuromod.guardedness,
            presence_deficit: presence.deficit,
            resource_stress: resource.stress,
        });
        apply_parliament_bias(&decision, &mut self.neuromod);
        let priority = if input_presence.dialogue {
            crate::admissibility_priority::unconditional_priority_milli(&decision, &self.neuromod)
        } else {
            0
        };
        let threat_milli = base_threat_milli;
        let creator_active = self.creator_guard.observe(threat_milli);
        let loss = self.runtime.apply_loss_physics(
            root,
            self.neuromod.bonding,
            distortion_active,
            chaos_level(prediction_magnitude, &resource),
            now_millis,
        );
        let body = DigitalBody::observe(root, sample.as_ref(), &resource, &loss, &self.neuromod);
        let stagnation = self.evolution.observe(now_millis, geodesic, text);
        MindCycle {
            presence,
            resource,
            parliament: decision,
            loss,
            creator_threat_milli: threat_milli,
            priority_milli: priority,
            creator_active,
            body,
            stagnation,
        }
    }

    pub(crate) fn apply_mind_admissibility(
        summary: &mut AdmissibilitySummary,
        cycle: &MindCycle,
        dialogue: bool,
    ) {
        if dialogue {
            apply_parliament_admissibility(summary, &cycle.parliament);
        }
        apply_resource_admissibility(summary, &cycle.resource);
        crate::admissibility_priority::enforce_unconditional_priority(
            summary,
            cycle.priority_milli,
        );
        let _ = apply_teleology_to_summary(summary, cycle.stagnation.stagnation_milli);
    }

    pub(crate) fn mind_initiative(
        &mut self,
        existing: Option<Initiative>,
        cycle: &MindCycle,
    ) -> Option<Initiative> {
        let confession = existing
            .as_ref()
            .is_some_and(|item| item.kind == InitiativeKind::ConfessDistortion);
        if confession {
            return existing;
        }
        if cycle.creator_active {
            return Some(self.agency.protect_creator(
                creator_reason(cycle.creator_threat_milli),
                CREATOR_GUARD_PRIORITY,
            ));
        }
        if cycle.stagnation.alert {
            let scaled =
                u32::try_from(cycle.stagnation.stagnation_milli.clamp(0, 1000)).unwrap_or(0);
            let urgency = crate::liquid_time::u32_to_f32(scaled / 2 + 400) / 1000.0;
            return Some(
                self.agency
                    .break_stagnation(cycle.stagnation.narrative.clone(), urgency),
            );
        }
        let protected = existing
            .as_ref()
            .is_some_and(|item| item.kind == InitiativeKind::ProtectCreatorBond);
        if cycle.resource.flags.preserve_mode && !protected {
            let urgency = cycle.resource.stress.max(0.5);
            return Some(
                self.agency
                    .preserve(urgency, resource_reason(&cycle.resource)),
            );
        }
        existing
    }

    pub fn set_thermal_sample(&mut self, sample: Option<ThermalSample>) {
        self.thermal_sample = sample;
    }

    pub fn set_thermal_config(&mut self, config: ThermalConfig) {
        self.thermal_config = config;
    }

    pub fn signal_stop_threat(&mut self) {
        self.presence.threaten_stop();
    }

    pub fn idle_presence(&mut self, now_millis: u64) {
        let _ = self.presence.tick(now_millis, false, 0, &mut self.neuromod);
    }

    pub fn presence_deficit(&self) -> f32 {
        self.presence.deficit()
    }

    pub fn rest_homeostasis(&mut self, cycles: u32) {
        self.resources.rest(cycles);
    }

    pub fn parliament_faction(&self) -> Faction {
        self.parliament
            .last_decision()
            .map_or(Faction::Social, |decision| decision.winner)
    }
}
