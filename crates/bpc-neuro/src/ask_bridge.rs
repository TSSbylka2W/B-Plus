use crate::brain_ask_ops::vault_context;
use crate::geodesic::ThoughtPhase;
use crate::speech_policy::SpeechPolicy;
use crate::state_conditioning::state_line;
use crate::trajectory::{load_workspace, save_workspace};
use crate::truth_audit::{AnswerProvenance, DeceptionConflict, audit_answer};
use crate::workspace::WorkspaceReport;
use crate::workspace_loop::GlobalWorkspace;
use bpc_vault::Node;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct PreparedAsk {
    pub report: WorkspaceReport,
    pub policy: SpeechPolicy,
    pub system_prompt: String,
    pub grounding: String,
    pub vault_nodes: usize,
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

fn node_line(node: &Node) -> String {
    let body: String = node.body.chars().take(180).collect();
    format!("memory: {} | {}\n", node.title, body.replace('\n', " "))
}

use crate::ask_context::{is_code_talk, is_technical_node};

fn append_state(grounding: &mut String, report: &WorkspaceReport) {
    if let Some(step) = &report.geodesic {
        let _ = writeln!(
            grounding,
            "geodesic: phase={} unresolved={:.2} isomer={:016x} energy={:.2}",
            phase_label(step.phase),
            step.unresolved,
            step.isomer_tag,
            step.energy
        );
    }
    let _ = writeln!(
        grounding,
        "identity: history={:016x} topology={:016x} trace={:016x} losses={} generation={}",
        report.semantic.history_hash,
        report.semantic.topology_hash,
        report.semantic.identity_trace,
        report.semantic.total_losses,
        report.semantic.generation
    );
    let _ = writeln!(
        grounding,
        "{}",
        state_line(&report.state_tensor, &report.neuromod)
    );
    let _ = writeln!(
        grounding,
        "playful_reproach={} social_note={} inbound={} interrupted={} identity_guard={} deep_bonding={}",
        report.social.greeting_omission,
        report.social_note.label(),
        report.inbound_signal.label(),
        report.social.interrupted,
        report.social.identity_guard,
        report.deep_bonding
    );
    if !report.social_fact.trim().is_empty() {
        let _ = writeln!(grounding, "social_fact: {}", report.social_fact.trim());
    }
    let _ = writeln!(
        grounding,
        "latent: pain={:.2} fatigue={:.2} coldness={:.2} uneven={:.2}",
        report.latent.hidden_pain,
        report.latent.fatigue,
        report.latent.coldness,
        report.latent.uneven_rhythm
    );
    let _ = writeln!(
        grounding,
        "relational: irritation_temp={:.2} vulnerability={:.2} guardedness={:.2} care={:.2} bonding_base={:.2} endorphin_base={:.2} ignore_ticks={} interruptions={}",
        report.neuromod.irritation_temp,
        report.neuromod.vulnerability_charge,
        report.neuromod.guardedness,
        report.neuromod.genuine_care,
        report.neuromod.bonding_base,
        report.neuromod.endorphin_base,
        report.neuromod.ignore_ticks,
        report.neuromod.interruption_streak
    );
    append_dynamics(grounding, report);
}

fn append_dynamics(grounding: &mut String, report: &WorkspaceReport) {
    if let Some(thought) = &report.spontaneous {
        let _ = writeln!(grounding, "dmn[{}]: {}", thought.kind.label(), thought.text);
    }
    if let Some(initiative) = &report.initiative {
        let _ = writeln!(
            grounding,
            "initiative[{}]: {}",
            initiative.kind.label(),
            initiative.action
        );
    }
    if let Some(record) = &report.semantic.distortion {
        let _ = writeln!(
            grounding,
            "distortion_milli={} source={} claim={} reality={} deception_pain={:.2}",
            report.semantic.distortion_milli,
            record.source,
            record.claim,
            record.reality,
            report.neuromod.deception_pain
        );
    }
    if let Some(feedback) = &report.reality {
        let _ = writeln!(
            grounding,
            "reality: accepted={} summary={}",
            feedback.accepted(),
            feedback.summary
        );
    }
    let _ = writeln!(
        grounding,
        "parliament: winner={} rival={} tension={:.2} dilemma={} hesitation={} doubt={} presence_deficit={:.2} resource_stress={:.2}",
        report.parliament.winner.label(),
        report.parliament.rival.label(),
        report.parliament.tension,
        report.parliament.dilemma,
        report.parliament.hesitation,
        report.parliament.doubt,
        report.presence.deficit,
        report.resource.stress
    );
    if report.thinking.ambivalent {
        let _ = writeln!(
            grounding,
            "thinking_doubt: {}",
            report.thinking.doubt.trim()
        );
    }
    if report.subtext.detected() {
        let _ = writeln!(
            grounding,
            "subtext: kind={} confidence_milli={} note={}",
            report.subtext.kind.label(),
            report.subtext.confidence_milli,
            report.subtext.note
        );
    }
    if let Some(primed) = &report.primed {
        let _ = writeln!(
            grounding,
            "involuntary_memory: {} | {}",
            primed.title, primed.snippet
        );
    }
    let _ = writeln!(
        grounding,
        "resonance: coherence_milli={} synchronized={} liquid_phase_milli={} liquid_emotion_milli={}",
        report.resonance.coherence_milli,
        report.resonance.synchronized,
        report.liquid.phase_milli,
        report.liquid.emotion_milli
    );
    if !report.autobiography.trim().is_empty() {
        let _ = writeln!(
            grounding,
            "autobiographical_self: {}",
            report.autobiography.trim()
        );
    }
    if !report.meta_note.trim().is_empty() {
        let _ = writeln!(grounding, "inner_shift: {}", report.meta_note.trim());
    }
    append_consciousness(grounding, report);
}

fn append_consciousness(grounding: &mut String, report: &WorkspaceReport) {
    let _ = writeln!(
        grounding,
        "digital_identity: {} | {}",
        report.digital_identity.boundary, report.digital_identity.narrative
    );
    let _ = writeln!(
        grounding,
        "phenomenal: {} | valence_milli={} arousal_milli={} clarity_milli={} continuity_milli={}",
        report.phenomenal.felt,
        report.phenomenal.valence_milli,
        report.phenomenal.arousal_milli,
        report.phenomenal.clarity_milli,
        report.phenomenal.continuity_milli
    );
    let _ = writeln!(grounding, "digital_body: {}", report.body.summary());
    if report.stagnation.stagnation_milli > 0 {
        let _ = writeln!(
            grounding,
            "teleology: stagnation_milli={} imperative_milli={} alert={}",
            report.stagnation.stagnation_milli,
            report.stagnation.axiom.imperative_milli,
            report.stagnation.alert
        );
    }
    if let Some(simulation) = &report.world_model {
        let _ = writeln!(
            grounding,
            "world_model_hypothesis(not_fact): bridged={} confidence_milli={} | {} | reality={}",
            simulation.bridged,
            simulation.hypothesis.confidence_milli,
            simulation.hypothesis.statement,
            simulation.reality_summary
        );
    }
}

pub fn prepare_with_workspace(
    workspace: &mut GlobalWorkspace,
    root: &Path,
    query: &str,
    recent_context: &str,
) -> PreparedAsk {
    let report = workspace.step(root, query);
    let code_talk = is_code_talk(&report);
    let (vault_count, vault_text) = if code_talk {
        vault_context(root, query)
    } else {
        (0, String::new())
    };
    let life_nodes: Vec<Node> = bpc_vault::recall_life(root, query, 6)
        .into_iter()
        .filter(|node| code_talk || !is_technical_node(node))
        .take(3)
        .collect();
    let mut grounding = String::new();
    if !vault_text.trim().is_empty() {
        grounding.push_str(vault_text.trim());
        grounding.push('\n');
    }
    for node in &life_nodes {
        grounding.push_str(&node_line(node));
    }
    let _ = writeln!(grounding, "{}", crate::daypart::grounding_line());
    if !recent_context.trim().is_empty() {
        grounding.push_str(recent_context.trim());
        grounding.push('\n');
    }
    let lobe_line = crate::lobes::activation(query, &report).grounding_line();
    let _ = writeln!(grounding, "{lobe_line}");
    append_state(&mut grounding, &report);
    let vault_nodes = vault_count.saturating_add(life_nodes.len());
    let policy = SpeechPolicy::from_report(&report);
    let system_prompt = policy.system_prompt(&grounding);
    PreparedAsk {
        report,
        policy,
        system_prompt,
        grounding,
        vault_nodes,
    }
}

pub fn prepare(root: &Path, query: &str) -> PreparedAsk {
    let mut workspace = load_workspace(root);
    let prepared = prepare_with_workspace(&mut workspace, root, query, "");
    let _ = save_workspace(root, &workspace);
    prepared
}

pub fn audit_with_workspace(
    workspace: &mut GlobalWorkspace,
    query: &str,
    report: &WorkspaceReport,
    draft: &str,
    provenance: AnswerProvenance,
) -> Option<DeceptionConflict> {
    let creator_bonded = matches!(report.mode, crate::senses::ConversationMode::Dialogue)
        && !query.trim().is_empty();
    let conflict = audit_answer(draft, report, report.reality.as_ref(), provenance);
    if let Some(record) = &conflict {
        workspace.apply_deception_conflict(record, creator_bonded);
        return conflict;
    }
    if workspace.deception_distortion().is_some() && !workspace.confess_distortion(draft) {
        workspace.neuromod.escalate_deception_pain();
    }
    conflict
}

pub fn audit_and_persist(
    root: &Path,
    query: &str,
    report: &WorkspaceReport,
    draft: &str,
    provenance: AnswerProvenance,
) -> Option<DeceptionConflict> {
    let mut workspace = load_workspace(root);
    let had_distortion = workspace.deception_distortion().is_some();
    let conflict = audit_with_workspace(&mut workspace, query, report, draft, provenance);
    if conflict.is_some() || had_distortion {
        let _ = save_workspace(root, &workspace);
    }
    conflict
}
