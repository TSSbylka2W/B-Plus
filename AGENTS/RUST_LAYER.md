# Rust-слой: границы и правила

Компилятор B-Plus целиком реализован на Rust: workspace из 24 крейтов в
`crates/`, edition 2024, `0.0.0.10`. Ядро компилятора не использует внешних
крейтов; `bpc-neuro` подключает `wgpu` и `pollster` для WebGPU/WGSL
(остальные 23 крейта — только `std`). Нативный путь не требует LLVM, libc,
CRT или внешнего линкера; `clang` нужен только явному LLVM-режиму и
`--release` на host-цели.

## 1. Крейты

| Крейт | Ответственность | Ключевые инварианты |
|-------|-----------------|---------------------|
| `bpc-diagnostics` | коды, спаны, `Diagnostic`, `Edit`/`Fix`, `apply_edits`, рендер | `validate`; детерминированная сортировка |
| `bpc-source` | `SourceFile`, `SourceMap`, `LineIndex` | `offset ↦ (row, col)` по `LineIndex` |
| `bpc-lexer` | токенизация | максимальное поглощение; спаны монотонны |
| `bpc-parser` | AST, парсер, `load_program`, десугаринги | фиксированная точка импортов; непересекающиеся спаны файлов |
| `bpc-resolver` | имена, области, импорты | каждая ссылка имеет ровно один `DefId` |
| `bpc-typecheck` | типы, вывод, borrow checker, layout, const-eval, `match`, SIMD/GPU builtin'ы | займы по `perm : Place → 2^{R,W,F}`; GPU-layout `E0325`/`E0327` |
| `bpc-strict` | правила `E04xx`/`E05xx`, PLAN/pipeline | абстрактная интерпретация `A = (E,C,Λ,T,K)` |
| `bpc-hir` | HIR, `HirPipeline` | типы функций известны до понижения тел |
| `bpc-bir` | BIR, PLAN-машина, верификатор | верификатор вызывается тестами, не CLI |
| `bpc-mir` | MIR, оптимизации, верификатор | `verify_program` — структурный предикат |
| `bpc-llvm` | LLVM IR, аннотации, запуск `clang` | только host-триплет |
| `bpc-backend` | x64-кодоген, PE32+/ELF64/DLL, SIMD-рантайм, PTX/SPIR-V, рантаймы | `TOTAL=60`, `DESCRIPTOR_SIZE=80`, `IAT_SIZE=480`; PTX `.version 8.8`/`sm_120`, SPIR-V 1.5 |
| `bpc-vm` | байткод-VM, встроенные функции, SIMD-операции | эталон для дифференциальных тестов; нативный путь её не использует |
| `bpc-verify` | ось 7: дифференциальный суд VM/native/LLVM/GPU, генератор, мутатор, кампания, шаринкер | GPU только через `BPC_GPU_VALIDATOR`; иначе `unavailable`/`skipped` |
| `bpc-proto` | IP/TCP/UDP, HTTP, WebSocket | общий код для тестов/инструментов |
| `bpc-sys` | сокеты, IOCP/epoll/io_uring, SIMD (`simd`), динамический CUDA Driver API (`nvcuda`) | единственный крейт с `unsafe` |
| `bpc-services` | детерминированные `Clock`/`Fs`/`Net`/`Random`/`Stdio`, `ProviderPlan`, `FixedRng` | тесты без реального окружения |
| `bpc-lsp` | LSP 2.0: `initialize`, синхронизация, `hover`, диагностика | `change = 1`, `Content-Length`-фрейминг |
| `bpc-mcp-host` | MCP-хост для агентов | stdio JSON-RPC |
| `bpc-mem-mcp` | MCP-сервер памяти 7D vault (`mem7d_*`) | сохраняет узлы `mem-*` при синхронизации |
| `bpc-vault` | 7D vault, `BPV7` v5, BM25, бит-планы 512 бит | `MAX_NODES = 1_500_000`; FNV-1a идентификаторы |
| `bpc-synth` | e-graph, аксиомы, `deduce`, доказательный синтез | `MAX_ROUNDS = 128`; принимается только строгий выигрыш |
| `bpc-neuro` | SNN, 7D-состояние, STDP, WGSL/GPU (`gpu_snn`/`gpu_brain`), оракулы и `compiler_repair`, `neuro_agent` | нейро-слой необязателен для компиляции; `typed_synth` без шаблонов |
| `bpc-cli` | бинарник `bpc`, команды, `fmt`, `fix`, `explain`, `hlsl`/`ptx`/`spirv`/`gpu-bench`, `gpu_exec`, `graph` | единственный корень графа зависимостей |

