use crate::model::{Node, Vault};

fn insert_nodes(vault: &mut Vault, nodes: &[Node]) {
    for node in nodes {
        let _ = vault.insert(node.clone());
    }
}

pub fn add_foundation(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "canonical-syntax",
            1,
            "Canonical B-Plus syntax only",
            &["syntax", "canonical", "legacy"],
            "Use canonical syntax everywhere: `#[init_alloc]`, `#[align(64)]`, `i64[0..N]`, `view struct`, `Bytes<N>`, `when ... otherwise`, `then`, named calls `param: value`, `requires`/`ensures`, `pure` and `needs`. `#![allow_legacy_style]` is removed; there is no legacy escape hatch.\nSee [[when-otherwise]], [[named-arguments]], [[range-types]], [[views-bytes]].",
        ),
        Node::new(
            "when-otherwise",
            1,
            "Conditional expressions use when otherwise",
            &["when", "otherwise", "if", "branch"],
            "Prefer `return when { value < 0 => -1, value == 0 => 0, otherwise => 1 }`. Every `when` ends with `otherwise => value`; empty branches are fatal `E0536`. Use `then` to chain pure transformations without mutable temporaries.",
        ),
        Node::new(
            "named-arguments",
            1,
            "Named call arguments param: value",
            &["call", "named", "arguments", "e0523"],
            "Calls with three or more arguments must name each parameter: `select_code(value: slot(buffer: buffer, index: 0), fallback: 40, bias: 2)`. One-letter and garbage parameter names are rejected by `E0523`.",
        ),
        Node::new(
            "then-pipeline",
            1,
            "Pipeline values with then",
            &["then", "pipeline", "composition"],
            "Compose pure functions with `then` so each stage receives the previous result explicitly. This keeps dataflow visible to the `E0532` taint check and avoids mutable overwrite variables forbidden by `E0539`.",
        ),
        Node::new(
            "views-bytes",
            1,
            "Views and bounded Bytes",
            &["view", "Bytes", "borrow", "zero-copy"],
            "Borrow aggregates through `view struct` and `&mut owner as *View`, or pass references. `Bytes<N>` and `Bytes<MIN..MAX>` describe bounded byte buffers. Values larger than 32 bytes must not be passed by value (`E0537`).",
        ),
        Node::new(
            "import-modules",
            1,
            "Relative module imports",
            &["import", "module", "std"],
            "Import modules with relative paths such as `import \"std/vault.bplus\"` or `import \"./std/string.bplus\"`. Keep each module focused on one layer of the 7D vault.",
        ),
        Node::new(
            "range-types",
            2,
            "Proven integer ranges i64[0..N]",
            &["range", "i64", "bounds", "e0521"],
            "Use ranged types such as `i64[0..N]` for indices and dimensions. The strict checker proves bounds from these intervals so loops need no runtime `BoundsCheck` (`E0521`), MIR narrows slots, and vector tails can be eliminated.",
        ),
        Node::new(
            "align-64",
            2,
            "Cache-line alignment #[align(64)]",
            &["align", "64", "cache", "e0522", "e0538"],
            "Mark hot, GPU, and SIMD structs `#[align(64)]`; wrap anonymous buffers as `Aligned<64, T>`. Keep hot structs ordered largest field first and padded to whole 64-byte lines to satisfy `E0522` and `E0538`.",
        ),
        Node::new(
            "init-alloc",
            2,
            "One startup arena via #[init_alloc]",
            &["alloc", "arena", "init_alloc", "e0520", "e0530"],
            "Exactly one `#[init_alloc]` function calls `mem_alloc` once before all loops. Derive the byte count from real dimensions or `sizeof` instead of a magic constant; otherwise `E0520` or `E0530` fires. Zero reallocations are allowed.",
        ),
        Node::new(
            "bitplane-256",
            2,
            "BitPlane<256> hardware bitsets",
            &["BitPlane", "256", "bitset", "vault"],
            "`BitPlane<256>` is a 256-bit SIMD value covering up to 256 nodes or dimensions. Intersections, unions, and popcount lower to AVX2 on CPU and to PTX/SPIR-V bit operations on GPU. `std/vault.bplus` uses it; `bpc-vault` uses an expanded 512-node bitset index.",
        ),
        Node::new(
            "one-arena",
            2,
            "Single arena and zero-copy layouts",
            &["arena", "allocation", "soa", "zero-copy"],
            "Allocate the aligned arena once, then pass `view` slices. Structure-of-arrays layout and ranged slots let MIR narrow `i64` to smaller widths when the proven interval fits; see [[range-types]] and [[soa-layout]].",
        ),
    ];
    insert_nodes(vault, &nodes);
}

