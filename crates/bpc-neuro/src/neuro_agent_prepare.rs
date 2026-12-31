use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentTask};
use crate::neuro_agent_codegen::{CodeGenRequest, generate_sources};
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_react_util::dedup_sources;
use crate::spiking_attention::SpikingAttention;
use crate::verify_pool_types::VerifyDiagnostic;

pub struct GenerationRequest<'a> {
    pub task: &'a AgentTask,
    pub plan: &'a TaskPlan,
    pub brain: &'a BrainModel,
    pub tokenizer: &'a CodeTokenizer,
    pub attention: Option<&'a SpikingAttention>,
    pub vault: &'a str,
    pub helpers: &'a str,
    pub pipeline: &'a str,
    pub edit_base: Option<&'a str>,
}

pub fn prepare_sources(
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
    feedback: &[VerifyDiagnostic],
    previous: Option<&str>,
    iteration: usize,
    meta: &mut AgentMeta,
) -> (String, Vec<String>, usize) {
    let request = CodeGenRequest {
        task: generation.task,
        plan: generation.plan,
        vault: generation.vault,
        feedback: feedback_text,
        brain: generation.brain,
        tokenizer: generation.tokenizer,
        attention: generation.attention,
        batch: generation.task.batch,
        salt: iteration.saturating_mul(31),
        micro: false,
    };
    let (backend, generated) = generate_sources(&request);
    let mut sources = dedup_sources(generated);
    let generate_count = sources.len();
    if !generation.pipeline.trim().is_empty() {
        let composed = generation.pipeline.trim().to_owned();
        if !sources.iter().any(|item| item == &composed) {
            sources.insert(0, composed);
        }
    }
    if !generation.helpers.trim().is_empty() && generation.pipeline.trim().is_empty() {
        let base_count = sources.len().min(2);
        for index in 0..base_count {
            let Some(source) = sources.get(index).cloned() else {
                continue;
            };
            let composed = format!("{}\n{}", generation.helpers.trim_end(), source);
            if !sources.iter().any(|item| item == &composed) {
                sources.push(composed);
            }
        }
    }
    if let Some(base) = previous {
        let refined = crate::neuro_agent_refine::refine_candidates(base, feedback_text);
        let before = sources.len();
        for candidate in refined {
            if !sources.iter().any(|item| item == &candidate) {
                sources.push(candidate);
            }
        }
        meta.trace.push(format!(
            "Refine previous_bytes={} candidates_added={}",
            base.len(),
            sources.len().saturating_sub(before)
        ));
    }
    let mut repaired_before = 0_usize;
    for source in &mut sources {
        let repaired = repair_source(source, feedback, &generation.task.signature);
        if repaired != *source {
            *source = repaired;
            repaired_before = repaired_before.saturating_add(1);
        }
    }
    if let Some(base) = generation.edit_base {
        for source in &mut sources {
            *source = crate::neuro_agent_edit::apply_edit(base, generation.task, source);
        }
        meta.trace.push(format!(
            "Edit mode={} base_bytes={} candidates={}",
            generation.task.edit_mode.label(),
            base.len(),
            sources.len()
        ));
    }
    meta.trace.push(format!(
        "CodeGen iteration={} backend={} generated={} candidates={} repaired_prev={} query_chars={}",
        iteration.saturating_add(1),
        backend,
        generate_count,
        sources.len(),
        repaired_before,
        generation.vault.len()
    ));
    (backend, sources, repaired_before)
}
