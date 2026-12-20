# Дерево репозитория B+

Актуально на 2026-12-20. Корень — `C:\B-Plus` (в Git может быть другой путь).
Текущий компилятор — Rust workspace в `crates/`; `zig/`, `releases/`,
`benchmarks/` (кроме `.bplus`-исходников) и часть `tools/` — legacy-эпоха.
Сгенерированные каталоги `target/`, `benchmarks/build/`, `*.exe`, `*.dll` и
`*.log` описаны в `.gitignore` и в дерево не входят.

## Корень

```text
C:\B-Plus\
├── .github/workflows/        ci.yml, mirror.yml
├── .gitlab/                  remotes.json (старый GitLab-ремоут)
├── .gitlab-ci.yml            legacy CI Zig-эпохи
├── .gitignore
├── AGENTS/                   документация для агентов (см. AGENTS_TREE.md)
├── Cargo.toml                workspace: 16 крейтов, edition 2024, lints
├── Cargo.lock                только bpc-* (внешних зависимостей в workspace нет)
├── CODE_RULES.md             правила кода, стека, сборки и диагностики
├── README.md                 обзор, быстрый старт, команды (RU + EN)
├── CHANGELOG.md              история; ранние записи — Zig-эпохи
├── LICENSE                   MIT
├── llms.txt                  встроенный гайд для LLM (bpc llms / bpc init)
├── bpc.bat                   legacy-обёртка Zig-эпохи
├── build.ps1                 legacy-сборка Zig-эпохи
├── push.ps1                  вспомогательный скрипт владельца
│
├── crates/                   Rust-компилятор (см. ниже)
├── docs/                     пользовательская и справочная документация
├── examples/                 примеры .bplus для METAL/PLAN/GPU/сети
├── std/                      iter, string, vec, arena, sync, mmio, crypto, json,
│                             http, redis, pg, auth, tls, net, raw_net, packet (.bplus)
├── tests/                    e2e/ и lessons/
├── benchmarks/               исторические бенчмарки (Zig-эпоха) и .bplus-исходники
├── demo/                     сценарий демо ошибок E0418–E0428 и исправленные версии
├── fuzz/                     отдельный fuzz-крейт (libfuzzer-sys), исключён из workspace
├── tools/                    legacy PowerShell-скрипты Zig-эпохи
├── bplus-vscode/             расширение VS Code: подсветка .bplus
├── releases/                 архивы bpc 0.1.0–0.2.2 (Zig-эпоха), HISTORY.md
└── zig/                      legacy Zig 0.14.1-реализация (src/, tests/, build.zig)
```

## `crates/` — Rust workspace

Все крейты версии `1.0.0-dev`, edition 2024. Внешних зависимостей нет.
`#![forbid(unsafe_code)]` во всех крейтах, кроме `bpc-sys` (там только
SIMD-интринсики в `simd.rs` и Linux syscall/io_uring в `ffi/unix_uring.rs` с
`// SAFETY:`).

