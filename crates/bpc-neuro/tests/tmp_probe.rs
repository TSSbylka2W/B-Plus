use bpc_neuro::brain_distill::{DistillConfig, encode_example, train_teacher_forced};
use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::distill_data::prompt_text;
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;
use std::time::Instant;

fn timed(mut brain: BrainModel, tokenizer: &CodeTokenizer, example: &bpc_neuro::brain_distill::DistillExample, epochs: usize) -> BrainModel {
    let start = Instant::now();
    let config = DistillConfig { epochs, ..DistillConfig::default() };
    let report = train_teacher_forced(&mut brain, tokenizer, std::slice::from_ref(example), &config);
    eprintln!("tf{epochs} ms={} ops={} updates={} backend={}", start.elapsed().as_millis(), report.ops, report.updates, report.backend);
    brain
}

#[test]
fn probe_distill_cost() {
    let Ok(brain) = BrainModel::load_path(&std::path::Path::new("R:/bpc-weights/probe_brain.bin")) else {
        return;
    };
    let tokenizer = CodeTokenizer::seeded();
    let task = AgentTask::new(CodeLanguage::BPlus, "src/inc.bplus", "fn bplus_inc(x: i64) -> i64")
        .with_spec("Return x + 1.")
        .with_quality(QualityPolicy::no_alloc());
    let source = "fn bplus_inc(x: i64) -> i64 {\n    return x + 1\n}\n";
    let prompt = prompt_text(&task);
    let Some(example) = encode_example(&tokenizer, &prompt, source) else {
        return;
    };
    let brain = timed(brain, &tokenizer, &example, 1);
    let brain = timed(brain, &tokenizer, &example, 1);
    let brain = timed(brain, &tokenizer, &example, 2);
    let mut brain = timed(brain, &tokenizer, &example, 5);
    let agent_task = AgentTask { batch: 128, iterations: 8, ..task.clone() };
    let start = Instant::now();
    let report = bpc_neuro::online_distill::distill_task(&agent_task, source, &mut brain, 5);
    eprintln!("distill_task5 ms={} tf_updates={} stdp_updates={}", start.elapsed().as_millis(), report.teacher_updates, report.stdp_updates);
    let start = Instant::now();
    let report = bpc_neuro::online_distill::distill_pair(&prompt, source, &mut brain, &tokenizer, 5);
    eprintln!("distill_pair5 ms={} tf_updates={} stdp_updates={}", start.elapsed().as_millis(), report.teacher_updates, report.stdp_updates);
}
