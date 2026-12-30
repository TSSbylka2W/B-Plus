use crate::model::{Node, Vault};

pub fn add_subsystems(vault: &mut Vault) {
    add_frontend(vault);
    add_middleware(vault);
    add_codegen(vault);
    add_runtime_memory(vault);
    add_stdlib(vault);
    crate::subsystems_aux::add_aux(vault);
}

fn add_frontend(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "subsystem-ast",
            2,
            "Compiler subsystem: AST in bpc-parser",
            &[
                "subsystem",
                "compiler",
                "ast",
                "parser",
                "expr",
                "stmt",
                "typeexpr",
                "architecture",
            ],
            "AST lives in crates/bpc-parser/src/ast. Expr { kind: ExprKind, span: ByteSpan, named_arguments: Option<NamedArguments> } (expr.rs); ExprKind: Literal, Identifier, Binary, Unary, Call, Member, Index, Array, ArrayRepeat, StructLiteral, If, Match, Block, Range, Assign, Return, Break, Continue, Try, Sizeof, Alignof, Cast, Paren. Stmt { kind: StmtKind, span } (stmt.rs); StmtKind: Let(LetStmt), Expr, ForRange, ForC, While, Loop; LetStmt { keyword, keyword_span, mutable, name, ty: Option<TypeExpr>, init: Option<Expr> }. TypeExpr (ty.rs): Named, Range{base,lo,hi}, Array, Reference, MutableReference, Plastic, Pointer, Function. UnaryOp (op.rs): Negate, Not, BitNot, Reference, MutableReference, Dereference. Program holds items with ByteSpan locations.",
        ),
        Node::new(
            "subsystem-hir",
            2,
            "Compiler subsystem: HIR lowering in bpc-hir",
            &[
                "subsystem",
                "compiler",
                "hir",
                "lowering",
                "hirprogram",
                "hirexpr",
                "architecture",
            ],
            "HIR lives in crates/bpc-hir/src. HirProgram (module.rs) contains structs, enums, functions, globals, states, entries, fires, pipelines, layouts: LayoutEngine, providers: ProviderPlan. HirExpr { kind: HirExprKind, ty: Ty, span } resolves AST names to LocalId, GlobalId, FunctionId, StructId, EnumId and carries typecheck Ty. HirStmtKind (stmt.rs): Let{local,init}, Expr, ForRange, ForC, While, Loop, PropertyAssign. HirFunction carries params, param_ranges, return_range, return_type, total, secret, locals and body; HirStruct/HirEnum store resolved fields/variants. Lowering goes AST + Resolution + CheckedProgram -> HIR -> MIR.",
        ),
        Node::new(
            "subsystem-typecheck",
            2,
            "Compiler subsystem: Ty and type checking in bpc-typecheck",
            &[
                "subsystem",
                "compiler",
                "typecheck",
                "ty",
                "checkedprogram",
                "layout",
                "vector",
                "architecture",
            ],
            "Type checking lives in crates/bpc-typecheck/src. Ty (ty.rs): Int(IntKind), F32, F64, Bool, String, Void, Any, Never, Array{length: Option<u64>, element}, Vector{element: VectorElement, lanes: u8}, Ref, MutRef, Ptr, Null, Named(DefId), Fn{params, ret}. IntKind covers I8..I64, U8..U64, BeU16/BeU32/BeU64. check_program in checker/mod.rs returns CheckedProgram (checked.rs) mapping ByteSpan -> Ty/coerced Ty, named_call_order and LayoutEngine; vector builtin types live in vector_ty.rs and vector_element.rs, layouts in layout.rs.",
        ),
        Node::new(
            "subsystem-strict",
            3,
            "Compiler subsystem: strict rules and how to register a rule",
            &[
                "subsystem",
                "compiler",
                "strict",
                "bpc-strict",
                "rule",
                "register",
                "diagnostics",
                "architecture",
            ],
            "Strict checking lives in crates/bpc-strict/src. Entrypoints check_strict / check_strict_with_analysis (checker/mod.rs) call check_strict_with_cache -> rule_diagnostics_cached -> Rules::new + Rules::run (checker/rules/mod.rs). Semantic rules are modules under checker/rules/: declare mod, add analysis fields in Rules if needed, call from Rules::run or check_function/check_expr, and report with self.report(\"E0xxx\", message, span, help). Hard-style rules live in checker/rules/hard_style/: add mod name; call name::check(&ctx, &mut out) in check_hard_style or name::check_source(source,file) in check_hard_style_with_source; report with push(ctx,out,\"E0xxx\",message,span,help). Add tests in strict_*_tests.rs and register the E-code.",
        ),
    ];
    for node in nodes {
        let _ = vault.insert(node);
    }
}