```text
crates/
├── bpc-diagnostics/          Diagnostic, ByteSpan, Severity, Stage, Edit, Fix, apply,
│                             human/JSON-рендер (12 .rs)
├── bpc-source/               SourceFile, SourceMap, LineIndex (4 .rs)
├── bpc-lexer/                токены, курсор, ключевые слова, литералы (11 .rs)
├── bpc-parser/               AST, парсер, module_loader (load_program*), arena/,
│                             closures/, derive/, mono/, parser/ (expr_asm.rs для asm!,
│                             expr_when.rs для when, item_field.rs для field, pipe.rs для ~>),
│                             traits/, comptime, defer, RAII,
│                             pipe_tests.rs, try-десугаринг (78 .rs)
├── bpc-resolver/             имена, области, импорты, Resolution, vector_names.rs (13 .rs)
├── bpc-typecheck/            типы, вывод, borrow checker (включая view structs), match,
│                             vectors (vector_ty.rs, vector_tests.rs), layout/, const_eval,
│                             CheckedProgram (39 .rs)
├── bpc-strict/               строгий чекер: checker/rules/* (E04xx/E05xx), expr_cast.rs, bit_interval.rs,
│                             plan_graph.rs, lifecycle.rs, secret.rs, extended/effects*.rs,
│                             heap_budget.rs, taint.rs, hot_path.rs (109 .rs)
├── bpc-hir/                  HIR, lower/, типы и PLAN, builtins.rs/builtins_names.rs,
│                             lower/pin.rs (21 .rs)
├── bpc-bir/                  BIR, lower/, verify (16 .rs)
├── bpc-mir/                  MIR, lower/, opt*.rs (inline, LICM, BCE, strength, algebra, assign,
│                             slot_analysis, slot_copy, range_ops, opt_range_ops.rs,
│                             opt_select*.rs (Select/CMOV: select, scan, apply, view, tests),
│                             opt_stream_fusion*.rs (fuse, loops, mem, ops, plan, apply, tests)),
│                             verify (52 .rs)
├── bpc-llvm/                 LLVM IR, аннотации памяти, emit_vector.rs, secret.rs,
│                             runtime_perf.rs, runtime_alloc.rs, fast_functions.rs (fastcc),
│                             signatures.rs (сигнатуры, атрибуты, address-taken builtins),
│                             emit_proof.rs (@llvm.assume, align 64), emit_division.rs,
│                             proof_tests.rs, driver (поиск clang, -O3 -march=native) (33 .rs)
├── bpc-backend/              нативный x64: codegen*.rs, codegen_free.rs (freestanding),
│                             emit*.rs, emit_addr_eligible.rs, emit_vector*.rs, cpu_features.rs, CMOV, regalloc*,
│                             x64/ (vector.rs, sse.rs, asm_priv.rs), layout.rs, pe.rs, elf.rs,
│                             imports.rs, runtime*.rs (asm_runtime, mmio_runtime,
│                             uring_runtime, uring_io, linux_thread, perf_runtime, perf_find,
│                             perf_checksum, raw_net_runtime, csprng_runtime, futex_runtime),
│                             win_*.rs (win_perf, win_console),
│                             freestanding_tests.rs, examples/ (96 .rs)
├── bpc-vm/                   байткод-машина, uring.rs, threads.rs, hardware.rs,
│                             stdlib_perf.rs, exec_vector.rs, exec_ops.rs, встроенные функции (26 .rs)
├── bpc-cli/                  бинарник bpc: main.rs, commands.rs, args*.rs (args_compile.rs
│                             для run/build), compile.rs (выбор LLVM/native/фолбэк),
│                             pipeline.rs, native.rs, hybrid.rs (run_llvm/build_llvm),
│                             fixer.rs, formatter.rs, doctor.rs (строка llvm), tester.rs,
│                             dump.rs, graph.rs, graph_*.rs, hlsl*.rs, explain*.rs,
│                             render.rs, diag_log.rs, llms.rs, init.rs, mcp.rs,
│                             mcp_json.rs; tests/build_command.rs, tests/lessons.rs,
│                             tests/tooling.rs, tests/differential.rs, tests/vector_copy.rs,
│                             tests/field_diff.rs, tests/stream_fusion.rs,
│                             tests/select_inline.rs (53 .rs)
├── bpc-proto/                checksum, http/, packet/, websocket; tests/, benches/ (16 .rs)
└── bpc-sys/                  сокеты, события IOCP/epoll/io_uring, ffi/, simd.rs, random.rs (17 .rs)
```

Тестовые файлы `*_tests.rs` лежат рядом с модулями; `bpc-cli` дополнительно
имеет интеграционные `tests/build_command.rs` (`bpc build` native и release),
`tests/lessons.rs` (уроки кодов), `tests/tooling.rs`
(`llms`/`init`/`mcp`, `graph`), `tests/differential.rs` (VM/native/LLVM
дифференциальные прогоны, включая векторы), `tests/vector_copy.rs`
(регрессия 32-байтовых копий в широких векторных блоках),
`tests/field_diff.rs` (zero-copy `field`/`view` в VM/native/LLVM),
`tests/stream_fusion.rs` (Stream Fusion и `~>` в VM/native) и
`tests/select_inline.rs` (регрессия ремапа операндов `Select` при инлайне).

## `docs/`

```text
docs/
├── README.md                 индекс документации
├── LANGUAGE.md               сжатый обзор языка
├── ROADMAP.md                статус, definition of done, что дальше
├── ZERO_COPY.md              раскладка, endian, GPU, сеть
├── defense/                  THESES.md, RUST_VS_BPLUS.md, DEMO.md (доклад)
└── language/
    ├── README.md, plan.md, variables.md, types.md, operators.md,
    │   control-flow.md, functions.md, collections.md, structs-enums.md,
    │   comments.md, metal.md, diagnostics.md
    └── en/                   английские версии тех же тем
```

## `examples/`

