# Текущее состояние проекта

Обновлено: 2026-12-19.

## Коротко

- Рабочая копия: `C:\B-Plus`, ветка `main`, HEAD `fdcdbb4`.
- В рабочем дереве есть незакоммиченные изменения Rust-компилятора, документации
  и тестов; они сохранены, коммиты и push не делались.
- Текущий компилятор: `bpc 1.0.0-dev` на Rust, workspace из 16 крейтов
  (`crates/`), edition 2024. Исходники языка — `.bplus`.
- Старая Zig-реализация (`zig/`, `build.ps1`, `bpc.bat`, `.gitlab-ci.yml`,
  часть `tools/*`) сохранена как legacy и в сборке `bpc` не участвует.
- Внешних крейтов в workspace нет; нативный путь не требует LLVM, libc, CRT
  или внешнего линкера.

## Что проверено (2026-12-19)

| Проверка | Результат |
|----------|-----------|
| `cargo test --workspace` | все тесты зелёные |
| `cargo fmt --all -- --check` | без расхождений |
| `cargo clippy --workspace --all-targets -- -D warnings` | без предупреждений |
| E2E Windows (`run.ps1 -Bpc .\target\debug\bpc.exe`) | 62 passed, 0 failed |
| E2E Linux-цель (`run.ps1 -Target linux -Bpc ...`) | 58 passed, 0 failed (4 Windows-only пропущены) |
| Каталог диагностик | 98 активных кодов, совпадает с `bpc explain` |
| Лимиты кода | все `.rs` ≤ 300 строк, функции ≤ 100 строк, без BOM |

Число тестов workspace по крейтам: `bpc-backend` 26, `bpc-bir` 6,
`bpc-cli` 37 + уроки 1, `bpc-diagnostics` 13, `bpc-hir` 8, `bpc-lexer` 9,
`bpc-llvm` 8, `bpc-mir` 19, `bpc-parser` 53, `bpc-proto` 15 (0 + 1 + 2 + 4 + 8),
`bpc-resolver` 10, `bpc-source` 3, `bpc-strict` 108, `bpc-sys` 12,
`bpc-typecheck` 34, `bpc-vm` 24; doc-tests — 0.

## Компилятор

Пайплайн `bpc` (`crates/bpc-cli/src/pipeline.rs`):

```text
.bplus + импорты (bpc-parser::load_program)
  → bpc-resolver
  → bpc-typecheck
  → bpc-strict::check_strict_with_analysis
  → bpc-hir::lower_program_with_proven_indices
  → bpc-bir::lower_program
  → bpc-mir::lower_program
  → bpc-mir::optimize_program
  → bpc-mir::verify_program
  → bpc-backend (PE32+ / ELF64 / DLL) или bpc-llvm (clang, если есть)
```

Команды: `run`, `emit-llvm`, `check`, `strict`, `test`, `ir`, `hir`, `bir`/
`bpl`, `cfg`, `dom`, `loops`, `fmt`, `fix`, `explain`, `dll`, `hlsl`,
`doctor`, `--version`, `--help`. Подробности — [COMMANDS.md](COMMANDS.md).

Возможности языка и проверок: два домена PLAN/METAL, `state`-машины,
`pipeline`/HLSL, статические диапазоны и `#[total]`/`decreases`, контракты,
эффекты, трейты/обобщения/const generics, `#[derive]`, замыкания без кучи,
`defer`, `comptime`, `async`/`await` для файловых операций, арены, секреты,
линейные ресурсы, сеть (TCP/UDP, IOCP/epoll/io_uring), потоки, `extern fn`.

## Диагностика и документация

- Каталог `bpc explain` содержит 98 кодов (`E0001`…`E0702`); коды Zig-эпохи
  (`E0003`, `E0004`, `E0103`, `E0105`, `E0106`, `E0108`, `E0142`,
  `E0203`–`E0209`, `E0211`, `E0901`–`E0904`) выведены из активного набора.
- `AGENTS/ERROR_CODES.md` и таблицы `docs/language[/en]/diagnostics.md`
  сгенерированы из каталога `bpc explain`; `explain_tests.rs` проверяет
  точное равенство `ACTIVE_CODES` и каталога.
- Форматы `Diagnostic` JSON и `BPC_DIAG_LOG` описаны в
  [AI_ERRORS.md](AI_ERRORS.md) и [schemas/README.md](schemas/README.md).
- Языковой справочник — `docs/language/README.md` (RU) и
  `docs/language/en/README.md` (EN); обзор — `docs/LANGUAGE.md`.

## Известные ограничения

- LLVM-путь не тестировался с реальным `clang`/`llc`: на хосте их нет. При
  отсутствии `clang` E2E-кейсы режима `llvm` проверяют сгенерированный IR по
  маркерам (`target triple`, `define i32 @main`, `@bpc_rt_`, `!range`,
  `noalias`, `alias.scope` и др.). `bpc run --backend llvm` без `clang` даёт
  ошибку `LLVM backend requires \`clang\`, but it was not found on PATH`.
- `bpc run` с не-host целью (`--target linux` на Windows и наоборот) не
  запускает образ: с `-o` он записывает файл и возвращает ошибку
  `cannot run <Target> image on this host` (код 1); без `-o` файл не пишется,
  ошибка та же. Linux-цель на Windows-хосте проверяется E2E структурно (ELF
  заголовок, `ET_EXEC`, `EM_X86_64`, program headers, entry в сегменте).
- Windows-образы импортируют `kernel32.dll` (18 функций) и `ws2_32.dll`
  (19 функций); Linux-образы — статический `ET_EXEC` без libc/`PT_INTERP`.
- В `std/` есть `iter.bplus`, `string.bplus`, `vec.bplus`; `std/sync.bplus`
  и типизированные lock-free каналы пока не реализованы.
- Векторы/фиберы, единый сетевой поллер поверх IOCP/epoll/io_uring,
  расширенные доказательства границ срезов, SoA/стабильный ABI/DLL-инструменты,
  захватывающие замыкания в `thread_spawn`, многоаргументные итераторы
  замыканий и self-host bootstrap остаются в roadmap.
- Бенчмарки в `benchmarks/RESULTS.md` — исторические (Zig-эпоха); новых
  сопоставимых замеров против C/Rust на Rust-бэкенде пока нет.

## Ближайшие шаги

1. Держать fmt/clippy/tests/E2E зелёными после каждой правки.
2. При изменении диагностики синхронно обновлять `explain_*.rs`,
   `ACTIVE_CODES`, `AGENTS/ERROR_CODES.md` и таблицы диагностик.
3. Развивать недостающие возможности из roadmap и покрывать их тестами.
4. Решение по судьбе legacy `zig/` и скриптов принять отдельно с
   пользователем; до этого не удалять их.