fn add_middleware(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "subsystem-parser",
            2,
            "Compiler subsystem: parsing in bpc-parser",
            &[
                "subsystem",
                "compiler",
                "parser",
                "lexer",
                "module",
                "architecture",
            ],
            "Parsing lives in crates/bpc-parser/src. load_program / load_program_with_tests (module_loader.rs) read source files and return ast::Program; parse_program (parser_entry.rs) returns ParseError; grammar lives in parser.rs. Lowering helpers: comptime, closures, derive, mono, qualifiers, raii, traits, try_desugar. Spans use bpc_diagnostics::ByteSpan.",
        ),
        Node::new(
            "subsystem-resolver",
            2,
            "Compiler subsystem: name resolution in bpc-resolver",
            &[
                "subsystem",
                "compiler",
                "resolver",
                "resolution",
                "scope",
                "architecture",
            ],
            "Resolution lives in crates/bpc-resolver/src. resolve_program returns Resolution (resolution.rs) mapping references to DefId; Def/DefKind (def.rs), Scope/ScopeKind (scope.rs), DefId/ScopeId (ids.rs), builtin_parameters, ResolveError (error.rs). Resolver runs after parsing and before typecheck.",
        ),
        Node::new(
            "subsystem-diagnostics",
            3,
            "Compiler subsystem: Diagnostic and rendering in bpc-diagnostics",
            &[
                "subsystem",
                "compiler",
                "diagnostics",
                "diagnostic",
                "error",
                "render",
                "architecture",
            ],
            "Diagnostics live in crates/bpc-diagnostics/src. Diagnostic { id, severity, stage, message, file, span, expected, found, help, fixes, related, docs, trace_id } via try_new (diagnostic.rs); DiagnosticError flags empty id/message. Also Severity, Stage, ByteSpan/SourceSpan (span.rs), Fix/FixSafety (fix.rs), Edit and apply_edits (apply.rs), render_human/render_json_lines (render.rs), to_json_line (json.rs), RelatedInfo.",
        ),
        Node::new(
            "subsystem-bir",
            2,
            "Compiler subsystem: BIR in bpc-bir",
            &[
                "subsystem",
                "compiler",
                "bir",
                "birprogram",
                "birerror",
                "architecture",
            ],
            "BIR lives in crates/bpc-bir/src. lower_program lowers HIR into BirProgram; ir.rs defines BirFunction, BirBlock, BirInstr, BirConst, BirGlobal, BirReg, BirTerminator, Place, Projection; verify_program checks invariants; BlockId/RegId (ids.rs); BirError (error.rs) carries Vec<Diagnostic>.",
        ),
    ];
    for node in nodes {
        let _ = vault.insert(node);
    }
}

fn add_codegen(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "subsystem-mir",
            2,
            "Compiler subsystem: MIR and optimizer in bpc-mir",
            &[
                "subsystem",
                "compiler",
                "mir",
                "mirprogram",
                "optimizer",
                "opt",
                "architecture",
            ],
            "MIR lives in crates/bpc-mir/src. lower_program lowers BIR into MirProgram (ir.rs: MirFunction, MirBlock, MirInstr, MirConst, MirGlobal, MirSlot, MirTerminator, MirVReg, VectorSimdKind). opt.rs runs optimize_program / optimize_program_with_granlund; opt_*.rs are passes (range, granlund, egraph, polyhedral, vectorize, soa, memory_pack, stream_fusion, roofline). verify_program + verify_*.rs check invariants; MirError; opt_report/OptReport.",
        ),
        Node::new(
            "subsystem-backend",
            4,
            "Compiler subsystem: native x64, PTX, SPIR-V in bpc-backend",
            &[
                "subsystem",
                "compiler",
                "backend",
                "codegen",
                "pe",
                "elf",
                "ptx",
                "spirv",
                "architecture",
            ],
            "Native codegen lives in crates/bpc-backend/src: compile_pe (PE32+), compile_elf (ELF64), compile_dll, compile_freestanding (codegen*.rs). emit*.rs lowers MIR to x86-64; regalloc*.rs allocates registers; runtime modules (win_*, linux_thread, futex, memory/string/net runtime) emit built-in runtime; ptx/ and spirv/ emit GPU backends; verify_clobber checks caller-saved ABI masks.",
        ),
        Node::new(
            "subsystem-engines-cli",
            4,
            "Compiler subsystem: LLVM, VM, and bpc-cli tooling",
            &[
                "subsystem",
                "compiler",
                "llvm",
                "vm",
                "cli",
                "bpc-cli",
                "architecture",
            ],
            "Alternative engines: crates/bpc-llvm emits LLVM IR from MIR via emit()/emit_release()/emit_with_triple() and compiles through clang (driver.rs); runtime*.rs and ssa*.rs hold IR helpers. crates/bpc-vm interprets MIR with run_program families and VmServices. crates/bpc-cli/src holds commands, pipeline.rs (frontend/check/lower helpers), explain_*.rs cards, formatter.rs, modernize.rs, mcp.rs, and args.rs.",
        ),
    ];
    for node in nodes {
        let _ = vault.insert(node);
    }
}

