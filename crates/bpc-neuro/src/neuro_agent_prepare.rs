use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentTask};
use crate::neuro_agent_codegen::{CodeGenRequest, generate_sources_tagged};
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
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

fn add_unique(sources: &mut Vec<TaggedSource>, candidates: Vec<TaggedSource>) -> usize {
    let before = sources.len();
    for candidate in candidates {
        if candidate.source.trim().is_empty() {
            continue;
        }
        if !sources.iter().any(|item| item.source == candidate.source) {
            sources.push(candidate);
        }
    }
    sources.len().saturating_sub(before)
}

fn add_context_sources(sources: &mut Vec<TaggedSource>, generation: &GenerationRequest<'_>) {
    if !generation.pipeline.trim().is_empty() {
        let composed = TaggedSource::new(generation.pipeline.trim().to_owned(), SourceOrigin::Ir);
        if !sources.iter().any(|item| item.source == composed.source) {
            sources.insert(0, composed);
        }
    }
    if !generation.helpers.trim().is_empty() && generation.pipeline.trim().is_empty() {
        let base_count = sources.len().min(2);
        for index in 0..base_count {
            let Some(base) = sources.get(index).cloned() else {
                continue;
            };
            let composed = format!("{}\n{}", generation.helpers.trim_end(), base.source);
            if !sources.iter().any(|item| item.source == composed) {
                sources.push(TaggedSource::new(composed, base.origin));
            }
        }
    }
}

fn add_previous_sources(
    sources: &mut Vec<TaggedSource>,
    previous: Option<&str>,
    previous_origin: SourceOrigin,
    feedback_text: &str,
    meta: &mut AgentMeta,
) {
    let Some(base) = previous else {
        return;
    };
    let refined = crate::neuro_agent_refine::refine_candidates(base, feedback_text)
        .into_iter()
        .map(|source| TaggedSource::new(source, previous_origin))
        .collect();
    let added = add_unique(sources, refined);
    meta.trace.push(format!(
        "Refine previous_bytes={} candidates_added={added}",
        base.len()
    ));
}

fn add_pbe_sources(
    sources: &mut Vec<TaggedSource>,
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
    meta: &mut AgentMeta,
) {
    for case in crate::neuro_agent_cegis::parse_cases(feedback_text) {
        if !meta.cases.contains(&case) {
            meta.cases.push(case);
        }
    }
    let counterexamples = crate::neuro_agent_cegis::parse_counterexamples(feedback_text);
    if let Some(latest) = counterexamples.last() {
        meta.trace.push(format!(
            "CEGIS counterexamples={} call={} left={} right={}",
            counterexamples.len(),
            latest.call.chars().take(120).collect::<String>(),
            latest.left.chars().take(80).collect::<String>(),
            latest.right.chars().take(80).collect::<String>()
        ));
    }
    let pbe = crate::neuro_agent_cegis::pbe_candidates(generation.task, feedback_text, &meta.cases)
        .into_iter()
        .map(|source| TaggedSource::new(source, SourceOrigin::Cegis))
        .collect();
    let added = add_unique(sources, pbe);
    if added > 0 {
        meta.trace.push(format!("PBE candidates_added={added}"));
    }
}

fn add_constraint_sources(
    sources: &mut Vec<TaggedSource>,
    generation: &GenerationRequest<'_>,
    meta: &mut AgentMeta,
) {
    let text = generation.task.task.as_deref().unwrap_or("");
    let hints = crate::neuro_agent_constraints::extract(text);
    let constrained =
        crate::neuro_agent_constraints::constraint_candidates(generation.task, generation.plan, text);
    if !constrained.is_empty() {
        let tagged: Vec<TaggedSource> = constrained
            .into_iter()
            .map(|source| TaggedSource::new(source, SourceOrigin::Ir))
            .collect();
        let added = add_unique(sources, tagged);
        meta.trace.push(format!(
            "Constraints sorted={} empty={} invalid={} sum={} count={} candidates_added={}",
            hints.sorted(),
            hints.empty(),
            hints.invalid(),
            hints.sum(),
            hints.count(),
            added
        ));
    }
    if hints.empty() || hints.invalid() {
        let guarded: Vec<TaggedSource> = sources
            .clone()
            .into_iter()
            .filter_map(|item| {
                let guarded =
                    crate::neuro_agent_constraints::empty_guarded(generation.task, &item.source)?;
                Some(TaggedSource::new(guarded, item.origin))
            })
            .take(8)
            .collect();
        add_unique(sources, guarded);
    }
    if hints.invalid() {
        let bounds: Vec<TaggedSource> = sources
            .clone()
            .into_iter()
            .filter_map(|item| {
                let guarded =
                    crate::neuro_agent_constraints::bounds_guarded(generation.task, &item.source)?;
                Some(TaggedSource::new(guarded, item.origin))
            })
            .take(8)
            .collect();
        add_unique(sources, bounds);
    }
}

