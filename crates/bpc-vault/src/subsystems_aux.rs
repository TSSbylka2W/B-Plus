use crate::model::{Node, Vault};

pub fn add_aux(vault: &mut Vault) {
    add_aux_core(vault);
    add_aux_extra(vault);
}

fn add_aux_core(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "postmortem-vault-idx-atomic",
            3,
            "Windows vault.idx write fails with os error 1224 while MCP is running",
            &[
                "postmortem",
                "vault",
                "vault.idx",
                "sync",
                "windows",
                "atomic",
                "1224",
            ],
            "Симптом: sync_tree/save_vault returns cannot write .bpc/vault.idx os error 1224 when another MCP process keeps vault.idx open -> Причина: in-place fs::write truncates a file mapped or held open by the running server -> Как проверять: write_index_file in crates/bpc-vault/src/sync.rs writes .idx.tmp-<pid> and renames over vault.idx with retries; save_vault in crates/bpc-mem-mcp/src/vault_io.rs calls it; sync_if_stale/startup_sync retry on next call.",
        ),
        Node::new(
            "subsystem-source-lexer",
            2,
            "Compiler subsystem: source map and lexer",
            &[
                "subsystem",
                "source",
                "lexer",
                "tokens",
                "spans",
                "architecture",
            ],
            "Source loading lives in crates/bpc-source: SourceMap/SourceFile store text, LineIndex maps byte offsets to LineColumn { line, column }, SourceError reports load failures. Lexing lives in crates/bpc-lexer: Lexer (lexer.rs) yields Token { kind: TokenKind, span: ByteSpan } using keyword.rs, literal.rs, lexer_punctuation.rs, cursor.rs, token_kind.rs. Parser consumes tokens next and attaches ByteSpan spans to AST nodes.",
        ),
        Node::new(
            "subsystem-verify",
            4,
            "Compiler subsystem: differential verification in bpc-verify",
            &[
                "subsystem",
                "verify",
                "verification",
                "differential",
                "fuzz",
                "fuzzing",
                "testing",
                "shrink",
                "architecture",
            ],
            "Differential verification lives in crates/bpc-verify: generator.rs builds and mutates programs from BOUNDARY_CONSTANTS; lower.rs lowers source and summarizes diagnostics; engines.rs runs native, VM, LLVM and GPU engines via run_native/run_vm/run_llvm/run_gpu and normalizes output; campaign.rs run_campaign/verify_source compares engines and records Mismatch; shrinker.rs minimizes failing programs; clobber.rs applies ABI clobber reports. Tests set CampaignConfig and assert DifferentialReport has no mismatches.",
        ),
        Node::new(
            "subsystem-neuro",
            4,
            "Compiler subsystem: neuro/brain tooling in bpc-neuro",
            &[
                "subsystem",
                "neuro",
                "brain",
                "snn",
                "tokenizer",
                "patterns",
                "architecture",
            ],
            "Neural tooling lives in crates/bpc-neuro: tokenizer/bpe_encode/code_tokenizer, corpus/corpus_code, snn_core/spike7d/snn_trainer, brain_ask/native_model/neuro_agent/parallel_brain, lsh_embed7d/domain_prune/model_prune, seeds (EC_CODES and hint seeds), vault_bridge. bpc-cli neuro_cmd.rs calls load_vault/vault_hint for error hints. It is auxiliary neural tooling around the compiler, not part of the parse-check-lower-codegen pipeline.",
        ),
    ];
    for node in nodes {
        let _ = vault.insert(node);
    }
}

fn add_aux_extra(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "subsystem-services",
            4,
            "Compiler subsystem: deterministic services in bpc-services",
            &[
                "subsystem",
                "services",
                "providers",
                "provider",
                "mock",
                "deterministic",
                "testing",
                "patterns",
                "architecture",
            ],
            "Deterministic service providers live in crates/bpc-services: Service { Clock, Fs, Net, Random, Stdio }; ProviderSpec::parse accepts Clock.Fixed/Clock.Manual, Fs.Mem, Net.Mock, Random.Fixed, Stdio.Capture and legacy NetRaw/NetLocal/Global/Ffi/Proc; ProviderPlan/ProviderCatalog (plan.rs) select providers; FixedRng (rng.rs) supplies deterministic test randomness. VM and tests use these providers instead of real IO.",
        ),
        Node::new(
            "subsystem-synth",
            4,
            "Compiler subsystem: rewriting and synthesis in bpc-synth",
            &[
                "subsystem",
                "synth",
                "egraph",
                "rewrite",
                "proof",
                "patterns",
                "architecture",
            ],
            "Rewriting and synthesis live in crates/bpc-synth: axiom_db (Axiom, AxiomDb), deduce/deduce_call (Deduction, DeductionStep), egraph/egraph_rules/egraph_extract (EGraph, optimize_expr), rewrite/unify/walk, verify (verify_deduction, verify_program_text), render and ast (parse_expr_text, render_expr); SynthError reports failures. Use this crate for algebraic rewrite rules and proof-producing expression optimization.",
        ),
        Node::new(
            "subsystem-proto-lsp",
            4,
            "Compiler subsystem: LSP hover, JSON diagnostics and wire protocols",
            &[
                "subsystem",
                "proto",
                "lsp",
                "hover",
                "json",
                "diagnostics",
                "http",
                "websocket",
                "editor",
                "architecture",
            ],
            "Wire protocols live in crates/bpc-proto: checksum, http, packet, websocket and ProtoError. Editor integration lives in crates/bpc-lsp: check_source/diagnostics_json convert compiler diagnostics, hover.rs builds hover info, lsp.rs runs the server, transport.rs/json.rs/uri.rs handle framing; offset_to_position/position_to_offset bridge ByteSpan offsets with LSP line/column positions.",
        ),
        Node::new(
            "subsystem-cli-tools",
            4,
            "Compiler subsystem: CLI commands and check caches in bpc-cli",
            &[
                "subsystem",
                "cli",
                "bpc-cli",
                "commands",
                "cache",
                "doctor",
                "architecture",
            ],
            "Beyond pipeline/explain/formatter/modernize, crates/bpc-cli/src holds commands.rs, compile.rs, check_cache*.rs (canonical AST/type/resolution hashing and cache store in %.bpc or target), doctor.rs environment checks, bake.rs, dump.rs, diag_log.rs, error.rs and neuro_cmd.rs. Use cargo +stable-x86_64-pc-windows-gnu for builds; rebuild bpc-sys --release when FFI changes.",
        ),
    ];
    for node in nodes {
        let _ = vault.insert(node);
    }
}
