# Дерево `AGENTS/` и правила поддержки

Срез на 2026-12-26. Файлы каталога — рабочая документация для разработчиков
и ИИ-агентов; источник истины по поведению — Rust-код в `crates/` и тесты.
Дерево `crates/` (включая `opt_lattice*`, `opt_monoid*`, `opt_polyhedral*`,
`opt_hetero*`, `opt_soa_*`, `opt_synth_*`, `opt_whole_*`, `opt_cfg_thread`,
`opt_granlund*`, `opt_roofline*`, `opt_licm*`,
`bpc-sys/src/topology.rs`, `bpc-hir/src/builtins_lookup.rs`,
`bpc-backend/src/{imports_table,assembler_tests,file_dir}.rs`,
`bpc-backend/src/file_dir/*`, `bpc-typecheck/src/checker/builtins_io.rs`,
`bpc-cli/tests/file_dirs.rs`, `bpc-cli/src/check_cache*.rs`,
`bpc-parser/src/effects_tests.rs`, `bpc-parser/src/parser/item_clauses.rs`,
`bpc-strict/src/checker/rules/capabilities_needs.rs`) и `benchmarks/` (26 пар) ведётся в `TREE.md`.

## 1. Состав

```text
C:\B-Plus\AGENTS\
├── README.md              точка входа, порядок чтения, запреты, быстрый старт
├── PHILOSOPHY.md          инварианты и границы проекта
├── CODE_STYLE.md          запрет комментариев, лимиты, линты, тесты, диагностика
├── DEPENDENCIES.md        замыкание зависимостей, clang, PE/ELF, автономность
├── ARCHITECTURE.md        конвейер как композиция, крейты, диагностика, платформы
├── INTERNALS.md           карта исходников: frontend, HIR/BIR/MIR, бэкенд, LLVM
├── PLATFORMS.md           PE32+/ELF64/freestanding, ABI, импорт, DLL, E2E
├── COMMANDS.md            сборка, проверки, команды bpc, E2E, коды возврата
├── STRICTNESS.md          абстрактная область и правила bpc-strict
├── ERROR_CODES.md         сгенерированный каталог: 119 активных кодов
├── AI_ERRORS.md           Diagnostic как API, рендеры, JSON, explain, журнал
├── RUST_LAYER.md          крейты, границы, правила Rust-слоя
├── TREE.md                дерево репозитория
├── AGENTS_TREE.md         этот файл
├── STATUS.md              проверенное состояние, счётчики, ограничения
├── GOTCHAS.md             проверенные ловушки
├── TEST_AUDIT.md          аудит правок тестов и доказательства опечаток
└── schemas\
    ├── README.md          контракты и примеры
    ├── diagnostic.schema.json   bpc_diagnostics::Diagnostic (13 полей)
    ├── explain.schema.json      bpc.explain/1
    ├── diag_log.schema.json     строка JSONL BPC_DIAG_LOG
    └── examples\          diagnostic.json, explain.json, diag_log.jsonl
```

## 2. Кто что читает

| Задача | Файлы |
|--------|-------|
| Первый вход | `README.md` → `PHILOSOPHY.md` → `CODE_STYLE.md` → `ARCHITECTURE.md` |
| Сборка, тесты, команды | `COMMANDS.md`, `GOTCHAS.md`, `STATUS.md` |
| Изменение компилятора | `INTERNALS.md`, `RUST_LAYER.md`, `../CODE_RULES.md` |
| Платформы, бэкенд, E2E | `PLATFORMS.md`, `DEPENDENCIES.md`, `GOTCHAS.md` |
| Диагностика и коды | `AI_ERRORS.md`, `ERROR_CODES.md`, `schemas/README.md`, `STRICTNESS.md` |
| Формальные утверждения | `../docs/FORMAL.md` |
| Поиск по репозиторию | `TREE.md` |

## 3. Правила поддержки

1. **Факты — из кода.** Поведение команд, формат диагностик, счётчики тестов
   и E2E сверяются с `crates/`, `tests/` и реальным запуском, а не с
   историческими документами.
2. **Синхронность.** Изменение CLI, диагностики, платформ, счётчиков или
   структуры каталогов обновляет соответствующий файл здесь и в `docs/`.
3. **Каталог кодов.** `ERROR_CODES.md` и таблицы
   `docs/language[/en]/diagnostics.md` генерируются из `explain_*.rs`;
   руками не правятся. Полноту проверяет `explain_tests.rs`:
   `ACTIVE_CODES` = множество карточек (119).
4. **Схемы.** `diagnostic.schema.json`, `explain.schema.json`,
   `diag_log.schema.json` меняются только вместе с сериализацией
   (`bpc-diagnostics::json`, `bpc-cli::explain`, `bpc-cli::diag_log`) и
   примерами `schemas/examples/`.
5. **Один источник правды.** `CODE_RULES.md` в корне главнее остальных по
   стилю и стеку; при противоречии исправляется другой документ.
6. **История ≠ текущее поведение.** Ранние записи `CHANGELOG.md` могут
   упоминать Zig-эпоху; актуальные источники — Rust-код, `crates/`,
   `tests/`, `README.md`, `docs/FORMAL.md` и файлы этой папки.
7. **Ссылки относительные.** Новый файл в `AGENTS/` добавляется в
   `AGENTS/README.md`, `AGENTS/AGENTS_TREE.md` и, если публичный, в
   `docs/README.md` и корневой `README.md`.
8. **Объём.** Документы компактные; `.rs` ≤ 300 строк, функция ≤ 100
   (исключение — сгенерированные справочники).
9. **Проверка после правок.** `cargo fmt --all -- --check`,
   `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, E2E обеих целей с `-Bpc .\target\debug\bpc.exe`;
   отсутствие BOM и соблюдение лимитов `.rs`.
10. **Безопасность.** В `BPC_DIAG_LOG` попадают только аргументы CLI и
    диагностики; окружение, токены и содержимое исходников не добавляются.
