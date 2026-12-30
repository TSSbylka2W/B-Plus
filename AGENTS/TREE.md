# Дерево репозитория

срез на 2026-12-26. Корень — `C:\B-Plus` (в Git путь может отличаться).
Единственный компилятор — Rust-workspace в `crates/`. Артефакты `target/`,
`benchmarks/build/`, `*.exe`, `*.dll`, `*.log` перечислены в `.gitignore` и
в дерево не входят.

## 1. Корень

```text
C:\B-Plus\
├── .cargo/config.toml       линкер lld для x86_64-pc-windows-gnu
├── .github/workflows/ci.yml
├── .gitignore
├── AGENTS/                 документация для разработчиков и агентов (AGENTS_TREE.md)
├── Cargo.toml              workspace: 24 крейта, edition 2024, lints
├── Cargo.lock              24 bpc-* + транзитивные зависимости wgpu/pollster (bpc-neuro, 149 пакетов)
├── CODE_RULES.md           правила кода, стека, сборки, диагностики
├── README.md               обзор, сборка, команды, тесты (RU + EN)
├── CHANGELOG.md            история изменений
├── LICENSE                 MIT
├── llms.txt                встроенный гайд (bpc llms / bpc init)
├── crates/                 Rust-компилятор
├── docs/                   документация
├── examples/               примеры .bplus
├── std/                    стандартная библиотека .bplus
├── tests/                  e2e/ и lessons/
├── benchmarks/             замеры B-Plus против Rust/C/C++/Python
├── demo/                   демонстрация ошибок E0418–E0428 и исправлений
├── fuzz/                   fuzz-крейт (libfuzzer-sys), вне workspace
└── bplus-vscode/           расширение VS Code (подсветка .bplus)
```

## 2. `crates/`

Все крейты: `0.0.0.10`, edition 2024. Внешние зависимости есть только у
`bpc-neuro` (`wgpu`, `pollster` для WebGPU/WGSL); остальные 23 крейта
используют только `std`.
`#![forbid(unsafe_code)]` везде, кроме `bpc-sys` (там SIMD/SSE/AVX2 в
`simd.rs`, динамическая загрузка CUDA в `nvcuda.rs`, Linux syscall/`io_uring`
в `ffi/unix_uring.rs`, локально, с `// SAFETY:`).

