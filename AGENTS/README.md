# AGENTS — точка входа для разработчиков и ИИ-агентов

Каталог фиксирует инварианты проекта: что такое B-Plus, как устроен `bpc`, какие
команды использовать и что запрещено. Формальная модель — в
[../docs/FORMAL.md](../docs/FORMAL.md), математическая модель языка с
формулами и объяснением решений — в
[../docs/LANGUAGE_MODEL.md](../docs/LANGUAGE_MODEL.md).

## 1. Три базовых факта

1. **Компилятор — Rust-workspace.** `crates/`, 24 крейта, edition 2024,
   версия `0.0.0.10`; исходники языка — `.bplus`. Единственная реализация
   компилятора. Детали: [ARCHITECTURE.md](ARCHITECTURE.md),
   [DEPENDENCIES.md](DEPENDENCIES.md).
2. **Один исходник — Windows и Linux.** В `.bplus` нет `#ifdef`. Нативный
   бэкенд пишет PE32+ и ELF64 сам, без линкера, ассемблера, libc и CRT.
   Детали: [PLATFORMS.md](PLATFORMS.md).
3. **В коде нет комментариев.** Смысл задаётся именами, декомпозицией и
   тестами; исключение — `// SAFETY:` перед `unsafe` в `bpc-sys`. Детали:
   [CODE_STYLE.md](CODE_STYLE.md), [../CODE_RULES.md](../CODE_RULES.md).

## 2. Порядок чтения

| # | Файл | Содержание |
|---|------|------------|
| 1 | [PHILOSOPHY.md](PHILOSOPHY.md) | инварианты и границы проекта |
| 2 | [CODE_STYLE.md](CODE_STYLE.md) | правила кода |
| 3 | [DEPENDENCIES.md](DEPENDENCIES.md) | зависимости и автономность |
| 4 | [ARCHITECTURE.md](ARCHITECTURE.md) | конвейер, крейты, диагностика, платформы |
| 5 | [PLATFORMS.md](PLATFORMS.md) | PE32+, ELF64, freestanding, выбор бэкенда |
| 6 | [INTERNALS.md](INTERNALS.md) | карта исходников и инварианты проходов |
| 7 | [COMMANDS.md](COMMANDS.md) | сборка, тесты, запуск, отладка |
| 8 | [STRICTNESS.md](STRICTNESS.md) | абстрактная область и правила `bpc-strict` |
| 9 | [ERROR_CODES.md](ERROR_CODES.md) | 187 активных кодов диагностик |
| 10 | [RUST_LAYER.md](RUST_LAYER.md) | границы и правила Rust-слоя |
| 11 | [TREE.md](TREE.md) | дерево репозитория |
| 12 | [AGENTS_TREE.md](AGENTS_TREE.md) | дерево этого каталога |
| 13 | [STATUS.md](STATUS.md) | проверенное состояние |
| 14 | [GOTCHAS.md](GOTCHAS.md) | известные ловушки |
| 15 | [AI_ERRORS.md](AI_ERRORS.md) | контракт структурированной диагностики |
| 16 | [schemas/README.md](schemas/README.md) | JSON Schema контрактов и примеры |
| 17 | [TEST_AUDIT.md](TEST_AUDIT.md) | аудит правок тестов и доказательства |

Остальная документация — [../docs/README.md](../docs/README.md).
Подсистемные документы: [../docs/LANGUAGE_MODEL.md](../docs/LANGUAGE_MODEL.md),
[../docs/MATH.md](../docs/MATH.md), [../docs/NEURO.md](../docs/NEURO.md),
[../docs/VAULT.md](../docs/VAULT.md), [../docs/RUNTIME.md](../docs/RUNTIME.md),
[../docs/BENCHMARKS.md](../docs/BENCHMARKS.md),
[../docs/OPTIMIZATION.md](../docs/OPTIMIZATION.md),
[../docs/TOOLING.md](../docs/TOOLING.md),
[../docs/ANASTASIA.md](../docs/ANASTASIA.md) (дневник сети Anastasia),
[../docs/ANASTASIA_HEMISPHERES.md](../docs/ANASTASIA_HEMISPHERES.md)
(полное описание сети Anastasia: полушария, доли, память, сознание,
обучение).

## 3. TL;DR

- **Язык:** B-Plus — собственный синтаксис (`{}`-блоки, `fn`, `let`/`let mut`/
  `var`, явные типы, `state`/`on`/`entry`/`pipeline`), два домена: METAL
  (`fn`, типы, `pipeline`) и PLAN (`state`, события, `fire`).
- **Компилятор:** `bpc 0.0.0.10`, Rust, edition 2024, 24 крейта.
- **Конвейер:** `load → resolve → typecheck → strict → HIR → BIR → MIR →
  optimize → verify → native x64 PE/ELF | LLVM IR`.
- **Автономность:** нативный путь не требует LLVM, линкеров, libc, CRT;
  PE/ELF пишутся байтами в `bpc-backend`.
- **Один исходник — две платформы:** `bpc run hello.bplus --target windows`
  и `--target linux`.