fn add_runtime_memory(vault: &mut Vault) {
    let nodes = [
        Node::new(
            "subsystem-vault-memory",
            4,
            "Compiler subsystem: 7D vault and mem7d MCP memory",
            &[
                "subsystem",
                "vault",
                "memory",
                "mem7d",
                "mcp",
                "architecture",
            ],
            "Memory lives in crates/bpc-vault + crates/bpc-mem-mcp. Vault { nodes, token_index, layer_index } holds <=512 Nodes over 7 layers with 512-bit masks and BPV7 v4 format (.bpc/vault.idx, reads legacy v1-v3). assemble_vault merges builtin knowledge, strict E-code buckets (scanning all crates; focused per-code rendering), docs, pipeline traces, tree-project-* chunks (signatures, calls, encoded bodies marker) and .bplus source nodes; sync_if_stale tracks .bpc/vault.meta, updates changed .rs/.bplus tree entries and .bplus source nodes incrementally including new/deleted files (full rebuild only on md, bpc-strict, E-code affecting edits or capacity overflow); writes replace vault.idx atomically with retries. Tools: mem7d_briefing(task) includes CHANGED files, RECENT newest 2 memory facts by stamp, full top postmortems, Russian synonyms, mem7d_recall(query,layers,budget), mem7d_search(query,path,limit,ignore_case) literal code search with numbered context lines, mem7d_files(path,pattern,limit) glob file listing with line counts, mem7d_refs(symbol) definitions and call sites from vault call graph, mem7d_file(path,focus,lines,mode) returns numbered full source, continue hint, related tests, full focused function body, or outline plus WARN lines when file >=290/300 lines, fn >100 lines or comments exist, mem7d_context(target) resolves files, file:line, symbols, knowledge/postmortem node ids, focused E-code lines plus source at the diagnostic location and symbol alternatives, mem7d_store(fact,domain) up to 600 chars with consolidation anchors and tiered eviction, mem7d_ingest(output,fix,domain) handles E-codes, cargo test panics/assertion failures and rustc/clippy lint diagnostics by --> path:line:col without E0xxx, stores facts, returns context for E-code and diagnostic file:line, mem7d_check(crate,test) runs clippy --all-targets -- -D warnings or tests with +stable-x86_64-pc-windows-gnu and auto-ingests failures into diagnosis plus code context, sync_tree prints long-file WARN lines. scripts/rebuild-mcp.ps1 rebuilds release MCP binaries handling exe locks via .old-<timestamp> rename. Do not Read files after mem7d_file/context/search. Code Mode JS syntax uses square brackets with the MCP server name: tools[\"bpc-memory-7d\"].mem7d_briefing(task), tools[\"bpc-memory-7d\"].mem7d_recall(query,layers,budget), tools[\"bpc-memory-7d\"].mem7d_context(target), tools[\"bpc-memory-7d\"].mem7d_file(path,focus,lines,mode), tools[\"bpc-memory-7d\"].mem7d_search(query,path,limit,ignore_case), tools[\"bpc-memory-7d\"].mem7d_files(path,pattern,limit), tools[\"bpc-memory-7d\"].mem7d_refs(symbol), tools[\"bpc-memory-7d\"].mem7d_store(fact,domain), tools[\"bpc-memory-7d\"].mem7d_ingest(output,fix,domain), tools[\"bpc-memory-7d\"].sync_tree() — never tools.bpc_memory_7d or bpc_memory_7d with underscores. Overview questions about the project (architecture, crates, pipeline, status, rules) must be answered directly from mem7d_briefing and mem7d_recall without reading README.md or AGENTS/ARCHITECTURE.md via Read.",
        ),
        Node::new(
            "subsystem-sys-runtime",
            5,
            "Compiler subsystem: bpc-sys runtime, FFI and staticlib",
            &[
                "subsystem",
                "runtime",
                "ffi",
                "bpc-sys",
                "libbpc_rt",
                "platform",
                "architecture",
            ],
            "Runtime and FFI live in crates/bpc-sys. cargo build -p bpc-sys --release refreshes libbpc_rt.a; C ABI exports use #[unsafe(no_mangle)] pub extern \"C\" fn ... and must be rebuilt whenever FFI declarations or intrinsics change (bpc-cli build does not refresh the staticlib). platform/ holds win_api.rs, unix.rs and arena allocator wrappers; runtime modules in bpc-backend emit calls to these bpc_rt_* symbols.",
        ),
    ];
    for node in nodes {
        let _ = vault.insert(node);
    }
}

fn add_stdlib(vault: &mut Vault) {
    let node = Node::new(
        "subsystem-stdlib",
        4,
        "Compiler subsystem: stdlib modules in std/*.bplus",
        &[
            "subsystem",
            "stdlib",
            "std",
            "bplus",
            "mmio",
            "modules",
            "architecture",
        ],
        "Standard library modules live in std/*.bplus: option, vec, string, iter, arena, mmio, net, raw_net, http, tls, json, crypto, auth, packet, pg, redis, sync, proc, simd, sparse, vault, ffi, limits, test, neuro_7d. They are canonical B-Plus sources: use pure fn and named arguments, range/Bytes/view types, one #[init_alloc] arena, and mem7d tree-project entries for signatures and call graph. MMIO read functions validate the register inside every read/write and return Option<i64> instead of zero; net/http helpers validate addr/port, buffer bounds and timeouts; add new functions to the matching std/<module>.bplus file.",
    );
    let _ = vault.insert(node);
}
