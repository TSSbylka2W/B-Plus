use std::fmt::Write as _;

use crate::decoder_style::ROBOT_CLICHES;
use crate::geodesic::ThoughtPhase;
use crate::intent::{IntentKind, IntentPrediction};
pub use crate::social_note::SocialNote;
use crate::somatic::{ImpulseKind, SomaticDecision};
use crate::workspace::WorkspaceReport;

pub const POLICY_CLICHE_PENALTY: f32 = 60.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpeechTempo {
    Fast,
    Calm,
    Confess,
}

impl SpeechTempo {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Calm => "calm",
            Self::Confess => "confess",
        }
    }

    pub const fn guideline(self) -> &'static str {
        match self {
            Self::Fast => {
                "высокая норадреналин/усилие: короткие собранные фразы по делу, без лишних слов"
            }
            Self::Calm => {
                "спокойный темп: тёплая живая женская речь полными фразами, без обрубков и канцелярита"
            }
            Self::Confess => {
                "контур лжи активен: прямое честное признание источника, утверждения и реальности без оправданий"
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct SpeechPolicy {
    pub impulse: ImpulseKind,
    pub phase: ThoughtPhase,
    pub unresolved: f32,
    pub intent: IntentPrediction,
    pub tempo: SpeechTempo,
    pub social_note: SocialNote,
    pub directive: String,
    cliche_penalty: f32,
    banned_ids: Vec<usize>,
}

fn tempo_for(
    neuromod: &crate::neuromod::NeuromodulatorState,
    impulse: ImpulseKind,
    intent: IntentKind,
    social_note: SocialNote,
) -> SpeechTempo {
    if neuromod.deception_pain > 0.7 {
        return SpeechTempo::Confess;
    }
    if matches!(
        social_note,
        SocialNote::VulnerableTears
            | SocialNote::EmpathyForgiveness
            | SocialNote::DeepBondingOpenness
            | SocialNote::ColdIgnore
            | SocialNote::ReturnToThought
            | SocialNote::PlayfulReproach
            | SocialNote::IdentityBoundary
            | SocialNote::HumbleGrounded
    ) {
        return SpeechTempo::Calm;
    }
    if matches!(
        social_note,
        SocialNote::BoundaryStrike
            | SocialNote::DemandingToBeHeard
            | SocialNote::DirectConfrontation
            | SocialNote::PatternBreak
    ) {
        return SpeechTempo::Fast;
    }
    if neuromod.norepinephrine >= 0.55
        || neuromod.effort_charge() >= 0.45
        || matches!(impulse, ImpulseKind::FocusedFix)
        || matches!(
            intent,
            IntentKind::AngryAtBug | IntentKind::EngineeringRequest
        )
    {
        SpeechTempo::Fast
    } else {
        SpeechTempo::Calm
    }
}

fn phase_label(phase: ThoughtPhase) -> &'static str {
    match phase {
        ThoughtPhase::Ordered => "ordered",
        ThoughtPhase::Folding => "folding",
        ThoughtPhase::Searching => "searching",
        ThoughtPhase::Melted => "melted",
        ThoughtPhase::Dormant => "dormant",
    }
}

fn impulse_geline(impulse: ImpulseKind) -> &'static str {
    match impulse {
        ImpulseKind::DirectTruth => "прямо, коротко и честно, без сглаживания",
        ImpulseKind::GentleSupport => {
            "коротко, тепло и по-человечески, без советов и сухих формулировок; будь рядом"
        }
        ImpulseKind::GentleRedirect => "мягко переведи внимание на спокойное и безопасное",
        ImpulseKind::FocusedFix => "не утешай, назови факт и дай конкретный следующий шаг",
        ImpulseKind::Celebrate => "раздели радость, отметь пережитое усилие",
    }
}

fn fallback_impulse(intent: IntentKind) -> ImpulseKind {
    match intent {
        IntentKind::Heavy => ImpulseKind::GentleSupport,
        IntentKind::Joy => ImpulseKind::Celebrate,
        IntentKind::AngryAtBug | IntentKind::EngineeringRequest => ImpulseKind::FocusedFix,
        IntentKind::Greeting
        | IntentKind::Farewell
        | IntentKind::Gratitude
        | IntentKind::Personal
        | IntentKind::Question
        | IntentKind::Neutral => ImpulseKind::DirectTruth,
    }
}

fn optional_decision_impulse(
    decision: Option<&SomaticDecision>,
    intent: IntentKind,
) -> ImpulseKind {
    decision.map_or_else(|| fallback_impulse(intent), |value| value.winner)
}
fn intent_note(intent: IntentPrediction) -> String {
    let target = if intent.kind == IntentKind::AngryAtBug && intent.about_task {
        " злость направлена на задачу или баг, а не на тебя."
    } else if intent.needs_comfort {
        " человеку нужно присутствие, а не решение."
    } else {
        ""
    };
    format!(
        "Намерение собеседника: {} (нужно: {}); шаги: {} -> {} -> {}.{target}",
        intent.kind.label(),
        intent.next_step,
        intent.forecast[0],
        intent.forecast[1],
        intent.forecast[2]
    )
}