```text
examples/
├── README.md
├── hello.bplus, fib.bplus, fizzbuzz.bplus, basics.bplus, arrays.bplus,
│   slices.bplus, bounds.bplus, bounds_fail.bplus, types_lite.bplus,
│   struct_literals.bplus, mixed_structs.bplus, references.bplus, borrow.bplus,
│   pointers.bplus, floats.bplus, endian.bplus, sizeof.bplus, imports.bplus,
│   defer.bplus, inline_tests.bplus, generics.bplus, trait_bounds.bplus,
│   const_generics.bplus, closures.bplus, stage7_*.bplus, static_ranges.bplus,
│   stage3_ranges.bplus, stage4_const_arith.bplus, stage5_optimizer.bplus,
│   stage6_llvm_hybrid.bplus, stage9_unified.bplus, comptime.bplus,
│   try_operator.bplus, atomics.bplus, threads.bplus, file_io.bplus,
│   memory_strings.bplus, async_io.bplus, stage10_safety.bplus,
│   arena_handles.bplus, view_structs.bplus, crypto.bplus, json.bplus,
│   http.bplus, redis.bplus, pg.bplus, auth.bplus, tls.bplus,
│   net_helpers.bplus, div_edges.bplus, plan_timeout.bplus, freestanding_kernel.bplus,
│   loop_invariants.bplus, backend_*.bplus, stdlib.bplus, vectors.bplus
│   (векторы u8x16/u8x32/…: AVX2/SSE2)
├── imports/lib/math.bplus
├── plan/                     lock, counter, guard, guards_chain, body, statevar,
│                             stdin_events, always, prelude (.bplus)
├── net/                      echo_tcp.bplus, echo_udp.bplus
└── gpu/                      blur.bplus
```

## `tests/`, `std/`, `demo/`, `benchmarks/`

```text
tests/
├── README.md
├── e2e/
│   ├── cases.txt             79 кейсов; 3 Windows-only, 2 LLVM-режима, 1 freestanding
│   ├── run.ps1               раннер (-Bpc, по умолчанию target/debug/bpc.exe)
│   ├── expected/             78 эталонных stdout/маркера
│   ├── input/                1 файл stdin (stdin_events.txt)
│   └── sources/              3 служебных .bplus-источника
└── lessons/                  cases.txt + 14 .bplus (регрессии кодов ошибок)

std/                          iter, string, vec, arena, sync, mmio, crypto, json, http,
                              redis, pg, auth, tls, net, raw_net, packet (.bplus)

demo/
├── run-demo.ps1
├── errors/                   e0418…e0428 (демонстрация строгих ошибок)
└── fixed/                    исправленные версии

benchmarks/
├── collatz.bplus, fib.bplus, loop_sum.bplus, matmul.bplus, sieve.bplus,
│   sort.bplus (были .b+ в Zig-эпоху)
├── field_stream.bplus (потоково-полевой: field Packet : Bytes<32>,
│   BitPlane<256>, ~>, when); rust/field_stream.rs — эквивалент на [u8; 32]
├── compare.ps1 (B+ vs Rust: время и память пика, backend/LLVM probe, 2026-12-20),
│   run.ps1 (B+ vs Rust по времени), zero_copy.ps1, RESULTS.md (текущие честные
│   замеры 2026-12-20 через LLVM bpc-llvm + исторические заметки)
├── c/, cpp/, python/, rust/, zig/   исходники для сравнения
└── build/                    игнорируется Git (кэши сборки, в т.ч. Zig)
```

## `tools/` (legacy)

```text
tools/
├── bootstrap.ps1, build_runtime.ps1, clone.ps1, dump_elf.ps1,
├── dump_exe_elf.ps1, git-setup.ps1, package.ps1, release.ps1, sync.ps1
│                             скрипты Zig-эпохи, текущей сборке не нужны
└── check_dependencies.ps1    вспомогательная проверка импортов PE/ELF
```

## `fuzz/`, `bplus-vscode/`, `releases/`, `zig/`

```text
fuzz/                         [workspace] отдельный; libfuzzer-sys = "0.4";
├── Cargo.toml                targets: http_request, http_response, websocket, packet
└── fuzz_targets/

bplus-vscode/                 package.json, language-configuration.json,
                              src/extension.ts, syntaxes/bplus.tmLanguage.json, tsconfig.json

releases/                     README.md, HISTORY.md, 0.1.0/, 0.2.0/, 0.2.1/, 0.2.2/ (Zig)

zig/                          legacy Zig 0.14.1: build.zig, src/, tests/
                              не собирается текущим bpc, не удаляется без решения
```

## Правила поддержки

- Новые каталоги и файлы верхнего уровня сразу отражаются здесь и в
  `AGENTS/AGENTS_TREE.md`.
- Legacy-деревья (`zig/`, `releases/`, `tools/`, `benchmarks/`-скрипты) не
  смешиваются с Rust-компилятором и не описываются как текущие.
- Игнорируемые артефакты (`target/`, `benchmarks/build/`, `*.exe`, `*.dll`,
  `*.log`) в дерево не записываются.
