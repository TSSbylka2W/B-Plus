# AGENTS — стартовая точка для ИИ-агентов и новых разработчиков

Эта папка — единственный источник правды о том, **что такое B+**, **как он
устроен**, **какие команды использовать** и **что делать дальше**. Если ты
агент, который только что получил доступ к репозиторию — прочитай файлы по
порядку. Никакой другой контекст не нужен.

## Три вещи, которые надо понять сразу

1. **Текущий компилятор написан на Rust.** Workspace в `crates/` собирается
   Cargo (`bpc 1.0.0-dev`), исходники языка — `.bplus`. Старое дерево `zig/` и
   скрипты `build.ps1` / `bpc.bat` относятся к устаревшей Zig-реализации и
   сохранены как история. Подробности: [ARCHITECTURE.md](ARCHITECTURE.md),
   [DEPENDENCIES.md](DEPENDENCIES.md).
2. **Один исходник — Windows и Linux одновременно.** `.bplus` не содержит
   `#ifdef`. Нативный бэкенд сам пишет PE32+ для Windows и ELF64 для Linux.
   Подробности: [PLATFORMS.md](PLATFORMS.md).
3. **В коде нет комментариев. От слова совсем.** Код должен читаться сам.
   Подробности: [CODE_STYLE.md](CODE_STYLE.md) и [../CODE_RULES.md](../CODE_RULES.md).

## Полное дерево папки AGENTS

```
C:\B-Plus\AGENTS\
├── README.md            этот файл: точка входа и порядок чтения
├── PHILOSOPHY.md        зачем язык, идеология, границы
├── CODE_STYLE.md        правила кода, включая запрет комментариев
├── DEPENDENCIES.md      автономность и отсутствие внешних зависимостей
├── ARCHITECTURE.md      архитектура компилятора и слоёв
├── INTERNALS.md         подробный пайплайн до файлов и функций
├── PLATFORMS.md         Windows (PE) + Linux (ELF) в деталях
├── COMMANDS.md          все команды: сборка, тесты, запуск, отладка
├── STRICTNESS.md        правила строгого чекера
├── ERROR_CODES.md       стабильные коды диагностик (119 активных)
├── AI_ERRORS.md         диагностика как API и типичные ошибки агентов
├── RUST_LAYER.md        Rust-крейты, границы и правила
├── TREE.md              полное дерево всего репозитория
├── AGENTS_TREE.md       полное дерево этой папки и правила поддержки
├── STATUS.md            что сделано, что проверено, что дальше
├── GOTCHAS.md           реальные грабли, которые уже были
└── schemas\             JSON Schema контрактов и эталонные примеры
    ├── README.md
    ├── diagnostic.schema.json
    ├── explain.schema.json
    ├── diag_log.schema.json
    └── examples\        diagnostic.json, explain.json, diag_log.jsonl
```

## Порядок чтения

| # | Файл | О чём |
|---|------|-------|
| 1 | [PHILOSOPHY.md](PHILOSOPHY.md) | Зачем существует язык, его идеология, границы |
| 2 | [CODE_STYLE.md](CODE_STYLE.md) | Жёсткие правила кода (в т.ч. **без комментариев**) |
| 3 | [DEPENDENCIES.md](DEPENDENCIES.md) | Автономность, допустимые зависимости, как проверить |
| 4 | [ARCHITECTURE.md](ARCHITECTURE.md) | Пайплайн компилятора, слои, бэкенды, рантаймы |
| 5 | [PLATFORMS.md](PLATFORMS.md) | Windows и Linux: как один исходник даёт две платформы |
| 6 | [INTERNALS.md](INTERNALS.md) | Глубокое погружение: от токена до машинного кода |
| 7 | [COMMANDS.md](COMMANDS.md) | Все команды сборки, тестов, запуска, отладки |
| 8 | [STRICTNESS.md](STRICTNESS.md) | Что запрещает строгий чекер и как читать диагностику |
| 9 | [ERROR_CODES.md](ERROR_CODES.md) | Стабильные коды ошибок и примеры |
| 10 | [RUST_LAYER.md](RUST_LAYER.md) | Крейты, границы и правила Rust-слоя |
| 11 | [TREE.md](TREE.md) | Дерево каталогов: что где лежит |
| 12 | [AGENTS_TREE.md](AGENTS_TREE.md) | Дерево этой папки и правила её поддержки |
| 13 | [STATUS.md](STATUS.md) | Текущее состояние, проверки, дорожная карта |
| 14 | [GOTCHAS.md](GOTCHAS.md) | Грабли, на которые уже наступали |

Остальная документация — в [../docs/README.md](../docs/README.md).

## TL;DR

- **Язык:** B+ — Python-подобный синтаксис, нативная скорость, два поддомена:
  `METAL` (императивный код + GPU `pipeline`) и `PLAN` (состояния/события).
