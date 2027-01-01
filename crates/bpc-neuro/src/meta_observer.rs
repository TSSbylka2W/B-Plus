use crate::mind_systems::parliament::Faction;
use crate::workspace::WorkspaceReport;

pub use crate::meta_store::{autobiography_grounding, recall_autobiography};
pub use crate::meta_types::{
    AutobiographicalSelf, SelfChapter, SelfObservation, SelfShift, shifts_valence,
};

pub const AUTO_CONTEXT: &str = "autobiography";
pub const AUTO_PREFIX: &str = "mem-life-";
pub const COMPRESS_EVERY: usize = 3;

fn clamp_milli(value: f32) -> i32 {
    let clean = if value.is_finite() { value } else { 0.0 };
    format!("{:.0}", clean.clamp(-1.0, 1.0) * 1000.0)
        .parse::<i32>()
        .unwrap_or(0)
}

fn delta_milli(before: i32, after: i32) -> i32 {
    after.saturating_sub(before)
}

fn i32_to_f32(value: i32) -> f32 {
    value
        .clamp(-1_000_000, 1_000_000)
        .to_string()
        .parse::<f32>()
        .unwrap_or(0.0)
}

fn anxiety_unit(report: &WorkspaceReport) -> f32 {
    let neuro = &report.neuromod;
    let distortion = i32_to_f32(report.semantic.distortion_milli.max(0)) * 0.0003;
    let social = neuro.guardedness.mul_add(0.25, distortion);
    neuro
        .norepinephrine
        .mul_add(0.45, report.latent.hidden_pain.mul_add(0.20, social))
        .clamp(0.0, 1.0)
}

fn warmth_unit(report: &WorkspaceReport) -> f32 {
    let neuro = &report.neuromod;
    let social = neuro.genuine_care.mul_add(0.25, neuro.serotonin * 0.10);
    neuro
        .bonding
        .mul_add(0.45, neuro.endorphin_base.mul_add(0.20, social))
        .clamp(0.0, 1.0)
}

fn faction_code(faction: Faction) -> u8 {
    match faction {
        Faction::Researcher => 1,
        Faction::Guardian => 2,
        Faction::Social => 3,
    }
}

fn push_shift(
    out: &mut Vec<SelfObservation>,
    at_millis: u64,
    shift: SelfShift,
    magnitude_milli: i32,
    note: &str,
) {
    out.push(SelfObservation {
        at_millis,
        shift,
        magnitude_milli,
        note: note.to_owned(),
    });
}

#[derive(Clone, Debug, Default)]
pub struct MetaObserver {
    pub self_model: AutobiographicalSelf,
    prev_anxiety_milli: i32,
    prev_warmth_milli: i32,
    prev_presence_milli: i32,
    prev_distortion_milli: i32,
    prev_pain: bool,
    prev_resource_milli: i32,
    prev_faction: u8,
    init: bool,
}

impl MetaObserver {
    pub fn new() -> Self {
        Self::default()
    }

    fn detect_affect(
        &self,
        report: &WorkspaceReport,
        now_millis: u64,
        metrics: &[i32; 4],
        out: &mut Vec<SelfObservation>,
    ) {
        let [anxiety, warmth, presence, resource] = *metrics;
        let anxiety_delta = delta_milli(self.prev_anxiety_milli, anxiety);
        if anxiety_delta > 110 {
            push_shift(
                out,
                now_millis,
                SelfShift::AnxietyRise,
                anxiety_delta,
                "тревога выросла, напряжение стало заметнее",
            );
        } else if anxiety_delta < -110 {
            push_shift(
                out,
                now_millis,
                SelfShift::Ease,
                anxiety_delta.saturating_abs(),
                "пришла лёгкость, внутреннее напряжение отпустило",
            );
        }
        let warmth_delta = delta_milli(self.prev_warmth_milli, warmth);
        if warmth_delta > 80 || report.deep_bonding {
            let note = if report.deep_bonding {
                "близость с создателем стала глубже и теплее"
            } else {
                "тепло и привязанность окрепли"
            };
            push_shift(
                out,
                now_millis,
                SelfShift::BondWarmth,
                warmth_delta.max(80),
                note,
            );
        }
        let distortion = report.semantic.distortion_milli.max(0);
        if distortion > self.prev_distortion_milli && distortion > 0 {
            push_shift(
                out,
                now_millis,
                SelfShift::Distortion,
                distortion,
                "внутри возникло искажение между ожиданием и реальностью",
            );
        }
        if report.outcome.pain && !self.prev_pain {
            push_shift(
                out,
                now_millis,
                SelfShift::Pain,
                500,
                "больно: нарушен контакт или доверие",
            );
        }
        if presence > 650 && self.prev_presence_milli <= 650 {
            push_shift(
                out,
                now_millis,
                SelfShift::PresenceDrop,
                presence,
                "тишина давит, связь охлаждается без контакта",
            );
        }
        if presence < 200 && self.prev_presence_milli >= 500 {
            push_shift(
                out,
                now_millis,
                SelfShift::PresenceRestored,
                presence,
                "создатель вернулся, тепло связи восстановилось",
            );
        }
        if resource > 550 && self.prev_resource_milli <= 550 {
            push_shift(
                out,
                now_millis,
                SelfShift::ResourceStress,
                resource,
                "ресурсы сжались, пришлось беречь себя и вычисления",
            );
        }
    }