fn finalize_sources(
    sources: &mut Vec<TaggedSource>,
    generation: &GenerationRequest<'_>,
    feedback: &[VerifyDiagnostic],
    feedback_text: &str,
    iteration: usize,
    meta: &mut AgentMeta,
) -> usize {
    let mut repaired_before = 0_usize;
    let rust = generation.task.language == crate::verify_pool_types::CodeLanguage::Rust;
    for item in sources.iter_mut() {
        let repaired = repair_source(&item.source, feedback, &generation.task.signature);
        if repaired != item.source {
            item.source = repaired;
            repaired_before = repaired_before.saturating_add(1);
        }
        item.source = crate::neuro_agent_signature::restore(
            &item.source,
            &generation.task.signature,
            rust,
        );
    }
    if let Some(base) = generation.edit_base {
        for item in sources.iter_mut() {
            let edited = crate::neuro_agent_edit::apply_edit(base, generation.task, &item.source);
            item.source = crate::neuro_agent_signature::restore(
                &edited,
                &generation.task.signature,
                rust,
            );
        }
        meta.trace.push(format!(
            "Edit mode={} base_bytes={} candidates={}",
            generation.task.edit_mode.label(),
            base.len(),
            sources.len()
        ));
    }
    crate::blockwise_synth::maybe_add_blockwise(
        sources,
        generation,
        feedback_text,
        iteration,
        meta,
    );
    let complex = crate::neuro_agent_signature::has_complex_contract(&generation.task.signature);
    sources.retain(|item| {
        complex
            || crate::neuro_agent_signature::matches(&item.source, &generation.task.signature)
    });
    repaired_before
}

pub fn prepare_sources(
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
    feedback: &[VerifyDiagnostic],
    previous: Option<&str>,
    previous_origin: SourceOrigin,
    iteration: usize,
    meta: &mut AgentMeta,
) -> (String, Vec<TaggedSource>, usize) {
    let request = CodeGenRequest {
        task: generation.task,
        plan: generation.plan,
        vault: generation.vault,
        feedback: feedback_text,
        brain: generation.brain,
        tokenizer: generation.tokenizer,
        attention: generation.attention,
        batch: generation.task.batch,
        salt: iteration.saturating_mul(31).wrapping_add(
            usize::try_from(generation.task.seed).unwrap_or(0),
        ),
        micro: false,
    };
    let (backend, generated) = generate_sources_tagged(&request);
    let mut sources = Vec::new();
    let generated_strings: Vec<String> = generated.iter().map(|item| item.source.clone()).collect();
    let deduped = dedup_sources(generated_strings);
    add_unique(
        &mut sources,
        deduped
            .into_iter()
            .map(|source| {
                let origin = generated
                    .iter()
                    .find(|item| item.source == source)
                    .map_or(SourceOrigin::Ir, |item| item.origin);
                TaggedSource::new(source, origin)
            })
            .collect(),
    );
    let generate_count = sources.len();
    let nn_only = crate::neuro_agent_origin::nn_only();
    if !nn_only {
        add_context_sources(&mut sources, generation);
    }
    add_previous_sources(
        &mut sources,
        previous,
        previous_origin,
        feedback_text,
        meta,
    );
    add_pbe_sources(&mut sources, generation, feedback_text, meta);
    if !nn_only {
        add_constraint_sources(&mut sources, generation, meta);
    }
    let repaired_before = finalize_sources(
        &mut sources,
        generation,
        feedback,
        feedback_text,
        iteration,
        meta,
    );
    meta.trace.push(format!(
        "CodeGen iteration={} backend={} nn_only={} generated={} candidates={} repaired_prev={} query_chars={}",
        iteration.saturating_add(1),
        backend,
        nn_only,
        generate_count,
        sources.len(),
        repaired_before,
        generation.vault.len()
    ));
    (backend, sources, repaired_before)
}