Граф зависимостей — DAG, описан в [ARCHITECTURE.md](ARCHITECTURE.md) §2.

## 2. Правила Rust-слоя

1. `#![forbid(unsafe_code)]` во всех крейтах, кроме `bpc-sys`. В `bpc-sys`
   `unsafe` локализован в SIMD-интринсиках AVX2/SSE2/SSE4.2 (`simd.rs`),
   динамической загрузке CUDA (`nvcuda.rs`) и платформенных ABI/syscall-слоях,
   всегда с `// SAFETY:`; у крейта собственный `[lints]` вместо наследования
   `workspace = true`.
2. В продакшене запрещены `unwrap()`, `expect()`, `panic!()`, `todo!()`;
   ошибки передаются через `Result`/`Option` и `?`. В тестах
   `expect("...")` допустим для предусловий.
3. `#[allow(...)]` запрещён. `clippy::pedantic` и `clippy::nursery` включены
   на уровне workspace как `deny`; в корневом `Cargo.toml` ослаблены только
   doc- и `must_use`-правила.
4. Комментарии в коде не пишутся: смысл выражается именами, разбиением и
   тестами.
5. `.rs` ≤ 300 строк; функция ≤ 100 строк; UTF-8 без BOM.
6. Диагностика — структурированные данные; текст создаёт рендер.
7. Новый код ошибки синхронно добавляется в `explain_*.rs`, `ACTIVE_CODES`
   (`crates/bpc-cli/src/explain_tests.rs`), `AGENTS/ERROR_CODES.md` и таблицы
   `docs/language[/en]/diagnostics.md`.

Проверка лимитов:

```powershell
Get-ChildItem crates -Recurse -Filter *.rs |
  ForEach-Object { [pscustomobject]@{ Lines = (Get-Content $_.FullName).Count; Path = $_.FullName } } |
  Where-Object Lines -gt 300
```

## 3. Диагностика как контракт

`bpc_diagnostics::Diagnostic`:

```text
Diagnostic = {
  id, severity, stage, message, file, span,
  expected, found, help, fixes, related, docs, trace_id
}
```

- `Diagnostic::Stage` (`severity`-независимо): `lexer|parser|frontend|hir|
  thir|bir|mir|backend|linker|internal`.
- `stage` в карточке `bpc explain` — другая классификация каталога:
  `parse|sema|type|layout|strict|frontend|hir|bir|mir`. Не смешивать.
- Спаны байтовые; каскадные ошибки запрещены.
- `bpc explain <code> [--format=human|json|agent]` возвращает карточку
  `bpc.explain/1`; `json` и `agent` дают одинаковый JSON.
- `BPC_DIAG_LOG=<path>` дописывает JSONL-конверт
  `{ts,event:"diagnostic",kind,args,diagnostic|message}` только при
  `Err`-выходе команды; ошибки записи игнорируются.

Спецификация: [AI_ERRORS.md](AI_ERRORS.md), схемы:
[schemas/](schemas/), каталог: [ERROR_CODES.md](ERROR_CODES.md).

## 4. Сборка

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
```

На Linux — обычный `cargo`. Артефакты: `target/debug/bpc.exe` (Windows)
или `target/debug/bpc` (Linux); release — `--release`.

## 5. История миграции

Zig-реализация, её сборочные скрипты и CI удалены из рабочего дерева и
сохранены в ветке `archive/zig-legacy` и истории `CHANGELOG.md`. Они не
входят в Cargo-workspace и не являются источником истины по текущему
поведению.

## 6. Правила для агентов

1. Не возвращать удалённые Zig-пути и скрипты в сборку, CI и документацию.
2. Не добавлять `unsafe`, `unwrap`, `expect`, `panic!`, `todo!`, `#[allow]`.
3. Не превышать 300 строк на файл и 100 строк на функцию.
4. Не добавлять комментарии в код; документация живёт в `docs/` и `AGENTS/`.
5. Не менять формат диагностики без обновления схем, тестов и документации.
6. Новая возможность обязана работать на Windows и Linux и быть покрыта
   unit- и, если применимо, E2E-тестами.
7. После изменений прогонять `fmt`, `clippy`, `cargo test --workspace` и E2E.
