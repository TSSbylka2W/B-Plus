use crate::error::CliError;
use crate::native::write_stdout;
use bpc_neuro::decoder::{SpikeDecoder, TransitionMask};
use bpc_neuro::snn_core::SnnCore;
use bpc_neuro::tokenizer::Tokenizer;
use bpc_neuro::tropical::compiler_graph_from_vault;
use bpc_vault::{Node, Vault};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub fn workspace_root() -> Result<PathBuf, CliError> {
    let current = std::env::current_dir()
        .map_err(|error| CliError::io(format!("cannot determine current directory: {error}")))?;
    Ok(bpc_vault::workspace_root(&current).unwrap_or(current))
}

pub fn load_vault(root: &Path) -> Vault {
    bpc_vault::load_index(root).unwrap_or_else(|_| bpc_vault::build_vault(root))
}

pub fn load_assets(root: &Path) -> (Tokenizer, TransitionMask) {
    let vocab_path = root.join(".bpc").join("neuro_vocab.bin");
    let tokenizer = Tokenizer::load(&vocab_path).unwrap_or_else(|_| Tokenizer::seeded());
    let vault = load_vault(root);
    let mask = TransitionMask::from_vault(&vault, &tokenizer);
    (tokenizer, mask)
}

pub fn load_or_new_core(root: &Path) -> SnnCore {
    let model_path = root.join(".bpc").join("neuro_snn10m.bin");
    SnnCore::load(&model_path).unwrap_or_else(|_| SnnCore::new())
}

pub fn save_core_and_vocab(
    root: &Path,
    core: &SnnCore,
    tokenizer: &Tokenizer,
) -> Result<(), CliError> {
    let bpc_dir = root.join(".bpc");
    let vocab_path = bpc_dir.join("neuro_vocab.bin");
    let model_path = bpc_dir.join("neuro_snn10m.bin");
    tokenizer
        .save(&vocab_path)
        .map_err(|error| CliError::io(format!("cannot save vocabulary: {error}")))?;
    core.save(&model_path)
        .map_err(|error| CliError::io(format!("cannot save snn model: {error}")))?;
    Ok(())
}

fn vault_hint(vault: &Vault, code: &str) -> Option<String> {
    vault
        .nodes
        .iter()
        .find(|node| node.id.eq_ignore_ascii_case(code))
        .map(|node: &Node| format!("{}: {}", node.title, node.body))
}

fn first_error_code(diagnostics: &[bpc_diagnostics::Diagnostic]) -> Option<String> {
    diagnostics.first().map(|item| item.id().to_string())
}

fn choose_candidate(candidates: &[String], source: &str, path: &str) -> (String, bool) {
    for candidate in candidates {
        if candidate == source {
            continue;
        }
        if crate::check_cache::check_source_with_root(candidate, path, None).is_ok() {
            return (candidate.clone(), true);
        }
    }
    (source.to_owned(), false)
}

pub fn fix(path: &str, write: bool) -> Result<u8, CliError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    let diagnostics = match crate::check_cache::check_source_with_root(&source, path, None) {
        Ok(()) => Vec::new(),
        Err(items) => items,
    };
    let checked_code = first_error_code(&diagnostics);
    let (fixed, applied) = crate::fixer::fix_source(&source, path);
    let modern = crate::modernize::modernize_source(&fixed);
    let (candidate, verified_change) = choose_candidate(&[fixed, modern], &source, path);
    let verified = crate::check_cache::check_source_with_root(&candidate, path, None).is_ok();
    let root = workspace_root()?;
    let vault = load_vault(&root);
    let (tokenizer, mask) = load_assets(&root);
    let mut core = load_or_new_core(&root);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro fix {path}: diagnostics={} verified={verified}",
        diagnostics.len()
    );
    if let Some(code) = &checked_code {
        let _ = writeln!(out, "error_code={code}");
        let graph = compiler_graph_from_vault(&vault);
        if let Some((patch, distance, path)) = graph.nearest_patch(code) {
            let _ = writeln!(
                out,
                "geodesic={patch} score={} path={}",
                distance.value(),
                path.join("->")
            );
        }
        if let Some(hint) = vault_hint(&vault, code) {
            let _ = writeln!(out, "vault_hint={hint}");
        }
        let err_id = tokenizer.special_id("<err>").unwrap_or(4);
        let mut prompt = vec![err_id];
        if let Some(code_id) = tokenizer.token_id(code) {
            prompt.push(code_id);
        }
        let decoded = SpikeDecoder::new(&mut core, &tokenizer, &mask).decode(&prompt, 4);
        let _ = writeln!(out, "neuro_suggestion={}", decoded.text);
    }
    if !applied.is_empty() {
        let _ = writeln!(out, "safe_fixes={}", applied.join(","));
    }
    if write && verified && candidate != source {
        std::fs::write(path, candidate.as_bytes())
            .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
        let _ = writeln!(out, "wrote {path}");
    } else if verified_change {
        out.push_str("--- patch ---\n");
        out.push_str(&candidate);
        if !candidate.ends_with('\n') {
            out.push('\n');
        }
    } else {
        out.push_str("no safe patch found\n");
    }
    write_stdout(out.as_bytes()).map(|()| 0)
}
