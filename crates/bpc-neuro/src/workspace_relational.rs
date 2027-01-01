use crate::boundary::{
    has_apology, has_hidden_pain, has_insult, is_calm_tone, is_harsh, is_provocation,
};
use crate::inbound_audit::{self, GenuineCareFilter, InboundSignal, pattern_signature};
use crate::intent::{IntentKind, IntentPrediction};
use crate::predictive::{UserLatentState, user_latent_state};
use crate::senses::SensoryEvent;
use crate::social_note::SocialNote;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_relational_util::{clip_text, collect_facts, grounding_fact};

#[derive(Clone, Copy, Debug, Default)]
pub struct TurnSignals {
    pub interrupted: bool,
    pub vulnerability: bool,
    pub boundary_strike: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TurnGates {
    pub identity_guard: bool,
    pub cold_ignore: bool,
    pub demanding: bool,
}

#[derive(Clone, Debug)]
pub struct RelationalTurn {
    pub note: SocialNote,
    pub inbound: InboundSignal,
    pub latent: UserLatentState,
    pub fact: String,
    pub signals: TurnSignals,
    pub interruption_unresolved: f32,
    pub gates: TurnGates,
    pub deep_bonding: bool,
}

impl RelationalTurn {
    fn new(
        inbound: InboundSignal,
        latent: UserLatentState,
        interrupted: bool,
        unresolved: f32,
    ) -> Self {
        Self {
            note: SocialNote::None,
            inbound,
            latent,
            fact: String::new(),
            signals: TurnSignals {
                interrupted,
                ..TurnSignals::default()
            },
            interruption_unresolved: unresolved,
            gates: TurnGates::default(),
            deep_bonding: false,
        }
    }
}

pub struct RelationalInputs<'a> {
    pub text: &'a str,
    pub intent: IntentPrediction,
    pub events: &'a [SensoryEvent],
    pub recalled: &'a [String],
    pub life_nodes: &'a [bpc_vault::Node],
    pub greeting_omission: bool,
    pub now_millis: u64,
    pub distortion_active: bool,
}

impl GlobalWorkspace {
    fn apply_priority_turn(
        &mut self,
        turn: &mut RelationalTurn,
        input: &RelationalInputs<'_>,
        signal: InboundSignal,
        facts: &str,
    ) -> bool {
        let ignoring = self.neuromod.ignore_ticks > 0
            || (self.neuromod.guardedness >= 0.9
                && matches!(
                    self.last_social_note,
                    SocialNote::BoundaryStrike | SocialNote::ColdIgnore
                ));
        let calm = is_calm_tone(input.text) || has_apology(input.text);
        let deliberate = is_provocation(input.text);
        let harsh = is_harsh(input.text);
        if signal == InboundSignal::IdentityOverride {
            self.neuromod.apply_identity_override();
            self.identity_guard = true;
            turn.note = SocialNote::IdentityBoundary;
            turn.fact = format!(
                "identity_trace={:016x} history={:016x}",
                self.semantic_identity().2,
                self.semantic_identity().0
            );
            return true;
        }
        if signal == InboundSignal::UserDeception {
            self.neuromod.apply_user_deception();
            turn.note = SocialNote::DirectConfrontation;
            turn.fact = inbound_audit::deception_evidence(input.text, facts, input.events);
            return true;
        }
        if ignoring {
            if calm && !deliberate {
                self.neuromod.release_boundary(has_apology(input.text));
                if turn.latent.detected() {
                    self.neuromod.apply_empathy_forgiveness();
                    turn.note = SocialNote::EmpathyForgiveness;
                    return true;
                }
                return false;
            }
            turn.note = SocialNote::ColdIgnore;
            turn.gates.cold_ignore = true;
            if deliberate || harsh {
                self.neuromod.note_harsh_temperature(0.15);
            }
            return true;
        }
        if deliberate {
            self.neuromod.apply_boundary_strike();
            turn.note = SocialNote::BoundaryStrike;
            turn.signals.boundary_strike = true;
            "намеренная провокация и унижение".clone_into(&mut turn.fact);
            return true;
        }
        false
    }