```text
crates/
├── bpc-diagnostics/   Diagnostic, ByteSpan, Severity, Stage, Edit, Fix, apply,
│                      human/JSON-рендер (12 .rs)
├── bpc-source/        SourceFile, SourceMap, LineIndex (4)
├── bpc-lexer/         токены, курсор, ключевые слова, литералы (11)
├── bpc-parser/        AST, парсер, module_loader, closures/, derive/, mono/,
│                      traits/, comptime, defer, RAII, try-десугаринг,
│                      qualifiers, qualifiers_types, neuro_bits/neuro_soa,
│                      parser/{expr_asm,expr_when,item_field,pipe,item_clauses,test_item}.rs,
│                      effects_tests.rs (93)
├── bpc-resolver/      имена, области, импорты, Resolution (13)
├── bpc-typecheck/     типы, вывод, borrow checker, view structs, match,
│                      vectors, vector_element, layout/ (включая layout/gpu.rs:
│                      E0325/E0327), const_eval, qualifiers,
│                      checker/{ops,builtins_simd,builtins_io,gpu_builtins,
│                      scan_methods}.rs (SIMD/GPU builtin'ы, `scan_eq`/`shuffle_lut`,
│                      `parallel_batch`), CheckedProgram (58)
├── bpc-strict/        checker/rules/* (включая capabilities_needs.rs), bit_interval,
│                      plan_graph, lifecycle,
│                      secret, effects, heap_budget, taint, hot_path (116)
├── bpc-hir/           HIR, lower/, типы и PLAN, builtins, builtins_names,
│                      builtins_lookup, lower/pin.rs, lower/scan_calls.rs
│                      (десугаринг scanner builtin'ов) (24)
├── bpc-bir/           BIR, lower/, verify (16)
├── bpc-mir/           MIR, lower/, lower/scan.rs, opt* (inline, LICM, BCE,
│                      strength, algebra, assign, slot_* (analysis/copy/range), range_ops, select*,
│                      stream_fusion*, ctfe*, dse, tiling, tiling_loops,
│                      opt_closed_form*, opt_lattice*, opt_monoid*,
│                      opt_polyhedral* (включая wavefront*), opt_gosper*,
│                      opt_hw_model, opt_hw_plan, opt_contraction*,
│                      opt_multiversion*, opt_string_{cfg,fresh,escape,live,
│                      free,apply}, opt_sat/superopt*/egraph*, opt_tropical*,
│                      opt_conv_fft*, opt_dual_numbers, opt_if_convert, opt_parity, opt_granlund*, opt_roofline*,
│                      opt_qualifier_facts, opt_unique_reuse, opt_inline_tests,
│                      opt_licm_order_tests,
│                      opt_buffer_coloring, opt_soa_narrowing, opt_match_vectorize,
│                      opt_egraph_global/cost/rules_ops, opt_neuro_*,
│                      opt_cfg_thread, opt_hetero{,_plan,_tests},
│                      opt_soa_{addr,fields,init,layout,model,scan,tests,zero,
│                      zero_ranges}, opt_synth_{bridge,bridge_tests,expr,facts},
│                      opt_whole_{apply,clone,consts,program,program_tests,sites}),
│                      verify_{xray,taint,memory,memory_geom,dual,dual_rules,cfg,
│                      resources,system,system_tests}, verify, fuzz_gen/ops/shrink (251)
├── bpc-llvm/          LLVM IR, аннотации, emit_{select,vector,proof,division,
│                      scan,rotate,store}, SSA по Брауну (ssa.rs, ssa_cfg.rs),
│                      liveness/pruned phi (ssa_live.rs) и phi в emit_fn.rs,
│                      alias.scope/noalias слотов/параметров/sret/аллокаций
│                      (analysis_origin.rs), inbounds-GEP, malloc/calloc и
│                      align 16, fast_functions, signatures, secret, runtime_*
│                      (alwaysinline/memory(...) для MemRead*/Write*/Set/Copy),
│                      runtime_string, runtime_sync, runtime_thread,
│                      64-битный некомпактный rotate, общий #2
│                      target-features (+avx2,+bmi2,+popcnt,+aes),
│                      llvm.loop.align 64 для заголовков циклов,
│                      driver (BPC_CLANG/PATH, -O3 -march=native), proof_tests,
│                      sync_tests, optimization_tests (46)
├── bpc-backend/       x64-кодоген, codegen_{pe,dll,free}, emit*, emit_scan,
│                      emit_vector*, emit_vector_simd* (SSE2/AVX2/скаляр),
│                      regalloc*, x64/{vector,vector_float,sse,asm_priv},
│                      simd_runtime, cpu_features, perf_{find,find_byte,checksum,runtime},
│                      gpu_fma, gpu_inline{,_remap}, ptx/ (PTX 8.8),
│                      spirv/ (SPIR-V 1.5, subgroup, vec_simd, validate),
│                      metal_transport, layout, pe, elf, imports, imports_table,
│                      exports, file_dir/{sort,unix_list,unix_make,win_list,win_make}
│                      (`file_list`/`file_make_dir`), runtime* (asm, mmio,
│                      uring, linux_thread, perf, raw_net, csprng, futex),
│                      bsp_runtime, win_*, verify_clobber{,_tests},
│                      assembler_tests (197)
├── bpc-vm/            байткод-VM, uring, threads, hardware, stdlib_perf,
│                      exec_* (включая exec_scan) (30)
├── bpc-verify/        ось 7: дифференциальный суд VM/native x64/LLVM/GPU,
│                      generator/mutator/campaign/shrinker, clobber-отчёт (5)
├── bpc-cli/           main, commands, args*, compile, pipeline, native, hybrid,
│                      fixer, formatter, doctor, tester, verify, dump, graph*,
│                      hlsl*, ptx/spirv/gpu-bench (gpu_cmd*), gpu_exec*,
│                      neuro_cmd/neuro_train/neuro_agent*, explain*, render,
│                      diag_log, llms, init, mcp*, check_cache*;
│                      tests/{build_command,lessons,tooling,differential,
│                      differential_float_vectors,support,vector_copy,
│                      field_diff,stream_fusion,select_inline,simd_builtins,
│                      neuro_algebra,file_dirs,verify_command} (131)
├── bpc-proto/         checksum, http/, packet/, websocket, tests/, benches/ (16)
├── bpc-synth/         e-graph/алгебраический синтез выражений (17)
├── bpc-neuro/         SNN/7D/STDP, WGSL (gpu_snn, gpu_brain, snn_*),
│                      synapse_batch, verify_pool/iron_oracle/compiler_repair,
│                      neuro_agent, hard_v2/hard_benchmark (191)
├── bpc-vault/         7D vault BPV7, BM25, embedding, briefing (73)
├── bpc-services/      Clock/Fs/Net/Random/Stdio, ProviderPlan, FixedRng (5)
├── bpc-lsp/           LSP 2.0 JSON-RPC (9)
├── bpc-mcp-host/      MCP-хост (2)
├── bpc-mem-mcp/       MCP-сервер памяти 7D (11)
└── bpc-sys/           сокеты, IOCP/epoll/io_uring, ffi/, simd, nvcuda,
                       random, topology (43)
```

