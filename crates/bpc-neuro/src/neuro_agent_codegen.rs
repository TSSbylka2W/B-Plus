use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::CompilerAxes;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_bplus;
use crate::neuro_agent_codegen_common::header_line;
use crate::neuro_agent_codegen_rust;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_snn::{DecodeRequest, decode_batch};
use crate::spiking_attention::SpikingAttention;
use crate::verify_pool_types::CodeLanguage;

pub struct CodeGenRequest<'a> {
    pub task: &'a AgentTask,
    pub plan: &'a TaskPlan,
    pub vault: &'a str,
    pub feedback: &'a str,
    pub brain: &'a BrainModel,
    pub tokenizer: &'a CodeTokenizer,
    pub attention: Option<&'a SpikingAttention>,
    pub batch: usize,
    pub salt: usize,
    pub micro: bool,
}

fn push_candidate(out: &mut Vec<TaggedSource>, source: &str, origin: SourceOrigin, optimize: bool) {
    if source.trim().is_empty() {
        return;
    }
    if !out.iter().any(|item| item.source == source) {
        out.push(TaggedSource::new(source.to_owned(), origin));
    }
    if optimize {
        let (optimized, _) = crate::neuro_agent_opt::optimize_source(source);
        if optimized != source && !out.iter().any(|item| item.source == optimized) {
            out.push(TaggedSource::new(optimized, origin));
        }
    }
}

fn collect_candidates(request: &CodeGenRequest<'_>, width: usize) -> Vec<TaggedSource> {
    let task = request.task;
    let plan = request.plan;
    let nn_only = crate::neuro_agent_origin::nn_only();
    let mut out = Vec::new();
    if let Some(seed) = task.seed_source.as_deref()
        && !seed.trim().is_empty()
    {
        push_candidate(
            &mut out,
            seed,
            SourceOrigin::Ir,
            task.optimize || plan.optimize,
        );
        return out;
    }
    if !nn_only {
        for source in crate::typed_synth::candidates(task, request.vault) {
            push_candidate(
                &mut out,
                &source,
                SourceOrigin::Ir,
                task.optimize || plan.optimize,
            );
        }
        for source in crate::neuro_agent_ir_codegen::ir_candidates(task, plan) {
            push_candidate(
                &mut out,
                &source,
                SourceOrigin::Ir,
                task.optimize || plan.optimize,
            );
        }
        let templates = match plan.language {
            CodeLanguage::BPlus => neuro_agent_codegen_bplus::candidates(task, plan),
            CodeLanguage::Rust => neuro_agent_codegen_rust::candidates(task, plan),
        };
        for source in templates {
            push_candidate(
                &mut out,
                &source,
                SourceOrigin::Ir,
                task.optimize || plan.optimize,
            );
        }
    }
    let decode = DecodeRequest {
        language: task.language,
        signature: &task.signature,
        task: task.task.as_deref().unwrap_or(""),
        feedback: request.feedback,
        vault_context: request.vault,
    };
    let trace = crate::neuro_agent_origin::bench_trace();
    let decode_start = std::time::Instant::now();
    let (_, decoded) = decode_batch(
        request.attention,
        request.brain,
        request.tokenizer,
        &decode,
        width,
        request.salt,
    );
    if trace {
        eprintln!(
            "timing decode_batch width={} ms={} unique={}",
            width,
            decode_start.elapsed().as_millis(),
            decoded
                .iter()
                .collect::<std::collections::HashSet<&String>>()
                .len()
        );
    }
    for source in decoded {
        push_candidate(
            &mut out,
            &source,
            SourceOrigin::Nn,
            task.optimize || plan.optimize,
        );
    }
    out
}

pub fn generate_sources_tagged(request: &CodeGenRequest<'_>) -> (String, Vec<TaggedSource>) {
    let gpu = crate::batch_width::gpu_ready(
        request.attention.is_some(),
        request.brain.shape.layers,
        request.brain.shape.neurons,
        request.tokenizer.len(),
    );
    let width = if request.micro {
        crate::batch_width::micro_width(gpu)
    } else if request.task.batch == crate::batch_width::FAST_BATCH {
        crate::batch_width::fast_pass_width(request.batch, gpu)
    } else {
        crate::batch_width::width(request.batch, gpu)
    };
    let nn_only = crate::neuro_agent_origin::nn_only();
    let typed = if nn_only {
        Vec::new()
    } else {
        crate::typed_synth::candidates(request.task, request.vault)
    };
    let candidates = collect_candidates(request, width);
    let candidate_count = candidates.len().max(1);
    let trace = crate::neuro_agent_origin::bench_trace();
    let seed_start = std::time::Instant::now();
    let (backend, state) =
        crate::neuro_agent_codegen_score::attention_seed(request, candidate_count);
    if trace {
        eprintln!(
            "timing attention_seed candidates={} ms={}",
            candidate_count,
            seed_start.elapsed().as_millis()
        );
    }
    let axes = CompilerAxes::from_signature(
        &request.task.signature,
        request.task.task.as_deref().unwrap_or(""),
    );
    let sources: Vec<String> = candidates.iter().map(|item| item.source.clone()).collect();
    let rank_start = std::time::Instant::now();
    let ranked = crate::neuro_agent_codegen_score::rank_candidates(request, &state, &axes, sources);
    if trace {
        eprintln!(
            "timing rank_candidates candidates={} ms={}",
            candidate_count,
            rank_start.elapsed().as_millis()
        );
    }
    let mut ordered: Vec<TaggedSource> = Vec::new();
    let mut push_ordered = |source: String, origin: SourceOrigin| {
        if !ordered.iter().any(|item| item.source == source) {
            ordered.push(TaggedSource::new(source, origin));
        }
    };
    for source in &typed {
        if ranked.iter().any(|item| item == source) {
            let origin = candidates
                .iter()
                .find(|item| &item.source == source)
                .map_or(SourceOrigin::Ir, |item| item.origin);
            push_ordered(source.clone(), origin);
        }
    }
    for source in ranked {
        let origin = candidates
            .iter()
            .find(|item| item.source == source)
            .map_or(SourceOrigin::Ir, |item| item.origin);
        push_ordered(source, origin);
    }
    if ordered.is_empty() {
        if nn_only {
            return (backend, Vec::new());
        }
        return (
            backend,
            vec![TaggedSource::new(
                format!("{}\n", header_line(request.task)),
                SourceOrigin::Ir,
            )],
        );
    }
    (backend, ordered)
}

pub fn generate_sources(request: &CodeGenRequest<'_>) -> (String, Vec<String>) {
    let (backend, tagged) = generate_sources_tagged(request);
    (
        backend,
        tagged.into_iter().map(|item| item.source).collect(),
    )
}
