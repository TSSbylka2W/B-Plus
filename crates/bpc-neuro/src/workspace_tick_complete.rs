use crate::resonance::{ExternalResonance, ResonanceReport, bind};
use crate::senses::{SensoryEvent, unix_millis};
use crate::workspace::{PlanCandidate, ReportOutcome, ReportSocial, WorkspaceReport};
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_loop_util::{build_contract, has_direct_message};
use crate::workspace_relational_admissibility::apply_relational_admissibility;
use crate::workspace_tick::TickStage;
use crate::workspace_tick_util::{
    AdmissibilityContext, TickContract, build_tick_contract, reality_from_events,
    resolve_admissibility,
};
use std::path::Path;

struct TickCore {
    admissibility: crate::admissibility::AdmissibilitySummary,
    initiative: Option<crate::agency::Initiative>,
    contract: String,
    reality: Option<crate::embodiment::RealityFeedback>,
    resonance: ResonanceReport,
}

impl GlobalWorkspace {
    fn tick_core(
        &mut self,
        stage: &TickStage,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
    ) -> TickCore {
        let frame = &stage.frame;
        let cycle = &stage.cycle;
        let geodesic = &stage.geodesic;
        let distortion = stage.distortion.as_ref();
        let somatic = stage.somatic.as_ref();
        let mut admissibility = resolve_admissibility(&AdmissibilityContext {
            dialogue: frame.dialogue,
            text: &frame.text,
            intent: frame.intent,
            scores: &frame.scores,
            plans,
            distortion,
            somatic,
            geodesic,
            creator_threat_milli: cycle.creator_threat_milli,
        });
        apply_relational_admissibility(
            &mut admissibility,
            &frame.relational,
            self.identity_guard,
            plans,
        );
        Self::apply_mind_admissibility(&mut admissibility, cycle, frame.dialogue);
        let _absorbed = self
            .runtime
            .absorb_admissibility(&admissibility, geodesic.isomer_tag);
        let initiative = self.agency.tick(
            geodesic,
            stage.spontaneous.as_ref(),
            &self.neuromod,
            has_direct_message(events),
            distortion,
        );
        let initiative = self.mind_initiative(initiative, cycle);
        let (history_hash, _, _, losses) = self.runtime.semantic_identity();
        let contract = build_tick_contract(TickContract {
            contract: build_contract(events, &frame.recalled),
            somatic,
            geodesic,
            intent: frame.intent,
            losses,
            history_hash,
            distortion,
            semantic: self.runtime.semantic_state(),
            deception_pain: self.neuromod.deception_pain,
        });
        let reality = reality_from_events(events);
        let resonance: ResonanceReport = bind(
            history_hash,
            somatic.map(|item| item.winner),
            cycle.parliament.winner,
            Some(geodesic),
            frame.relational.note,
            self.neuromod.bonding,
            ExternalResonance {
                resonance_milli: self.external_resonance_milli,
                synchrony_milli: self.external_synchrony_milli,
            },
        );
        TickCore {
            admissibility,
            initiative,
            contract,
            reality,
            resonance,
        }
    }

    pub(crate) fn complete_tick(
        &mut self,
        root: &Path,
        stage: TickStage,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
    ) -> WorkspaceReport {
        let core = self.tick_core(&stage, events, plans);
        let TickStage {
            frame,
            prediction_error,
            geodesic,
            thinking,
            distortion: _,
            cycle,
            somatic,
            executed,
            spontaneous,
            liquid,
            primed,
            imagined,
            phenomenal,
            world_model,
        } = stage;
        self.thought = frame.tensor.thought;
        self.last_tensor = frame.tensor.clone();
        let digital_identity = crate::digital_identity::DigitalIdentity::observe(
            &self.neuromod,
            &cycle.body,
            &cycle.presence,
            &self.runtime.semantic_state(),
        );
        let mut report = WorkspaceReport {
            identity: self.identity.clone(),
            mode: frame.mode,
            recalled: frame.recalled,
            life_recalled: frame.life_recalled,
            contract: core.contract,
            scores: frame.scores,
            chosen: frame.chosen,
            outcome: ReportOutcome {
                executed,
                burst: self.neuromod.is_burst(),
                pain: self.neuromod.is_pain(),
            },
            neuromod: self.neuromod,
            state_tensor: frame.tensor,
            somatic,
            prediction_error: (prediction_error.magnitude > 0.0).then_some(prediction_error),
            spontaneous,
            geodesic: Some(geodesic),
            admissibility: core.admissibility,
            intent: frame.intent,
            semantic: self.runtime.semantic_state(),
            thinking,
            initiative: core.initiative,
            reality: core.reality,
            social_note: frame.relational.note,
            social_fact: frame.relational.fact.clone(),
            inbound_signal: frame.relational.inbound,
            latent: frame.relational.latent,
            subtext: frame.subtext,
            primed,
            imagined,
            social: ReportSocial {
                greeting_omission: frame.greeting_omission,
                interrupted: frame.relational.signals.interrupted,
                identity_guard: self.identity_guard,
            },
            deep_bonding: self.deep_bond_committed,
            parliament: cycle.parliament,
            presence: cycle.presence,
            resource: cycle.resource,
            memory_loss: cycle.loss,
            liquid,
            resonance: core.resonance,
            autobiography: self.meta_observer.self_model.summary(),
            meta_note: String::new(),
            body: cycle.body,
            phenomenal,
            digital_identity,
            stagnation: cycle.stagnation,
            world_model,
        };
        self.attach_meta(&mut report, root);
        report
    }

    fn attach_meta(&mut self, report: &mut WorkspaceReport, root: &Path) {
        let primed = report.primed.as_ref().map_or_default(|item| {
            format!(
                "непроизвольно вспомнилось: «{}» — {}",
                item.title, item.snippet
            )
        });
        if let Some(chapter) =
            self.meta_observer
                .observe_and_compress(report, unix_millis(), Some(root))
        {
            report.meta_note = format!("{}: {}", chapter.title, chapter.summary);
        }
        if report.meta_note.is_empty() {
            report.meta_note = primed;
        }
        if report.meta_note.is_empty()
            && let Some(scene) = &report.imagined
        {
            report.meta_note = format!("воображение: {}", scene.narrative);
        }
        report.autobiography = self.meta_observer.self_model.summary();
    }
}