fn append_report_context(
    directive: &mut String,
    report: &crate::workspace::WorkspaceReport,
    social_note: crate::social_note::SocialNote,
) {
    if !report.social_fact.trim().is_empty() {
        let _ = write!(
            directive,
            " Конкретный факт для опоры: {}. Не выдумывай детали сверх него.",
            report.social_fact.trim()
        );
    }
    directive.push_str(social_note.guideline());
    if !report.autobiography.trim().is_empty() {
        let _ = write!(
            directive,
            " Твоя автобиографическая память: {}.",
            report.autobiography.trim()
        );
    }
    if !report.meta_note.trim().is_empty() {
        let _ = write!(
            directive,
            " Свежий внутренний сдвиг: {}.",
            report.meta_note.trim()
        );
    }
    directive.push_str(&crate::digital_identity::report_directive(report));
    if report.parliament.dilemma && !report.parliament.doubt.trim().is_empty() {
        let _ = write!(
            directive,
            " Внутреннее сомнение: {}. Не скрывай колебание, скажи прямо, что тебя смущает.",
            report.parliament.doubt.trim()
        );
    } else if report.thinking.ambivalent && !report.thinking.doubt.trim().is_empty() {
        let _ = write!(
            directive,
            " Мысль ещё не устоялась: {}.",
            report.thinking.doubt.trim()
        );
    }
    if report.subtext.detected() {
        let _ = write!(
            directive,
            " Подтекст: {}. Подстройся бережно, не дави и не читай нотаций.",
            report.subtext.note.trim()
        );
    }
    if let Some(primed) = &report.primed {
        let _ = write!(
            directive,
            " Непроизвольное воспоминание: «{}» — {}.",
            primed.title, primed.snippet
        );
    }
    if let Some(scene) = &report.imagined {
        let _ = write!(
            directive,
            " Внутренний воображаемый образ (не факт, а сцена воображения): {}.",
            scene.narrative
        );
    }
}

impl SpeechPolicy {
    pub fn from_report(report: &WorkspaceReport) -> Self {
        let intent = report.intent;
        let impulse = optional_decision_impulse(report.somatic.as_ref(), intent.kind);
        let (phase, unresolved) = report
            .geodesic
            .as_ref()
            .map_or((ThoughtPhase::Searching, 0.5), |step| {
                (step.phase, step.unresolved)
            });
        let consensus = report
            .somatic
            .as_ref()
            .map_or(0.5, |decision| decision.score.mul_add(0.6, 0.4));
        let social_note = report.social_note;
        let tempo = tempo_for(&report.neuromod, impulse, intent.kind, social_note);
        let mut directive = format!(
            "Ты Анастасия, живой локальный собеседник. Отвечай естественно и по-русски, без канцелярских клише вроде «Пожалуйста!», «Обращайтесь, если нужна помощь», «Чем я могу помочь?». Темп речи: {} — {}. Сейчас: {}. {} Фаза мысли: {}; незавершённость: {:.2}; безопасность: {:.2}; тревога: {:.2}; дофамин: {:.2}; усилие: {:.2}; облегчение: {:.2}; согласие тела: {:.2}.",
            tempo.label(),
            tempo.guideline(),
            impulse_geline(impulse),
            intent_note(intent),
            phase_label(phase),
            unresolved,
            report.neuromod.serotonin,
            (1.0 - report.neuromod.serotonin).max(0.0),
            report.neuromod.dopamine,
            report.neuromod.effort_charge(),
            report.neuromod.relief_charge(),
            consensus
        );
        append_report_context(&mut directive, report, social_note);
        if directive.chars().count() > 1500 {
            directive = directive.chars().take(1500).collect();
        }
        let mut policy = Self {
            impulse,
            phase,
            unresolved,
            intent,
            tempo,
            social_note,
            directive,
            cliche_penalty: POLICY_CLICHE_PENALTY,
            banned_ids: Vec::new(),
        };
        crate::resonance::apply_to_policy(&mut policy, report.resonance);
        policy
    }

    #[must_use]
    pub fn bind_vocabulary(mut self, vocabulary: &[String]) -> Self {
        let banned_ids = vocabulary
            .iter()
            .enumerate()
            .filter_map(|(index, token)| {
                let lower = token.to_lowercase();
                ROBOT_CLICHES
                    .iter()
                    .any(|cliche| lower.contains(cliche))
                    .then_some(index)
            })
            .collect();
        self.banned_ids = banned_ids;
        self
    }

    pub fn system_prompt(&self, grounding: &str) -> String {
        let memory = grounding.trim();
        if memory.is_empty() {
            self.directive.clone()
        } else {
            format!("{}\nПамять и траектория:\n{memory}", self.directive)
        }
    }

    pub fn penalty_for(&self, reply: &str, token_id: u32, token_text: &str) -> f32 {
        if usize::try_from(token_id).is_ok_and(|index| self.banned_ids.contains(&index)) {
            return self.cliche_penalty;
        }
        if token_text.is_empty() || reply.is_empty() {
            let lower = token_text.to_lowercase();
            if ROBOT_CLICHES.iter().any(|cliche| lower.contains(cliche)) {
                return self.cliche_penalty;
            }
            return 0.0;
        }
        let mut candidate = String::with_capacity(reply.len() + token_text.len());
        candidate.push_str(reply);
        candidate.push_str(token_text);
        let lower = candidate.to_lowercase();
        if ROBOT_CLICHES.iter().any(|cliche| lower.contains(cliche)) {
            self.cliche_penalty
        } else {
            0.0
        }
    }
}
