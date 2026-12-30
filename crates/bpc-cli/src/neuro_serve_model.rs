use crate::error::CliError;
use bpc_neuro::brain_ask::BrainModel as AskBrain;
use bpc_neuro::brain_model::BrainModel as SpikeBrain;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::neuro_agent_snn::{DecodeRequest, decode_batch};
use bpc_neuro::spiking_attention::SpikingAttention;
use bpc_neuro::verify_pool::CodeLanguage;
use std::path::Path;

pub enum ServeModel {
    Ask(AskBrain),
    Spike(SpikeBrain),
}

impl ServeModel {
    pub fn save_path(&self, path: &Path) -> Result<(), String> {
        match self {
            Self::Spike(brain) => brain.save_path(path).map_err(|error| error.to_string()),
            Self::Ask(_) => Ok(()),
        }
    }
}

pub struct Completion {
    pub content: String,
    pub prompt_tokens: usize,
    pub generated_tokens: usize,
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub fn detect_language(query: &str) -> CodeLanguage {
    let lower = query.to_ascii_lowercase();
    if lower.contains("pub fn") || lower.contains("rust") {
        CodeLanguage::Rust
    } else {
        CodeLanguage::BPlus
    }
}

fn type_byte(byte: u8) -> bool {
    is_ident_byte(byte) || byte == b':' || byte == b'<'
}

pub fn extract_signature(query: &str, language: CodeLanguage) -> String {
    let bytes = query.as_bytes();
    let mut search = 0_usize;
    while let Some(relative) = query.get(search..).and_then(|text| text.find("fn ")) {
        let fn_pos = search.saturating_add(relative);
        let start = if query.get(..fn_pos).is_some_and(|text| text.ends_with("pub ")) {
            fn_pos.saturating_sub(4)
        } else {
            fn_pos
        };
        let mut index = fn_pos.saturating_add(3);
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index = index.saturating_add(1);
        }
        while bytes.get(index).is_some_and(|byte| is_ident_byte(*byte)) {
            index = index.saturating_add(1);
        }
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index = index.saturating_add(1);
        }
        if bytes.get(index) == Some(&b'(') {
            let mut depth = 0_i32;
            let mut end = index;
            while end < bytes.len() {
                match bytes[end] {
                    b'(' => depth = depth.saturating_add(1),
                    b')' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = end.saturating_add(1);
                            break;
                        }
                    }
                    _ => {}
                }
                end = end.saturating_add(1);
            }
            if depth == 0 && end > index {
                let mut signature = query.get(start..end).unwrap_or("").to_owned();
                let mut cursor = end;
                while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
                    cursor = cursor.saturating_add(1);
                }
                if bytes.get(cursor..cursor.saturating_add(2)) == Some(b"->") {
                    cursor = cursor.saturating_add(2);
                    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
                        cursor = cursor.saturating_add(1);
                    }
                    let type_start = cursor;
                    while bytes.get(cursor).is_some_and(|byte| type_byte(*byte)) {
                        cursor = cursor.saturating_add(1);
                    }
                    if cursor > type_start {
                        signature.push_str(query.get(end..cursor).unwrap_or(""));
                    }
                }
                return signature.trim().to_owned();
            }
        }
        search = fn_pos.saturating_add(3);
    }
    match language {
        CodeLanguage::Rust => "pub fn generated() -> i64".to_owned(),
        CodeLanguage::BPlus => "fn generated() -> i64".to_owned(),
    }
}

fn free_completion(brain: &SpikeBrain, query: &str) -> Completion {
    let language = detect_language(query);
    let signature = extract_signature(query, language);
    let tokenizer = CodeTokenizer::seeded();
    let request = DecodeRequest {
        language,
        signature: &signature,
        task: query,
        feedback: "",
        vault_context: "",
    };
    let attention = SpikingAttention::new().ok();
    let (_, sources) = decode_batch(attention.as_ref(), brain, &tokenizer, &request, 8, 0);
    let mut content = sources
        .into_iter()
        .filter(|source| !source.trim().is_empty())
        .max_by_key(String::len)
        .unwrap_or_else(|| format!("{signature}\n"));
    if !content.ends_with('\n') {
        content.push('\n');
    }
    let prompt_tokens = tokenizer.encode(query).len();
    let generated_tokens = tokenizer.encode(&content).len();
    Completion {
        content,
        prompt_tokens,
        generated_tokens,
    }
}

pub fn complete_model(
    model: &ServeModel,
    root: &Path,
    query: &str,
    max_new: usize,
) -> Result<Completion, String> {
    match model {
        ServeModel::Ask(ask) => {
            let result = ask
                .complete(root, query, max_new)
                .map_err(|error| error.to_string())?;
            Ok(Completion {
                content: result.answer.trim().to_owned(),
                prompt_tokens: result.prompt_tokens.len(),
                generated_tokens: result.generated.len().max(1),
            })
        }
        ServeModel::Spike(brain) => crate::neuro_chat::run_prompt(root, query)
            .map_or_else(|_| Ok(free_completion(brain, query)), Ok),
    }
}

pub fn load_serve_model(
    root_path: &Path,
    brain_path: &Path,
) -> Result<(Option<ServeModel>, String), CliError> {
    let ask_error = match AskBrain::load(brain_path) {
        Ok(model) => return Ok((Some(ServeModel::Ask(model)), "7d".to_owned())),
        Err(error) => error,
    };
    match SpikeBrain::load_path(brain_path) {
        Ok(model) => {
            let backend = format!(
                "snn02 layers={} neurons={} params={}",
                model.shape.layers,
                model.shape.neurons,
                model.shape.params()
            );
            Ok((Some(ServeModel::Spike(model)), backend))
        }
        Err(spike_error) => {
            let fallback = root_path.join(".bpc").join("neuro_7d_brain.bin");
            if brain_path != fallback.as_path()
                && let Ok(model) = AskBrain::load(&fallback)
            {
                return Ok((Some(ServeModel::Ask(model)), "7d-fallback".to_owned()));
            }
            Err(CliError::Runtime(format!(
                "cannot load brain {}: ask={ask_error} snn={spike_error}",
                brain_path.display()
            )))
        }
    }
}