- **Компилятор:** `bpc 1.0.0-dev` на Rust (edition 2024, 16 крейтов).
- **Пайплайн:** parser + imports → resolver → typecheck → strict → HIR → BIR →
  MIR → оптимизация/верификация → native x64 PE/ELF или LLVM IR.
- **Главная фишка:** нативный путь не требует LLVM, внешних линкеров, libc и
  CRT; PE/ELF пишутся собственным Rust-бэкендом.
- **Один исходник → две платформы:** `bpc run hello.bplus --target windows` и
  `bpc run hello.bplus --target linux`.
- **Диагностика:** 119 активных кодов, все в `bpc explain`, `AGENTS/ERROR_CODES.md`
  и `docs/language[/en]/diagnostics.md`.
- **Код:** без комментариев, читаемый, с точными именами; `.rs` ≤ 300 строк.

## Быстрый старт (30 секунд)

```powershell
cd C:\B-Plus
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
.\target\debug\bpc.exe run examples\hello.bplus
.\target\debug\bpc.exe check examples\stage9_unified.bplus
cargo +stable-x86_64-pc-windows-gnu test --workspace
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
```

Ожидаемый результат E2E на Windows: `79 passed, 0 failed`. На Linux-цели
(`-Target linux`) — 76 кейсов (3 Windows-only пропускаются; 2 LLVM-кейса
проверяются через `emit-llvm`, а при наличии `clang` исполняются; freestanding
проверяется как ELF/flat-образы).

## Что НЕЛЬЗЯ делать

### Зависимости и платформа

- Добавлять внешние крейты в обход правил `CODE_RULES.md` и ревью.
- Вызывать внешний линкер/ассемблер из нативного пути компилятора.
- Подключать libc/CRT в генерируемые программы; Windows-образ импортирует
  только `kernel32.dll` и `ws2_32.dll`, Linux-образ статический без `PT_INTERP`.
- Удалять `zig/`, `build.ps1`, `bpc.bat` без отдельного решения: legacy
  сохранён намеренно.
- Скачивать что-либо во время сборки.

### Язык и код

- Писать комментарии в коде (см. [CODE_STYLE.md](CODE_STYLE.md)).
- Оставлять `unwrap()`, `expect()`, `panic!()`, `todo!()` в продакшене.
- Подавлять линты (`#[allow(...)]`) вместо исправления причины.
- Добавлять UTF-8 BOM в исходники.
- Оставлять файл `.rs` длиннее 300 строк или функцию длиннее 100 строк.
- Ломать одну из платформ: возможность должна работать на Windows и Linux
  (кроме явно Windows-only вещей вроде `bpc dll`).

### Процесс

- Делать commit/push без явной просьбы пользователя.
- Удалять незнакомые файлы/изменения: сначала выясни, чья это работа.
- Забывать обновить `ERROR_CODES.md` и таблицы диагностик при добавлении или
  удалении кода ошибки (полноту проверяет тест `explain_tests.rs`:
  `ACTIVE_CODES` должен точно совпадать с каталогом `explain_*.rs`).

## Карта репозитория (кратко)

```
C:\B-Plus\
├── AGENTS\          документация для агентов (эта папка)
├── crates\          Rust workspace: 16 крейтов компилятора и CLI
├── examples\        примеры .bplus (METAL, PLAN, GPU, сеть, stage3–9)
├── std\             модули стандартной библиотеки
├── tests\           E2E: cases.txt, run.ps1, expected/; lessons/
├── docs\            README.md (индекс), LANGUAGE.md, ROADMAP.md, language/
├── std\             модули: iter.bplus, string.bplus, vec.bplus
├── benchmarks\      исторические бенчмарки Zig-эпохи
├── fuzz\            отдельный fuzz-крейт (libfuzzer-sys), исключён из workspace
├── tools\           legacy-скрипты Zig-эпохи
├── zig\             устаревшая Zig-реализация (legacy)
├── build.ps1        legacy-скрипт сборки Zig (не текущий компилятор)
├── Cargo.toml       workspace Rust-компилятора
└── README.md        актуальный обзор и быстрый старт
```

Полное дерево — в [TREE.md](TREE.md).

## Если ты агент и не знаешь, с чего начать

1. Прочитай `PHILOSOPHY.md` и `CODE_STYLE.md` — это рамки.
2. Прочитай `ARCHITECTURE.md` и `RUST_LAYER.md` — устройство текущего кода.
3. Запусти `cargo test --workspace` и E2E с `-Bpc .\target\debug\bpc.exe` —
   убедись, что база зелёная.
4. Посмотри `STATUS.md` — там написано, что проверено и что дальше.
5. Перед правкой кода открой `GOTCHAS.md` и `AGENTS/ERROR_CODES.md`.
6. После правки прогони fmt, clippy, workspace-тесты и E2E.
