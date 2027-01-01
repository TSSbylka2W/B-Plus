use crate::brain_model::BrainModel;
#[cfg(test)]
use crate::brain_model::BrainShape;
use crate::code_tokenizer::CodeTokenizer;
use crate::decoder_guard::signature_param_name;
use crate::neuro_agent::AgentTask;
#[cfg(test)]
use crate::neuro_agent_snn::decode_single;
use crate::neuro_agent_snn::{DecodeRequest, decode_batch};
use crate::spiking_attention::SpikingAttention;
use crate::verify_pool_types::{VerifyDiagnostic, VerifyRequest};
use std::fmt::Write as _;

#[cfg(test)]
pub fn build_header(task: &AgentTask) -> String {
    let signature = task.signature.trim();
    let clean = crate::decoder_guard::header_text(signature);
    if clean.contains("fn ") {
        clean
    } else {
        match task.language {
            crate::verify_pool_types::CodeLanguage::Rust => "pub fn solution() -> i64".to_owned(),
            crate::verify_pool_types::CodeLanguage::BPlus => "fn solution() -> i64".to_owned(),
        }
    }
}

#[cfg(test)]
fn fallback_brain() -> Option<BrainModel> {
    let shape = BrainShape::new(8, 1).ok()?;
    BrainModel::new(shape).ok()
}

#[cfg(test)]
pub fn candidate_source(task: &AgentTask, seed: u32, variant: usize) -> String {
    let Some(brain) = fallback_brain() else {
        return format!("{} {{}}\n", build_header(task));
    };
    let tokenizer = CodeTokenizer::seeded();
    let request = DecodeRequest {
        language: task.language,
        signature: &task.signature,
        task: task.task.as_deref().unwrap_or(""),
        feedback: "",
        vault_context: "",
    };
    let salt = usize::try_from(seed).unwrap_or(0).wrapping_add(variant);
    let source = decode_single(
        &brain,
        &tokenizer,
        &request,
        u32::try_from(salt).unwrap_or(0),
    );
    if source.trim().is_empty() {
        format!("{} {{}}\n", build_header(task))
    } else {
        source
    }
}

fn replace_ident(source: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return source.to_owned();
    }
    let bytes = source.as_bytes();
    let from_bytes = from.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0_usize;
    while index < bytes.len() {
        let boundary_before =
            index == 0 || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
        let end = index.saturating_add(from_bytes.len());
        if boundary_before && end <= bytes.len() && bytes.get(index..end) == Some(from_bytes) {
            let boundary_after =
                end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
            if boundary_after {
                out.push_str(to);
                index = end;
                continue;
            }
        }
        out.push(char::from(bytes[index]));
        index += 1;
    }
    out
}

fn garbage_param(message: &str) -> Option<String> {
    let marker = "garbage parameter name `";
    let pos = message.find(marker)?;
    let rest = &message[pos + marker.len()..];
    let end = rest.find('`')?;
    let name = rest.get(..end)?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

const RESERVED: [&str; 24] = [
    "as", "break", "const", "continue", "else", "enum", "fn", "for", "if", "impl", "in", "let",
    "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "struct", "trait", "type",
    "while",
];

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn rename_required(name: &str) -> bool {
    !valid_identifier(name) || RESERVED.contains(&name)
}

pub fn repair_source(source: &str, diagnostics: &[VerifyDiagnostic], signature: &str) -> String {
    let mut out = source.to_owned();
    let mut renamed = 0_usize;
    for item in diagnostics {
        if let Some(name) = garbage_param(&item.message)
            && rename_required(&name)
        {
            let replacement = signature_param_name(signature, renamed)
                .filter(|candidate| !rename_required(candidate))
                .unwrap_or_else(|| format!("value_{renamed}"));
            let changed = replace_ident(&out, &name, &replacement);
            if changed != out {
                out = changed;
                renamed = renamed.saturating_add(1);
            }
        }
    }
    let out = crate::compiler_repair::repair_with_diagnostics(&out, diagnostics);
    let out = crate::compiler_repair::add_contract_structs(&out, signature);
    let rust =
        signature.trim_start().starts_with("pub ") || out.contains("pub fn ") || out.contains(';');
    crate::neuro_agent_signature::restore(&out, signature, rust)
}

pub fn diagnostic_text(diagnostics: &[VerifyDiagnostic], source: &str) -> String {
    let mut out = String::new();
    for item in diagnostics.iter().take(8) {
        let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
        let end = usize::try_from(item.end)
            .unwrap_or(start)
            .max(start)
            .min(source.len());
        let snippet = source.get(start..end).unwrap_or("");
        let _ = writeln!(
            out,
            "{}@{}..{} {} {}",
            item.code, item.start, item.end, item.message, snippet
        );
    }
    out
}

pub struct GenerationInput<'a> {
    pub brain: &'a BrainModel,
    pub tokenizer: &'a CodeTokenizer,
    pub attention: Option<&'a SpikingAttention>,
    pub vault: &'a str,
    pub feedback: &'a str,
    pub diagnostics: &'a [VerifyDiagnostic],
    pub batch: usize,
    pub salt: usize,
}

pub fn build_requests(
    task: &AgentTask,
    input: &GenerationInput<'_>,
) -> (String, Vec<VerifyRequest>) {
    let request = DecodeRequest {
        language: task.language,
        signature: &task.signature,
        task: task.task.as_deref().unwrap_or(""),
        feedback: input.feedback,
        vault_context: input.vault,
    };
    let (backend, sources) = decode_batch(
        input.attention,
        input.brain,
        input.tokenizer,
        &request,
        input.batch,
        input.salt,
    );
    let mut requests = Vec::with_capacity(sources.len());
    for source in sources {
        let repaired = repair_source(&source, input.diagnostics, &task.signature);
        requests.push(VerifyRequest::new(
            task.language,
            &task.target_file,
            &repaired,
        ));
    }
    (backend, requests)
}

#[cfg(test)]
mod tests {
    use super::{candidate_source, repair_source};
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool::diagnostic_item;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn builds_rust_and_bplus_candidates() {
        let rust = AgentTask::new(
            CodeLanguage::Rust,
            "src/add.rs",
            "pub fn add(left: i64, right: i64) -> i64",
        );
        let source = candidate_source(&rust, 0, 0);
        assert!(source.contains("pub fn add"));
        assert!(source.contains('{'));
        let bplus = AgentTask::new(
            CodeLanguage::BPlus,
            "src/add.bplus",
            "fn add(left: i64, right: i64) -> i64",
        );
        let source = candidate_source(&bplus, 0, 0);
        assert!(source.contains("fn add"));
    }

    #[test]
    fn preserves_valid_parameter_names_and_renames_reserved() {
        let names = ["a", "b", "n", "raw", "min_val"];
        for name in names {
            let message = format!("garbage parameter name `{name}` is forbidden");
            let diagnostic = diagnostic_item("E0541", &message, 0, 10, false);
            let source = format!("fn f({name}: i64) -> i64 {{ {name} }}");
            let repaired = repair_source(&source, &[diagnostic], "fn f(value: i64) -> i64");
            assert_eq!(repaired, source);
        }
        let diagnostic = diagnostic_item(
            "E0541",
            "garbage parameter name `type` is forbidden",
            0,
            10,
            false,
        );
        let repaired = repair_source(
            "fn add(type: i64) -> i64 { type }",
            &[diagnostic],
            "fn add(amount: i64) -> i64",
        );
        assert!(repaired.contains("amount"));
        assert!(!repaired.contains("(type:"));
    }
}
