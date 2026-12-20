# Дерево папки `AGENTS/` и правила поддержки

Актуально на 2026-12-20. Все файлы этой папки — рабочая документация для
ИИ-агентов и разработчиков; источник истины по поведению — Rust-код в
`crates/` и тесты.

## Состав

```text
C:\B-Plus\AGENTS\
├── README.md              точка входа, порядок чтения, запреты, быстрый старт
├── PHILOSOPHY.md          роли B+/Rust/Zig, инварианты, границы
├── CODE_STYLE.md          запрет комментариев, лимиты, линты, тесты, диагностика
├── DEPENDENCIES.md        Cargo-only сборка, clang, образы PE/ELF, автономность
├── ARCHITECTURE.md        схема компилятора, крейты, путь компиляции, рантаймы
├── INTERNALS.md           пайплайн по файлам: frontend, HIR/BIR/MIR, бэкенд, LLVM
├── PLATFORMS.md           Windows PE / Linux ELF, ABI, импорт, DLL, E2E
├── COMMANDS.md            сборка, проверки, все команды bpc, E2E, коды возврата
├── STRICTNESS.md          правила строгого чекера по группам и кодам
├── ERROR_CODES.md         сгенерированный каталог: 119 активных кодов
├── AI_ERRORS.md           диагностика как API, рендеры, JSON, explain, журнал
├── RUST_LAYER.md          крейты, границы, правила Rust-слоя
├── TREE.md                дерево всего репозитория (bpc build, LLVM --release)
├── AGENTS_TREE.md         этот файл
├── STATUS.md              проверенное состояние, счётчики, ограничения, дальше
├── GOTCHAS.md             проверенные грабли сборки, CLI, бэкенда, E2E
└── schemas\
    ├── README.md          описание реальных контрактов и примеров
    ├── diagnostic.schema.json   поля bpc_diagnostics::Diagnostic (13 полей)
    ├── explain.schema.json      bpc.explain/1 (bpc explain --format=json|agent)
    ├── diag_log.schema.json     строка JSONL журнала BPC_DIAG_LOG
    └── examples\
        ├── diagnostic.json  валидный пример Diagnostic
        ├── explain.json     валидный пример карточки bpc explain
        └── diag_log.jsonl   две строки журнала (diagnostics и io)
```

## Кто что читает

| Задача | Файлы |
|--------|-------|
| Первый вход в репозиторий | `README.md` → `PHILOSOPHY.md` → `CODE_STYLE.md` → `ARCHITECTURE.md` |
| Сборка, тесты, команды | `COMMANDS.md`, `GOTCHAS.md`, `STATUS.md` |
| Изменение компилятора | `INTERNALS.md`, `RUST_LAYER.md`, `CODE_RULES.md` (в корне) |
| Платформы, бэкенд, E2E | `PLATFORMS.md`, `DEPENDENCIES.md`, `GOTCHAS.md` |
| Диагностика и коды ошибок | `AI_ERRORS.md`, `ERROR_CODES.md`, `schemas/README.md`, `STRICTNESS.md` |
| Поиск по репозиторию | `TREE.md` |

## Правила поддержки

1. **Факты — из кода.** Поведение команд, формат диагностик, счётчики E2E и
   тестов сверяются с `crates/`, `tests/` и реальным запуском, а не с
   историческими документами.
2. **Синхронность.** Изменение поведения CLI, диагностики, платформ, счётчиков
   или структуры каталогов обновляет соответствующий файл в этой папке и
   `docs/`.
3. **Каталог кодов.** `ERROR_CODES.md` и таблицы
   `docs/language[/en]/diagnostics.md` генерируются из `explain_*.rs`; руками
   их не правят. Полноту проверяет `crates/bpc-cli/src/explain_tests.rs`
   (`ACTIVE_CODES` == множество карточек, 119 кодов).
4. **Схемы.** Менять `diagnostic.schema.json`, `explain.schema.json` или
   `diag_log.schema.json` только вместе с кодом сериализации
   (`bpc-diagnostics::json`, `bpc-cli::explain`, `bpc-cli::diag_log`) и
   примерами в `schemas/examples/`.
5. **Один источник правды.** `CODE_RULES.md` в корне главнее остальных
   документов по стилю и стеку; при противоречии исправляется другой документ.
6. **Legacy помечается явно.** Zig-эпоха (`zig/`, `releases/`, `build.ps1`,
   `bpc.bat`, `tools/*`, старые записи `CHANGELOG.md`/`benchmarks/RESULTS.md`)
   описывается как историческая и не выдаётся за текущее поведение.
7. **Ссылки относительные.** Новый файл в `AGENTS/` добавляется в
   `AGENTS/README.md`, `AGENTS/AGENTS_TREE.md` и, если это публичный документ,
   в `docs/README.md` и корневой `README.md`.
8. **Объём.** Обычные документы стоит держать компактными; файл `.rs` — не
   длиннее 300 строк, функция — не длиннее 100 (исключение —
   сгенерированные справочники кодов).
9. **Проверка после правок.** `cargo fmt --all -- --check`,
   `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, оба прогона E2E с `-Bpc .\target\debug\bpc.exe`;
   отсутствие BOM и лимиты `.rs`.
10. **Безопасность.** В `BPC_DIAG_LOG` попадают только аргументы CLI и
    диагностики; не добавлять туда окружение, токены или содержимое исходников.
