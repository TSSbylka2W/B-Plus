use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::AgentTask;
use crate::spiking_attention::SpikingAttention;

pub fn refine(
    task: &AgentTask,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    _attention: Option<&SpikingAttention>,
    vault_text: &str,
    feedback: &str,
    source: &str,
    trace: &mut Vec<String>,
) {
    let clean = format!("{}{}", crate::distill_data::prompt_text(task), vault_text);
    let steps = crate::online_distill::online_steps_from_env().saturating_mul(2);
    let report = crate::online_distill::distill_pair(&clean, source, brain, tokenizer, steps);
    if !feedback.trim().is_empty() {
        let full = format!("{clean}{feedback}");
        let _ = crate::online_distill::distill_pair(
            &full,
            source,
            brain,
            tokenizer,
            crate::online_distill::online_steps_from_env(),
        );
    }
    trace.push(format!(
        "CEGIS sft updates={} stdp={} correct={}",
        report.teacher_updates, report.stdp_updates, report.correct_after
    ));
}