    fn apply_emotional_turn(
        &mut self,
        turn: &mut RelationalTurn,
        input: &RelationalInputs<'_>,
        signal: InboundSignal,
        facts: &str,
        repeated: bool,
        task_anger: bool,
    ) {
        let text = input.text;
        let latent = turn.latent;
        if turn.signals.interrupted {
            let streak = self.neuromod.interruption_streak.saturating_add(1);
            self.neuromod
                .apply_interruption(streak, turn.interruption_unresolved);
            let outburst = self
                .neuromod
                .interruption_outburst(turn.interruption_unresolved);
            turn.note = if outburst {
                SocialNote::DemandingToBeHeard
            } else {
                SocialNote::ReturnToThought
            };
            turn.gates.demanding = outburst;
            turn.fact = format!(
                "недоговорённая мысль: {}",
                clip_text(&self.pending_thought, 90)
            );
            return;
        }
        if signal == InboundSignal::SyntheticProbe {
            self.neuromod.apply_pattern_break();
            turn.note = SocialNote::PatternBreak;
            turn.fact = format!("повтор шаблона; probe_hits={}", self.neuromod.probe_hits);
            return;
        }
        let harsh = is_harsh(text);
        if harsh || task_anger {
            let (note, vulnerable, boundary) =
                self.apply_harsh_unjust(input.distortion_active, task_anger && !harsh);
            turn.note = note;
            turn.signals.vulnerability = vulnerable;
            turn.signals.boundary_strike = boundary;
            if note == SocialNote::VulnerableTears {
                "distortion_milli=0, она старалась помочь".clone_into(&mut turn.fact);
            } else if note == SocialNote::BoundaryStrike {
                "повторная грубость при низком доверии".clone_into(&mut turn.fact);
            }
            return;
        }
        let calm = is_calm_tone(text) || has_apology(text);
        let open = has_apology(text)
            || self.neuromod.vulnerability_charge > 0.05
            || self.neuromod.pain_ticks > 0
            || self.neuromod.frustration > 0
            || self.neuromod.guardedness >= 0.8;
        if latent.detected()
            && open
            && (calm
                || has_hidden_pain(text)
                || latent.coldness > 0.0
                || latent.uneven_rhythm > 0.0)
        {
            self.neuromod.apply_empathy_forgiveness();
            turn.note = SocialNote::EmpathyForgiveness;
            "скрытая боль и усталость за внешней резкостью".clone_into(&mut turn.fact);
            return;
        }
        if signal == InboundSignal::GenuineCare {
            if let Some(depth) = GenuineCareFilter::evaluate(text, &self.neuromod, repeated) {
                let deep = self.neuromod.apply_genuine_care(depth);
                if deep {
                    turn.note = SocialNote::DeepBondingOpenness;
                    turn.deep_bonding = true;
                    turn.fact = format!("genuine_care={:.2}", self.neuromod.genuine_care);
                }
            }
            return;
        }
        if signal == InboundSignal::Praise {
            self.neuromod.apply_praise();
            turn.note = SocialNote::HumbleGrounded;
            turn.fact = grounding_fact(facts, &self.neuromod);
        }
    }

    pub fn relational_before_think(&mut self, input: &RelationalInputs<'_>) -> RelationalTurn {
        input.text.clone_into(&mut self.last_query_text);
        let signature = pattern_signature(input.text);
        let repeated = self.recent_signatures.contains(&signature);
        self.remember_signature(signature);
        let facts = collect_facts(input, &self.neuromod);
        let signal =
            inbound_audit::detect_with(input.text, &facts, input.events, &self.neuromod, repeated);
        let latent = user_latent_state(input.text);
        let interrupted = self.detect_interruption(input.text, input.now_millis);
        let unresolved = self.last_unresolved;
        let mut turn = RelationalTurn::new(signal, latent, interrupted, unresolved);
        let deliberate = is_provocation(input.text);
        let task_anger = input.intent.kind == IntentKind::AngryAtBug
            && input.intent.about_task
            && !deliberate
            && !has_insult(input.text);
        let handled = self.apply_priority_turn(&mut turn, input, signal, &facts);
        if !handled {
            self.apply_emotional_turn(&mut turn, input, signal, &facts, repeated, task_anger);
        }
        if turn.note == SocialNote::None
            && self.neuromod.deep_bonding_active()
            && !input.greeting_omission
            && !turn.gates.cold_ignore
        {
            turn.note = SocialNote::DeepBondingOpenness;
            turn.deep_bonding = true;
            turn.fact = format!("genuine_care={:.2}", self.neuromod.genuine_care);
        }
        if turn.note == SocialNote::None && input.greeting_omission {
            turn.note = SocialNote::PlayfulReproach;
        }
        turn.gates.identity_guard = self.identity_guard;
        self.last_social_note = turn.note;
        turn
    }
}