Интеграционные тесты `bpc-cli`: `build_command` (`bpc build` native и
release), `lessons` (коды ошибок), `tooling` (`llms`/`init`/`mcp`/`graph`),
`differential` (VM/native/LLVM, включая векторы и scanner builtin'ы
`scan_eq`/`shuffle_lut`),
`differential_float_vectors` (плавающие векторы и `contract` для FMA; общий
`support`), `vector_copy`
(32-байтовые копии в широких векторных блоках), `field_diff`
(zero-copy `field`/`view`), `stream_fusion` (Stream Fusion и `~>`),
`select_inline` (ремап операндов `Select` при инлайне), `file_dirs`
(`file_list`/`file_make_dir` в VM, native и LLVM), `verify_command`
(7-осевой `bpc verify`, `V1-CAST-LOSS` и справка). Ось 7 дифференциального
суда живёт в `bpc-verify` (генератор, мутатор, кампания, шаринкер).

В `bpc-mir` проверка корректности MIR (`verify_one`) включена в debug-сборках
после ключевых проходов; `opt_ctfe_tests`, `opt_inline_tests`,
`opt_licm_order_tests`, `opt_lattice_tests`, `opt_monoid_tests`, `opt_hw_plan_tests`,
`opt_contraction_tests`, `opt_gosper_tests`, `opt_qualifier_tests`,
`opt_polyhedral_tests`,
`opt_polyhedral_eval_tests`, `opt_polyhedral_gate_tests`, `opt_select_tests`,
`opt_if_convert_tests`, `opt_parity_tests`, `opt_granlund_tests`, `opt_roofline_tests`
(включая запрет if-conversion для сравнений `i8`/`u8` с константой и
сворачивание бриллианта с общим пустым `else`-блоком) и
`opt_fuzz_tests`
(детерминированный генератор `opt_fuzz_gen`/`opt_fuzz_ops`, дифференциальное
сравнение VM до/после оптимизаций) дополнены сворачиванием константных циклов,
DSE, ремапом `ScanEq`/`ShuffleLut` при инлайне и минимизатором
`opt_fuzz_shrink`. Проход `opt_string_free.rs` (анализ `opt_string_{cfg,fresh,
escape,live,apply}.rs`) вставляет `mem_free` на последнем использовании
неэкранированных временных строк. Loop tiling (`opt_tiling_tests`), свёртка
константных циклов и DSE покрыты тестами семантического равенства и структуры.
В `bpc-llvm` `optimization_tests` проверяют метаданные циклов,
fast-math-флаги (`contract`, `reassoc`), `dereferenceable(N)`, векторный
`select`, `alias.scope`/`noalias` слотов, независимые `&mut`-параметры и
свежие аллокации (shared `&T` могут алиасить), `align 16` слотов ≥ 32 байт,
`inbounds` на GEP и IR-маркеры scanner builtin'ов; `proof_tests` — косвенный вызов после переприсваивания
указателя на функцию; `sync_tests` — LLVM-интринсики атомиков/мьютекса и
символы потокового рантайма для Windows и Linux.

## 3. `docs/`

```text
docs/
├── README.md          индекс документации
├── FORMAL.md          формальная модель: Def/Th/Inv/Emp, §8 проходы
├── LANGUAGE.md        хартия языка v1
├── LANGUAGE_MODEL.md  математическая модель языка, SIMD/GPU-домены
├── MATH.md            сводка формул и констант
├── OPTIMIZATION.md    MIR-проходы, синтез, планирование
├── RUNTIME.md         бэкенды, SIMD, PTX/SPIR-V/HLSL, nvcuda, рантайм
├── NEURO.md           bpc-neuro: SNN, WGSL, GPU-батчи, оракулы
├── VAULT.md           7D vault и MCP-память
├── TOOLING.md         CLI, fmt/fix, explain, LSP/MCP, GPU-команды
├── ROADMAP.md         статус, критерии, дальнейшие шаги
├── ZERO_COPY.md       раскладка, endian, GPU, сеть
├── defense/           THESES.md, RUST_VS_BPLUS.md, DEMO.md
└── language/
    ├── README.md, plan.md, variables.md, types.md, operators.md,
    │   control-flow.md, functions.md, collections.md, structs-enums.md,
    │   comments.md, metal.md, diagnostics.md
    └── en/            английские версии тех же тем
```

## 4. `examples/`