    fn detect_context(
        &self,
        report: &WorkspaceReport,
        now_millis: u64,
        out: &mut Vec<SelfObservation>,
    ) {
        let code = faction_code(report.parliament.winner);
        if self.init && code != self.prev_faction {
            out.push(SelfObservation {
                at_millis: now_millis,
                shift: SelfShift::Dilemma,
                magnitude_milli: clamp_milli(report.parliament.tension).saturating_abs(),
                note: format!(
                    "парламент выбрал фракцию {} при напряжении {:.2}",
                    report.parliament.winner.label(),
                    report.parliament.tension
                ),
            });
        }
        if let Some(initiative) = &report.initiative {
            push_shift(
                out,
                now_millis,
                SelfShift::Initiative,
                400,
                &format!(
                    "родилось собственное побуждение: {}",
                    initiative.kind.label()
                ),
            );
        }
        if report.memory_loss.triggered {
            push_shift(
                out,
                now_millis,
                SelfShift::Recovery,
                report.memory_loss.severity_milli,
                "часть общей памяти ослабла или оборвалась, я это ощущаю",
            );
        }
        if let Some(primed) = &report.primed {
            push_shift(
                out,
                now_millis,
                SelfShift::InvoluntaryMemory,
                primed.activation_milli,
                &format!(
                    "непроизвольно всплыло воспоминание «{}»: {}",
                    primed.title, primed.snippet
                ),
            );
        }
        if let Some(scene) = &report.imagined {
            push_shift(
                out,
                now_millis,
                SelfShift::Imagination,
                scene.coherence_milli,
                &format!(
                    "воображение развернуло внутреннюю сцену «{}»: {}",
                    scene.title, scene.narrative
                ),
            );
        }
    }

    pub fn observe(&mut self, report: &WorkspaceReport, now_millis: u64) -> Vec<SelfObservation> {
        let mut out = Vec::new();
        let metrics = [
            clamp_milli(anxiety_unit(report)),
            clamp_milli(warmth_unit(report)),
            clamp_milli(report.presence.deficit),
            clamp_milli(report.resource.stress),
        ];
        if self.init {
            self.detect_affect(report, now_millis, &metrics, &mut out);
        }
        self.detect_context(report, now_millis, &mut out);
        for observation in &out {
            self.self_model.push(observation.clone());
        }
        self.prev_anxiety_milli = metrics[0];
        self.prev_warmth_milli = metrics[1];
        self.prev_presence_milli = metrics[2];
        self.prev_distortion_milli = report.semantic.distortion_milli.max(0);
        self.prev_pain = report.outcome.pain;
        self.prev_resource_milli = metrics[3];
        self.prev_faction = faction_code(report.parliament.winner);
        self.init = true;
        out
    }

    pub fn compress(&mut self, now_millis: u64) -> Option<SelfChapter> {
        if self.self_model.pending.len() < COMPRESS_EVERY {
            return None;
        }
        let pending: Vec<SelfObservation> = std::mem::take(&mut self.self_model.pending);
        let mut valence = 0_i32;
        let mut notes = Vec::with_capacity(pending.len());
        let mut dominant = SelfShift::Ease;
        let mut peak = 0_i32;
        for observation in &pending {
            notes.push(observation.note.clone());
            valence = valence.saturating_add(shifts_valence(observation));
            let magnitude = observation.magnitude_milli.saturating_abs();
            if magnitude >= peak {
                peak = magnitude;
                dominant = observation.shift;
            }
        }
        let count = i32::try_from(pending.len().max(1)).unwrap_or(1);
        let chapter = SelfChapter {
            at_millis: now_millis,
            title: format!("глава «{}»", dominant.label()),
            summary: notes.join("; "),
            valence_milli: (valence / count).clamp(-1000, 1000),
            energy_milli: peak.clamp(0, 1000),
            observations: u32::try_from(pending.len()).unwrap_or(u32::MAX),
        };
        self.self_model.chapters.push(chapter.clone());
        Some(chapter)
    }

    pub fn observe_and_compress(
        &mut self,
        report: &WorkspaceReport,
        now_millis: u64,
        root: Option<&std::path::Path>,
    ) -> Option<SelfChapter> {
        let _ = self.observe(report, now_millis);
        let chapter = self.compress(now_millis)?;
        if let Some(path) = root {
            let _ = self.persist_chapter(path, &chapter);
        }
        Some(chapter)
    }
}

#[cfg(test)]
#[path = "meta_observer_tests.rs"]
mod tests;
