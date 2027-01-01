use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

pub fn prefix_parts(
    language: CodeLanguage,
    signature: &str,
    task: &str,
    feedback: &str,
    vault_context: &str,
) -> String {
    let header = crate::neuro_agent_snn::header_of(signature, language);
    format!("{header} {task} {feedback} {vault_context}")
}

pub fn prefix_text(request: &crate::neuro_agent_snn::DecodeRequest<'_>) -> String {
    prefix_parts(
        request.language,
        request.signature,
        request.task,
        request.feedback,
        request.vault_context,
    )
}

pub fn token_ids(
    language: CodeLanguage,
    signature: &str,
    task: &str,
    feedback: &str,
    vault_context: &str,
    tokenizer: &CodeTokenizer,
) -> Vec<u32> {
    let text = prefix_parts(language, signature, task, feedback, vault_context);
    crate::neuro_agent_setup_cache::prefix_tokens(&text, tokenizer, CONTEXT_TOKEN_LIMIT)
}

pub fn request_tokens(
    request: &crate::neuro_agent_snn::DecodeRequest<'_>,
    tokenizer: &CodeTokenizer,
) -> Vec<u32> {
    let text = prefix_text(request);
    crate::neuro_agent_setup_cache::prefix_tokens(&text, tokenizer, CONTEXT_TOKEN_LIMIT)
}

pub fn task_tokens(
    task: &AgentTask,
    feedback: &str,
    vault_context: &str,
    tokenizer: &CodeTokenizer,
) -> Vec<u32> {
    token_ids(
        task.language,
        &task.signature,
        task.task.as_deref().unwrap_or(""),
        feedback,
        vault_context,
        tokenizer,
    )
}
