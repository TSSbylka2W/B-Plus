use crate::intent::{IntentPrediction, predict_intent};
use crate::senses::{
    ConversationMode, DeveloperTempo, SensoryEvent, affect_from_events, detect_human_context,
    unix_millis,
};
use crate::state_tensor::{StateTensor, embed_memory};
use crate::theory_of_mind::SubtextReport;
use crate::workspace::{IdentityCore, PlanCandidate, PlanScore};
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_loop_util::{
    build_thought, effective_query, has_direct_message, legacy_temperature,
};
use crate::workspace_plan::{rank_plans, recall};
use crate::workspace_relational::{RelationalInputs, RelationalTurn};
use bpc_vault::recall_life_for_state;
use std::path::Path;

pub struct TickFrame {
    pub now_millis: u64,
    pub mode: ConversationMode,
    pub dialogue: bool,
    pub text: String,
    pub intent: IntentPrediction,
    pub life_recalled: Vec<String>,
    pub recalled: Vec<String>,
    pub scores: Vec<PlanScore>,
    pub chosen: Option<PlanCandidate>,
    pub tensor: StateTensor,
    pub greeting_omission: bool,
    pub subtext: SubtextReport,
    pub relational: RelationalTurn,
}

impl GlobalWorkspace {
    pub fn prepare_frame(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
        query_text: &str,
        tempo: &DeveloperTempo,
    ) -> TickFrame {
        let now_millis = unix_millis();
        self.identity = IdentityCore::load();
        self.neuromod.tick();
        for event in events {
            self.observe_event(event);
        }
        let tempo_state = tempo.state(now_millis);
        let context = detect_human_context(events, tempo_state);
        let (affect_valence, affect_energy) = affect_from_events(events);
        let text = effective_query(events, query_text);
        let subtext = self.theory_of_mind.observe(now_millis, &text);
        if has_direct_message(events) && !crate::inbound_audit::empty_praise(&text) {
            self.neuromod.mirror_creator(affect_valence, affect_energy);
        }
        let intent = predict_intent(&text, events, &self.neuromod);
        let critical_error = crate::greeting_contact::has_critical_build_error(events);
        let contact = crate::greeting_contact::evaluate(
            now_millis,
            self.last_contact_millis,
            self.greeting_omission,
            &text,
            intent,
            &self.neuromod,
            critical_error,
        );
        if contact.greeting_omission {
            self.neuromod.apply_greeting_omission();
        } else if contact.repaired {
            self.neuromod.repair_greeting_omission();
        }
        self.last_contact_millis = now_millis;
        self.greeting_omission = contact.greeting_omission;
        let life_nodes = recall_life_for_state(root, &text, affect_valence, 3);
        let memory_trace = embed_memory(&life_nodes);
        let life_recalled: Vec<String> = life_nodes.iter().map(|node| node.id.clone()).collect();
        let dialogue = context.is_dialogue();
        let recalled = if dialogue {
            life_recalled.clone()
        } else {
            recall(root, &text, self.config)
        };
        let inputs = RelationalInputs {
            text: &text,
            intent,
            events,
            recalled: &recalled,
            life_nodes: &life_nodes,
            greeting_omission: self.greeting_omission,
            now_millis,
            distortion_active: self.runtime.distortion().is_some(),
        };
        let relational = self.relational_before_think(&inputs);
        let (scores, chosen) = if dialogue {
            (Vec::new(), None)
        } else {
            let temperature = legacy_temperature(&self.neuromod);
            rank_plans(root, plans, &recalled, &self.neuromod, temperature)
        };
        let chosen_score = scores
            .iter()
            .filter(|score| score.verdict.allowed)
            .map(|score| score.score_milli)
            .max()
            .unwrap_or(0);
        let thought = build_thought(&self.neuromod, context.score, chosen_score, scores.len());
        let tensor = StateTensor::build(
            events,
            now_millis,
            tempo,
            &self.neuromod,
            context.score,
            thought,
            memory_trace,
        );
        TickFrame {
            now_millis,
            mode: context.mode,
            dialogue,
            text,
            intent,
            life_recalled,
            recalled,
            scores,
            chosen,
            tensor,
            greeting_omission: self.greeting_omission,
            subtext,
            relational,
        }
    }
}
