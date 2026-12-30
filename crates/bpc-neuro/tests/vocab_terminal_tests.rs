use bpc_neuro::calibration::{CalibrationDoc, CalibrationSet, CalibrationSource};
use bpc_neuro::domain_prune::{
    PruneConfig, prune_matrix, terminal_calibration_docs, workspace_calibration,
};
use bpc_neuro::terminal_corpus::terminal_text;
use bpc_neuro::transplant::{TransplantConfig, TransplantedMatrix};
use bpc_neuro::vocab_filter::select_vocab;
use bpc_neuro::vocab_tokens::TokenClass;
use std::path::Path;

fn gpt2_char(byte: u8) -> char {
    let direct =
        (33..=126).contains(&byte) || (161..=172).contains(&byte) || (174..=255).contains(&byte);
    if direct {
        return char::from(byte);
    }
    let mut next = 256_u32;
    for candidate in 0_u8..=255 {
        let is_direct = (33..=126).contains(&candidate)
            || (161..=172).contains(&candidate)
            || (174..=255).contains(&candidate);
        if is_direct {
            continue;
        }
        if candidate == byte {
            return char::from_u32(next).unwrap_or('\0');
        }
        next += 1;
    }
    '\0'
}

fn synthetic_vocab() -> (Vec<String>, Vec<i32>, Vec<String>) {
    let mut tokens: Vec<String> = (0_u8..=255)
        .map(|byte| gpt2_char(byte).to_string())
        .collect();
    let mut types = vec![1_i32; tokens.len()];
    for token in [
        "fn",
        "cargo",
        "Get-ChildItem",
        "/usr/bin",
        "~/.config",
        "中",
        "<|im_start|>",
        "[PAD]",
    ] {
        tokens.push(token.to_owned());
        types.push(1);
    }
    let special = tokens.len() - 2;
    types[special] = 3;
    types[special + 1] = 5;
    (tokens, types, vec!["f n".to_owned()])
}

#[test]
fn vocab_filter_keeps_three_os_terminal_tokens_and_drops_other_languages() {
    let (tokens, types, merges) = synthetic_vocab();
    let result = select_vocab(&tokens, &types, &merges, &terminal_text(), 400);
    assert!(result.is_ok());
    let Ok(selection) = result else {
        return;
    };
    assert!(selection.terminal_seeds >= 5);
    for token in [
        "fn",
        "cargo",
        "Get-ChildItem",
        "/usr/bin",
        "~/.config",
        "<|im_start|>",
    ] {
        assert!(
            selection.new_tokens.iter().any(|item| item == token),
            "missing {token}"
        );
    }
    assert!(!selection.new_tokens.iter().any(|item| item == "中"));
    assert!(!selection.new_tokens.iter().any(|item| item == "[PAD]"));
    assert_eq!(selection.new_merges, vec!["f n".to_owned()]);
    let codec = bpc_neuro::vocab_tokens::TokenCodec::new();
    assert_eq!(codec.classify(0, &tokens[0], 1), TokenClass::BaseByte);
    assert_eq!(
        codec.classify(256, &tokens[256], 1),
        TokenClass::AsciiLetter
    );
    let cjk_id = tokens.iter().position(|item| item == "中").unwrap_or(0);
    assert_eq!(
        codec.classify(cjk_id, &tokens[cjk_id], 1),
        TokenClass::Other
    );
}

#[test]
fn calibration_contains_rust_bplus_terminal_and_all_three_os() {
    let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2) else {
        return;
    };
    let result = workspace_calibration(root);
    assert!(result.is_ok());
    let Ok(set) = result else {
        return;
    };
    let counts = set.source_counts();
    assert!(counts.rust_compiler > 0);
    assert!(counts.std_bplus > 0);
    assert!(counts.terminal >= 8);
    let coverage = set.terminal_coverage();
    assert!(coverage.all_os_present());
    assert!(coverage.windows > 0 && coverage.linux > 0 && coverage.macos > 0);
    assert!(coverage.common > 0);
    let text = terminal_text();
    for marker in [
        "cargo",
        "rustc",
        "bpc",
        "git",
        "Get-ChildItem",
        "Get-Content",
        "Remove-Item",
        "Select-String",
        "C:\\B-Plus",
        "bash",
        "zsh",
        "ls -la",
        "grep",
        "rg -n",
        "find .",
        "chmod",
        "ldd",
        "otool",
        "nm -gU",
        "objdump",
        "/usr/",
        "~/.config",
        "$PATH",
        "LD_LIBRARY_PATH",
        "DYLD_LIBRARY_PATH",
    ] {
        assert!(text.contains(marker), "missing {marker}");
    }
}

#[test]
fn calibration_rejects_slice_without_terminal() {
    let docs = vec![CalibrationDoc {
        source: CalibrationSource::RustCompiler,
        path: "crates/demo.rs".to_owned(),
        text: "fn main() {}".to_owned(),
    }];
    let set = CalibrationSet { docs };
    assert!(set.validate().is_err());
}

#[test]
fn prune_matrix_keeps_quarter_and_zeroes_rest() {
    let mut docs = vec![CalibrationDoc {
        source: CalibrationSource::RustCompiler,
        path: "crates/demo.rs".to_owned(),
        text: "cargo build rustc bpc git fn main".to_owned(),
    }];
    docs.extend(terminal_calibration_docs());
    let calibration = CalibrationSet { docs };
    let mut weights = vec![1.0_f64; 64];
    weights[3] = 4.0;
    weights[17] = 3.0;
    let result = prune_matrix(&weights, 8, 8, &calibration, PruneConfig::default());
    assert!(result.is_ok());
    let Ok(mask) = result else {
        return;
    };
    assert_eq!(mask.total_synapses, 64);
    assert_eq!(mask.kept_synapses, 16);
    assert_eq!(mask.terminal_docs, terminal_calibration_docs().len());
    assert_eq!(mask.kept_percent(), 25);
    assert!(mask.apply(&mut weights).is_ok());
    let nonzero = weights.iter().filter(|value| **value != 0.0).count();
    assert_eq!(nonzero, 16);
    assert!(weights[3] != 0.0);
}

#[test]
fn transplant_packs_ternary_sparse_tiles_and_7d_bindings() {
    let mut weights = vec![0.1_f32; 32 * 32];
    for value in &mut weights[..256] {
        *value = if value.is_sign_negative() { -1.0 } else { 1.0 };
    }
    weights[0] = -1.5;
    weights[1] = 0.0;
    let config = TransplantConfig {
        magnitude_threshold: 0.5,
        tile_keep_percent: 25,
    };
    let result = TransplantedMatrix::from_f32("demo", 32, 32, &weights, config);
    assert!(result.is_ok());
    let Ok(matrix) = result else {
        return;
    };
    assert_eq!(matrix.matrix.tiles.total_tiles, 4);
    assert_eq!(matrix.matrix.tiles.active_tiles(), 1);
    assert_eq!(matrix.matrix.active.len(), 1);
    assert_eq!(matrix.matrix.get(0), -1);
    assert_eq!(matrix.matrix.get(1), 0);
    assert_eq!(matrix.matrix.get(2), 1);
    assert_eq!(matrix.matrix.get(300), 0);
    assert!(matrix.matrix.stored_bytes < 32 * 32);
    assert!(matrix.matrix.storage_percent_of_f32() < 25);
    assert!(matrix.spikes.popcount_resonance(&matrix.spikes) > 0);
    assert_eq!(matrix.tropical.len(), 32);
    assert_eq!(
        matrix.resonance(&matrix),
        matrix.spikes.popcount_resonance(&matrix.spikes)
    );
}