pub fn add_semantics(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "soa-layout",
            2,
            "SoA and narrowed slots",
            &["soa", "narrowing", "slot", "vector"],
            "Hot arrays of structs should lower to SoA fields. When a field is proven `i64[0..255]` or `i64[0..65535]`, `opt_soa_narrowing` stores it as `u8`/`u16`; scalar and vector accesses stay bit-exact.",
        ),
        Node::new(
            "contracts",
            3,
            "Contracts and effects",
            &["contract", "pure", "needs", "requires", "ensures"],
            "Public functions state `pure` or `needs { ... }`. Preconditions use `requires`, postconditions use `ensures`. Contracts feed range analysis, total-function proofs, the CEGIS equivalence gate, and `[[error-catalog]]` diagnostics.",
        ),
        Node::new(
            "error-catalog",
            3,
            "Diagnostic barriers E0520-E0539",
            &["errors", "diagnostics", "e0520", "e0539", "catalog"],
            "Hard-style errors are fatal: `E0520`-`E0529` cover allocation, bounds, alignment, calls, hot vectorization, tests, stubs, ignored returns, and hardcoded expectations; `E0530`-`E0536` block AI workarounds; `E0537`-`E0539` enforce zero-copy, cache layout, and immutability. Run `bpc explain E0530` for fixes.",
        ),
        Node::new(
            "vault-graph",
            4,
            "7D vault graph and wikilinks",
            &["vault", "graph", "wikilinks", "7d"],
            "Nodes live in seven layers: 1 syntax, 2 types and memory, 3 contracts and errors, 4 dependency graph, 5 hardware, 6 testing, 7 patterns. Links use `[[node-id]]`; queries intersect 512-bit masks, then expand wikilinks inside the token budget.",
        ),
        Node::new(
            "project-layout",
            4,
            "Workspace layout",
            &["workspace", "crates", "std", "examples"],
            "`crates/` holds the Rust compiler workspace, `std/` holds canonical B-Plus modules, the example directory holds runnable programs, and `docs/` plus `AGENTS/` hold specifications. `bpc vault index` scans `.bplus` sources into `.bpc/vault.idx`.",
        ),
        Node::new(
            "project-invariants",
            4,
            "Non-negotiable project invariants",
            &[
                "invariants",
                "rules",
                "no-comments",
                "zero-tolerance",
                "addr",
                "lines",
            ],
            "Every file at most 300 lines; every function at most 100 lines; `addr == 0` is invalid (`addr <= 0` checks are forbidden); zero comments in `.rs`, `.bplus`, `.toml`, `.json`; no `#[allow]`, `unwrap`, `expect`, `panic!`; no function-name hacks in CPU or GPU backends; no `git commit` or `git push`; version stays `0.0.0-10`; all lints are deny.",
        ),
        Node::new(
            "ffi-runtime-rebuild",
            3,
            "FFI and intrinsics require bpc-sys staticlib rebuild",
            &[
                "postmortem",
                "ffi",
                "intrinsics",
                "bpc-sys",
                "libbpc_rt",
                "abi",
            ],
            "When FFI declarations or intrinsics change, rebuild the static runtime with `cargo build -p bpc-sys --release` (or debug for debug runs) to refresh `libbpc_rt.a`; `cargo build -p bpc-cli` does not rebuild the staticlib. Exported C ABI functions must be written `#[unsafe(no_mangle)] pub extern \"C\" fn ...`. Symptom: undefined symbol `bpc_rt_*` or stale ABI at link/run time. Cause: stale `libbpc_rt.a` or missing `no_mangle`/`extern \"C\"`. Verify: rebuild bpc-sys, then rerun `bpc run`/`emit-llvm` and check the symbol is present.",
        ),
        Node::new(
            "postmortem-journal",
            3,
            "Post-mortem journal protocol",
            &["postmortem", "errors", "journal", "pitfalls", "gotchas"],
            "After a test failure, Windows ABI bug (`x86_64-pc-windows-gnu`), LLVM error, or review finding, store a post-mortem in layer 3 via `mem7d_store` with domain `postmortem` using the exact structure `Симптом -> Причина -> Как проверять`. Read past entries with `mem7d_briefing(task)` before investigating.",
        ),
        Node::new(
            "tree-autosync",
            4,
            "Project tree auto-index",
            &["tree", "autosync", "sync_tree", "source-map", "lines"],
            "`sync_tree` scans `crates/**/*.rs` and `std/**/*.bplus` and writes `tree-project-*` nodes with exact line counts, signatures, calls/called_by graph, and an encoded bodies marker for `mem7d_file`/`mem7d_context` slices. Tree nodes live in layer 4 and refresh on MCP start, `bpc vault sync`, and stale checks.",
        ),
        Node::new(
            "avx2-cpu",
            5,
            "CPU AVX2, SoA, and vector loops",
            &["cpu", "avx2", "simd", "vectorize", "tail"],
            "Vectorization uses contract-proven ranges and alignment. When iteration count is a multiple of the vector width, scalar tail loops are eliminated and aligned loads (`vmovdqa`/`vmovaps`) are selected. Small tensors stay on CPU to avoid launch overhead.",
        ),
    ];
    insert_nodes(vault, &nodes);
}