- **Диагностика:** 187 активных кодов; источники синхронизированы:
  `bpc explain`, `ERROR_CODES.md`, `docs/language[/en]/diagnostics.md`.
- **Код:** без комментариев, точные имена, `.rs` ≤ 300 строк, функция ≤ 100.
- **x64-эмиттер:** карта регистров, запрет спиллинга в циклах, копирование
  словами 8/32 байта, без магических офсетов стека и дублей эмиттеров
  ([CODE_RULES.md](../CODE_RULES.md) §16, [CODE_STYLE.md](CODE_STYLE.md) §6).
- **Архитектура компилятора:** арены `Vec` + `u32`-индексы без `Box`/`Rc`,
  String Interner (`SymbolId`), строгие границы фаз, ошибки-данные `Diagnostic`
  (`Span`, `E0xxx`, все ошибки за прогон), без глобалов (`CompileCtx`), малые
  модули и плоский `match` ([CODE_RULES.md](../CODE_RULES.md) §17).
- **Микроархитектура x64:** `xor reg, reg` вместо `mov reg, 0`, листовые функции
  без `push`/`pop` и callee-saved, флаги без лишнего `cmp`, early-exit в
  `mem_eq`/`str_cmp`, не затирать входные регистры
  ([CODE_RULES.md](../CODE_RULES.md) §18).
- **Git-пуш:** только `scripts\push.ps1`: GitHub `main` — коммиты от
  `TSSbylka2W`, GitLab `main` (ветка `gitlab-main`) — от `bylka2W`, деревья
  одинаковые; истории не сливать.

## 4. Быстрый старт

```powershell
cd C:\B-Plus
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
.\target\debug\bpc.exe run examples\hello.bplus
.\target\debug\bpc.exe check examples\stage9_unified.bplus
cargo +stable-x86_64-pc-windows-gnu test --workspace
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
```

Ожидаемо: workspace — 1187 тестов, E2E Windows — `82 passed, 0 failed`,
E2E `-Target linux` — `79 passed, 0 failed` (3 Windows-only пропущены;
2 LLVM-кейса без `clang` в `PATH` проверяются по маркерам IR; freestanding —
ELF/flat-структурно).

## 5. Запреты

### Зависимости и платформа

- Внешние крейты в workspace — только по правилам `CODE_RULES.md` и ревью;
  сейчас они есть только у `bpc-neuro` (`wgpu`, `pollster` для WebGPU/WGSL),
  ядро компилятора обходится `std`.
- Внешний линкер/ассемблер в нативном пути запрещён.
- libc/CRT в генерируемых образах запрещены: Windows импортирует
  `kernel32.dll` (38), `kernelbase.dll` (3), `ws2_32.dll` (19); Linux-образ
  статический, без `PT_INTERP`.
- Скачивание чего-либо во время сборки запрещено.

### Язык и код

- Комментарии в коде (кроме `// SAFETY:` в `bpc-sys`).
- `unwrap()`, `expect()`, `panic!()`, `todo!()` в продакшене.
- `#[allow(...)]` вместо исправления предупреждения.
- UTF-8 BOM; `.rs` > 300 строк; функция > 100 строк.
- Поломка одной из платформ: возможность обязана работать на Windows и
  Linux (исключение — явно Windows-only `bpc dll`).

### Процесс

- Commit/push без явной просьбы пользователя.
- Удаление незнакомых файлов и изменений до выяснения авторства.
- Правка диагностики без синхронизации `explain_*.rs`, `ACTIVE_CODES`
  (`explain_tests.rs`), `ERROR_CODES.md` и таблиц `diagnostics.md`.

## 6. Карта репозитория

```text
C:\B-Plus\
├── AGENTS\      эта папка
├── crates\      Rust workspace: 24 крейта
├── examples\    примеры .bplus
├── std\         стандартная библиотека
├── tests\       E2E (cases.txt, run.ps1, expected/), lessons/
├── docs\        README.md, FORMAL.md, LANGUAGE.md, LANGUAGE_MODEL.md, ROADMAP.md, language/
├── benchmarks\  замеры B-Plus против Rust/C/C++/Python
├── fuzz\        отдельный fuzz-крейт (libfuzzer-sys), вне workspace
├── Cargo.toml   workspace компилятора
└── README.md    обзор и быстрый старт
```

Полное дерево — [TREE.md](TREE.md).

## 7. Алгоритм работы агента

1. Прочитать `PHILOSOPHY.md`, `CODE_STYLE.md`.
2. Прочитать `ARCHITECTURE.md`, `RUST_LAYER.md`, `GOTCHAS.md`.
3. Прогнать `cargo test --workspace` и E2E с `-Bpc .\target\debug\bpc.exe`;
   зафиксировать базовую линию.
4. Сверить `STATUS.md`: что проверено, что в roadmap.
5. Перед правкой кода — `GOTCHAS.md` и `ERROR_CODES.md`.
6. После правки — `fmt`, `clippy -D warnings`, `cargo test --workspace`,
   E2E обеих целей; обновить документацию, если изменились факты.
