use crate::neuro_serve_model::Completion;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::lobe_engineering::{detect_language, extract_signature};
use bpc_neuro::neuro_agent::{AgentTask, run_agent_task};
use bpc_neuro::verify_pool::CodeLanguage;
use std::path::Path;

fn prompt_hash(text: &str) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for byte in text.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn task_signature(query: &str, language: CodeLanguage) -> String {
    if query.contains("fn ") {
        return extract_signature(query, language);
    }
    let lower = query.to_lowercase();
    if bpc_neuro::neuro_agent_calculator::is_calculator_request(&lower) {
        return match language {
            CodeLanguage::Rust => {
                "pub fn calculate(operation: char, left: i64, right: i64) -> Option<i64>".to_owned()
            }
            CodeLanguage::BPlus => "fn calculator_add(left: i64, right: i64) -> i64".to_owned(),
        };
    }
    match language {
        CodeLanguage::Rust => "pub fn generated(left: i64, right: i64) -> i64".to_owned(),
        CodeLanguage::BPlus => "fn generated(left: i64, right: i64) -> i64".to_owned(),
    }
}

pub fn run_prompt(root: &Path, query: &str) -> Result<Completion, String> {
    let language = detect_language(query);
    let signature = task_signature(query, language);
    let hash = prompt_hash(query);
    let extension = match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    };
    let target = format!(".bpc/chat/neuro_{hash:08x}.{extension}");
    let mut task = AgentTask::new(language, &target, &signature);
    task.task = Some(query.to_owned());
    task.batch = 8;
    task.iterations = 4;
    task.write_target = false;
    let lower = query.to_lowercase();
    if lower.contains("оптимиз") || lower.contains("optimi") {
        task.optimize = true;
    }
    let outcome = run_agent_task(root, &task).map_err(|error| error.to_string())?;
    if !outcome.success {
        return Err(outcome.diagnostics);
    }
    let mut content = outcome.code;
    if !content.ends_with('\n') {
        content.push('\n');
    }
    let tokenizer = CodeTokenizer::seeded();
    Ok(Completion {
        prompt_tokens: tokenizer.encode(query).len(),
        generated_tokens: tokenizer.encode(&content).len(),
        content,
    })
}