pub fn add_hardware(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "ptx-sm120",
            5,
            "NVIDIA PTX 8.8 sm_120 backend",
            &["ptx", "nvidia", "cuda", "sm_120", "gpu"],
            "`#[gpu]` kernels run the full MIR math pipeline before PTX emission: Granlund magic division, FMA contraction, tropical max fusion, tile selection, and dual-number backward kernels. No divisions by constants remain as `div.u64`/`rem.u64`; see [[gpu-math-pipeline]]. FMA emits `fma.rn.f32`.",
        ),
        Node::new(
            "spirv-vulkan",
            5,
            "Vulkan SPIR-V 1.5 backend",
            &["spirv", "vulkan", "amd", "intel", "gpu"],
            "SPIR-V generation emits vector ops, `GLSL.std.450` FMA (`GLSL_FMA`), Granlund multiply-shift division, and polyhedral local sizes. One unified generator covers all kernels with no name-based special cases.",
        ),
        Node::new(
            "roofline-dispatch",
            5,
            "Unified roofline and heterogeneous dispatch",
            &["roofline", "hetero", "dispatch", "pcie", "vram", "box"],
            "`opt_roofline` classifies loops as memory-bound or compute-bound; `opt_hetero` prices CPU, SIMD, and GPU plans. Unified dispatch selects CPU AVX2 for small tensor boxes and PTX/SPIR-V for large boxes once PCIe transfer and VRAM residency overhead is amortized; see `std/tensor.bplus`.",
        ),
        Node::new(
            "gpu-math-pipeline",
            5,
            "bpc-mir math pipeline on GPU",
            &["gpu", "math", "granlund", "egraph", "dual", "polyhedral"],
            "All `#[gpu]` functions pass through `opt_granlund`, `opt_dual_numbers`, `opt_egraph`/`opt_tropical`, `opt_polyhedral_nd`, and `opt_roofline` before PTX or SPIR-V. Metadata such as tile sizes, division plans, FMA choices, and fused max operations drives code generation directly.",
        ),
        Node::new(
            "inline-tests",
            6,
            "Honest inline tests",
            &["test", "assert", "e0525", "e0528", "e0529"],
            "Tests must call real functions and assert real expectations. Empty assertions, tautologies, hardcoded outputs (`E0528`), and tests surviving mutation (`E0529`) are rejected. Use `test \"name\" { assert(actual == expected) }`.",
        ),
        Node::new(
            "mutation-audit",
            6,
            "Mutation audit gate",
            &["mutation", "audit", "test", "e0529"],
            "`bpc test --audit <file>` mutates integer constants and operators in the implementation. A test that still passes on a degenerate mutant is rejected with `E0529`; strengthen assertions and add boundary cases.",
        ),
        Node::new(
            "sandbox-providers",
            6,
            "Provide sandboxes Fs.Mem and Clock.Manual",
            &["provide", "sandbox", "fs", "clock", "shrink"],
            "Tests can declare `provide` services such as in-memory `Fs.Mem` and deterministic `Clock.Manual`. The tester resets state per case, supports shrinking for properties, and never touches the host filesystem.",
        ),
        Node::new(
            "cegis-gate",
            6,
            "CEGIS equivalence gate",
            &["cegis", "equivalence", "verify", "granlund", "vector"],
            "In debug and audit builds, `bpc-mir` checks optimized vector and Granlund transforms against the original semantics with a CEGIS loop: candidate counterexamples from exhaustive small domains refine the proof until bit-exact equivalence holds.",
        ),
    ];
    insert_nodes(vault, &nodes);
}

