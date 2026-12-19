# Дерево репозитория B+

Актуально на 2026-12-19. Корень — `C:\B-Plus` (в Git может быть другой путь).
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
├── bpc.bat                   legacy-обёртка Zig-эпохи
├── build.ps1                 legacy-сборка Zig-эпохи
├── push.ps1                  вспомогательный скрипт владельца
│
├── crates/                   Rust-компилятор (см. ниже)
├── docs/                     пользовательская и справочная документация
├── examples/                 примеры .bplus для METAL/PLAN/GPU/сети
├── std/                      iter.bplus, string.bplus, vec.bplus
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
SIMD-интринсики в `simd.rs` с `// SAFETY:`).

```text
crates/
├── bpc-diagnostics/          Diagnostic, ByteSpan, Severity, Stage, Edit, Fix, apply,
│                             human/JSON-рендер (12 .rs)
├── bpc-source/               SourceFile, SourceMap, LineIndex (4 .rs)
├── bpc-lexer/                токены, курсор, ключевые слова, литералы (11 .rs)
├── bpc-parser/               AST, парсер, module_loader (load_program*), arena/,
│                             closures/, derive/, mono/, parser/, traits/,
│                             comptime, defer, RAII, try-десугаринг (71 .rs)
├── bpc-resolver/             имена, области, импорты, Resolution (12 .rs)
├── bpc-typecheck/            типы, вывод, borrow checker, match, layout/,
│                             const_eval, CheckedProgram (34 .rs)
├── bpc-strict/               строгий чекер: checker/rules/* (E04xx/E05xx),
│                             PLAN/pipeline, доказанные индексы (89 .rs)
├── bpc-hir/                  HIR, lower/, типы и PLAN (19 .rs)
├── bpc-bir/                  BIR, lower/, verify (15 .rs)
├── bpc-mir/                  MIR, lower/, opt*.rs (inline, LICM, BCE, strength),
│                             verify (35 .rs)
├── bpc-llvm/                 LLVM IR, аннотации памяти, driver (clang) (22 .rs)
├── bpc-backend/              нативный x64: codegen*.rs, emit*.rs, regalloc*,
│                             x64/, layout.rs, pe.rs, elf.rs, imports.rs,
│                             runtime*.rs, win_*.rs, examples/ (72 .rs)
├── bpc-vm/                   байткод-машина и встроенные функции (16 .rs)
├── bpc-cli/                  бинарник bpc: main.rs, commands.rs, args*.rs,
│                             pipeline.rs, native.rs, hybrid.rs, fixer.rs,
│                             formatter.rs, doctor.rs, tester.rs, dump.rs,
│                             graph.rs, hlsl*.rs, explain*.rs, render.rs,
│                             diag_log.rs; tests/lessons.rs (33 .rs)
├── bpc-proto/                checksum, http/, packet/, websocket; tests/, benches/ (16 .rs)
└── bpc-sys/                  сокеты, события IOCP/epoll/io_uring, ffi/, simd.rs (15 .rs)
```

Тестовые файлы `*_tests.rs` лежат рядом с модулями; `bpc-cli` дополнительно
имеет интеграционный `tests/lessons.rs`, прогоняющий `tests/lessons/`.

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
│   try_operator.bplus, ffi.bplus, callbacks.bplus, atomics.bplus,
│   threads.bplus, file_io.bplus, memory_strings.bplus, async_io.bplus,
│   loop_invariants.bplus, backend_*.bplus, stdlib.bplus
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
│   ├── cases.txt             62 кейса; 4 Windows-only, 2 LLVM-режима
│   ├── run.ps1               раннер (-Bpc обязателен для Rust-бинарника)
│   ├── expected/             61 эталонный stdout
│   ├── input/                1 файл stdin (stdin_events.txt)
│   └── sources/              2 служебных .bplus-источника
└── lessons/                  cases.txt + 14 .bplus (регрессии кодов ошибок)

std/                          iter.bplus, string.bplus, vec.bplus

demo/
├── run-demo.ps1
├── errors/                   e0418…e0428 (демонстрация строгих ошибок)
└── fixed/                    исправленные версии

benchmarks/
├── collatz.bplus, fib.bplus, loop_sum.bplus, matmul.bplus, sieve.bplus,
│   sort.bplus (были .b+ в Zig-эпоху)
├── compare.ps1, run.ps1, zero_copy.ps1, RESULTS.md (исторические замеры)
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