```text
examples/
├── README.md
├── hello, fib, fizzbuzz, basics, arrays, slices, bounds, bounds_fail,
│   types_lite, struct_literals, mixed_structs, references, borrow, pointers,
│   floats, endian, sizeof, imports, defer, inline_tests, generics,
│   trait_bounds, const_generics, closures, stage7_*, static_ranges,
│   stage3_ranges, stage4_const_arith, stage5_optimizer,
│   stage6_llvm_hybrid, stage9_unified, comptime, try_operator, atomics,
│   threads, file_io, memory_strings, async_io, stage10_safety,
│   arena_handles, view_structs, crypto, json, http, redis, pg, auth, tls,
│   net_helpers, div_edges, plan_timeout, freestanding_kernel,
│   loop_invariants, backend_*, stdlib, vectors (.bplus)
├── imports/lib/math.bplus
├── plan/              lock, counter, guard, guards_chain, body, statevar,
│                      stdin_events, always, prelude (.bplus)
├── net/               echo_tcp.bplus, echo_udp.bplus
└── gpu/               blur.bplus
```

## 5. `tests/`, `std/`, `demo/`, `benchmarks/`

```text
tests/
├── README.md
├── e2e/
│   ├── cases.txt      82 кейса: 3 Windows-only, 2 LLVM, 1 freestanding
│   ├── run.ps1        раннер (-Bpc, -Target; tmp в target/e2e-tmp)
│   ├── expected/      79 эталонов stdout/маркеров
│   ├── input/         stdin_events.txt
│   └── sources/       3 служебных .bplus (включая ffi_forbidden)
└── lessons/           cases.txt + 14 .bplus (регрессии кодов)

std/                   iter, string, vec, arena, sync, mmio, crypto, json,
                       http, redis, pg, auth, tls, net, raw_net, packet (.bplus);
                       arena: Arena<T>/Handle<T> с поколениями, O(1) free-list
                       и двумя блоками памяти (values + stamps/links);
                       sync: lock-free MPMC по Вийкову (seq-массив, 64-байтный
                       паддинг, CAS/spin), channel_close/channel_free;
                       crypto: sha256_rotr с маской слова до 32 бит

demo/
├── run-demo.ps1
├── errors/            e0418…e0428
└── fixed/             исправленные версии

benchmarks/
├── collatz, fib, loop_sum, matmul, sieve, sort (.bplus)
├── field_stream.bplus (field Packet : Bytes<32>, BitPlane<256>, ~>, when)
├── matmul_large.bplus (512×512 cache-heavy matmul, ~2 МБ на матрицу)
├── conv2d_stencil.bplus (3×3 Gaussian stencil, 160×160, 1024 итерации)
├── lz_compress.bplus (LZ77 hash-chain, 32K корзин, 256 KiB × 4)
├── arena_tree.bplus (500k узлов × 4, std/arena.bplus free-list)
├── simd_hashmap.bplus (SwissTable-подобная, группы 16 байт, scan_eq)
├── http_json_serde.bplus (50k JSON + HTTP, std/json.bplus)
├── work_stealing_queue.bplus (thread_pool_new, 512 неравномерных задач)
├── regex_dfa.bplus, raytrace_bvh.bplus, sobel_blur_simd.bplus,
│   astar_grid.bplus, sha256_blocks.bplus, mpmc_pipeline.bplus (6 новых пар)
├── rust/field_stream.rs (эквивалент на [u8; 32])
├── rust/matmul_large.rs (эквивалент на плоских Vec<i64>)
├── rust/conv2d_stencil.rs, lz_compress.rs, arena_tree.rs,
│   simd_hashmap.rs, http_json_serde.rs, work_stealing_queue.rs
├── rust/regex_dfa.rs, raytrace_bvh.rs, sobel_blur_simd.rs,
│   astar_grid.rs, sha256_blocks.rs, mpmc_pipeline.rs
├── compare.ps1 (время, latency/throughput, RSS, backend, llvm probe)
├── run.ps1, zero_copy.ps1, RESULTS.md
├── c/, cpp/, python/, rust/   исходники для сравнения
└── build/             игнорируется Git
```

## 6. `fuzz/` и `bplus-vscode/`

```text
fuzz/                  [workspace] отдельный; libfuzzer-sys = "0.4";
├── Cargo.toml         targets: http_request, http_response, websocket, packet
└── fuzz_targets/

bplus-vscode/          package.json, language-configuration.json,
                       src/extension.ts, syntaxes/bplus.tmLanguage.json,
                       tsconfig.json
```

## 7. Правила поддержки

- Новые каталоги и файлы верхнего уровня отражаются здесь и в
  `AGENTS/AGENTS_TREE.md`.
- Единственная реализация компилятора — Rust-крейты в `crates/`; удалённые
  Zig-пути и скрипты не возвращаются в сборку, CI и документацию.
- Игнорируемые артефакты в дерево не записываются.