pub fn add_patterns(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "pattern-arena",
            7,
            "Pattern: canonical startup arena",
            &["pattern", "arena", "init_alloc", "main"],
            "```bplus\nconst COUNT: i64 = 8\n#[init_alloc]\nfn start_arena() -> Aligned<64, [8]i64> {\n    let arena: Aligned<64, [8]i64> = [0, 0, 0, 0, 0, 0, 0, 0]\n    return arena\n}\n```\nSee [[init-alloc]] and [[pattern-vector]].",
        ),
        Node::new(
            "pattern-vector",
            7,
            "Pattern: vector loop over ranged indices",
            &["pattern", "loop", "vector", "range"],
            "```bplus\nconst LANES: i64 = 8\npure fn sum_lanes(buffer: Aligned<64, [8]i64>, count: i64[0..8]) -> i64 {\n    var total: i64 = 0\n    for index in 0..count {\n        total += buffer[index]\n    }\n    return total\n}\n```\nNamed calls and proven ranges keep the loop free of runtime bounds checks.",
        ),
        Node::new(
            "pattern-when",
            7,
            "Pattern: pure decision with when otherwise",
            &["pattern", "when", "pure", "function"],
            "```bplus\npure fn classify(value: i64) -> i64 {\n    return when {\n        value < 0 => -1,\n        value == 0 => 0,\n        otherwise => 1\n    }\n}\n```",
        ),
        Node::new(
            "pattern-vault",
            7,
            "Pattern: 7D vault access from B-Plus",
            &["pattern", "vault", "std/vault.bplus", "bitplane"],
            "```bplus\nimport \"std/vault.bplus\"\nfn main() {\n    let plane: BitPlane<256> = vault_empty()\n    let marked: BitPlane<256> = vault_insert(plane: plane, index: 3)\n    let present: bool = vault_contains(plane: marked, index: 3)\n    print_bool(present)\n}\n```\n`std/vault.bplus` mirrors `bpc-vault` using `BitPlane<256>` and one aligned arena.",
        ),
        Node::new(
            "modernize-workflow",
            7,
            "Pattern: bpc modernize workflow",
            &["modernize", "migration", "rewrite"],
            "Run `bpc modernize <path>` to preview canonical rewrites and `bpc modernize <path> --write` to apply them. It rewrites legacy ternaries, raw pointer casts, unnamed calls, and missing alignment markers. Follow with `bpc fmt`, `bpc check`, and `bpc test --audit`.",
        ),
    ];
    insert_nodes(vault, &nodes);
}
