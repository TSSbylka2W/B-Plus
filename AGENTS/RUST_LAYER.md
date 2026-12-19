# Rust-слой: устройство и правила

Текущий компилятор B+ полностью написан на Rust: workspace из 16 крейтов в
`crates/`, edition 2024, версия `1.0.0-dev`. Устаревшая Zig-реализация в
`zig/` сохранена как история и не собирается текущим `bpc`.

## Роли

| Компонент | Где | Задача |
|-----------|-----|--------|
| B+ | `.bplus` | язык пользователя |
| Rust | `crates/` | frontend, проверки, IR, оптимизации, бэкенд, линкеры/PE/ELF, рантаймы, CLI |
| Zig | `zig/` | legacy-реализация до миграции; не текущий компилятор |

## Крейты

| Крейт | Ответственность |
|-------|-----------------|
| `bpc-diagnostics` | коды, спаны, `Diagnostic`, `Edit`/`Fix`, `apply_edits`, рендер human/JSON |
| `bpc-source` | `SourceFile`, `SourceMap`, `LineIndex` (байтовые смещения ↔ строки/колонки) |
| `bpc-lexer` | токенизация |
| `bpc-parser` | AST, парсер, загрузка `import` (`load_program`), generic/trait/derive rewrite |
| `bpc-resolver` | имена, области видимости, импорты |
| `bpc-typecheck` | типы, вывод, borrow checker, layout, const-eval, `match` |
| `bpc-strict` | строгий чекер: все правила `E04xx`/`E05xx` и проверки PLAN/pipeline |
| `bpc-hir` | HIR и понижение из AST |
| `bpc-bir` | BIR, понижение HIR/PLAN, верификатор |
| `bpc-mir` | MIR, понижение BIR, оптимизации, верификатор |
| `bpc-llvm` | LLVM IR (`emit-llvm`), аннотации памяти, запуск через `clang` |
| `bpc-backend` | нативный x64-кодоген, PE32+/ELF64/DLL, встроенные рантаймы |
| `bpc-vm` | байткод-VM и встроенные функции; тесты семантики, нативный путь её не использует |
| `bpc-proto` | протокольные типы (IP/TCP/UDP, HTTP, WebSocket); общий код для тестов/инструментов |
| `bpc-sys` | системная граница: сокеты, события IOCP/epoll/io_uring, SIMD-суммы |
| `bpc-cli` | бинарник `bpc`, команды, форматтер, фиксер, `explain`, `hlsl`, `graph` |

## Границы и правила

- `#![forbid(unsafe_code)]` стоит во всех крейтах, кроме `bpc-sys`: там
  единственное разрешённое место для `unsafe` — SIMD-интринсики AVX2/SSE2/
  SSE4.2 в `simd.rs` (локально, с `// SAFETY:`), и у крейта свой `[lints]`
  вместо наследования `workspace = true`. В остальных крейтах `unsafe` не
  добавляется.
- В продакшене запрещены `unwrap()`, `expect()`, `panic!()`, `todo!()`;
  ошибки передаются через `Result`/`Option` и `?`.
- Подавление линтов (`#[allow(...)]`) запрещено; `clippy::pedantic` и
  `clippy::nursery` включены на уровне workspace (`deny`; в корневом
  `Cargo.toml` отдельно ослаблены только doc- и `must_use`-правила).
- Комментарии в коде не пишутся; имена и структура должны читаться сами.
- Файл `.rs` — не длиннее 300 строк, функция — не длиннее 100 строк.
- Исходники UTF-8 без BOM.
- Диагностика — структурированные данные; текст формирует рендер.
- Каждый новый код ошибки добавляется в `explain_*.rs`, `ACTIVE_CODES` в
  `crates/bpc-cli/src/explain_tests.rs`, `AGENTS/ERROR_CODES.md` и таблицы
  `docs/language[/en]/diagnostics.md`.

## Диагностика для ИИ-агентов

Источник правды — структурированная диагностика:

- `bpc-diagnostics::Diagnostic`: `id`, `severity`, `stage`, `message`, `file`,
  `span`, `expected`, `found`, `help`, `fixes`, `related`, `docs`, `trace_id`;
- `stage` — `Diagnostic::Stage` (`lexer|parser|frontend|hir|thir|bir|mir|
  backend|linker|internal`), а `stage` в карточке `bpc explain` —
  отдельная классификация каталога (`parse|sema|type|layout|strict|frontend|
  hir|bir|mir`);
- спаны байтовые, порядок детерминированный, каскадные ошибки запрещены;
- `bpc explain <код> [--format=human|json|agent]` отдаёт карточку кода
  (`bpc.explain/1`), `--format=json`/`agent` — одинаковый JSON с полями
  `schema`, `id`, `title`, `stage`, `message`, `help`, `example`, `docs`;
- `BPC_DIAG_LOG=<path>` дописывает JSONL-конверт
  `{ts,event:"diagnostic",kind,args,diagnostic|message}` при неуспешном вызове
  `bpc` (`Err`); поля кода возврата нет, ошибки записи журнала игнорируются.

Полная спецификация: [AI_ERRORS.md](AI_ERRORS.md), схемы: [schemas/](schemas/),
каталог кодов: [ERROR_CODES.md](ERROR_CODES.md).

## Сборка

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu fmt --all
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
```

На Linux используется обычный `cargo` (без Windows-суффикса тулчейна).
Результат сборки: `target/debug/bpc.exe` (Windows) или `target/debug/bpc`
(Linux). Release-сборка — `--release`.

## Legacy Zig

`zig/src/` содержит старую реализацию (frontend, THIR, x64, линкеры, рантаймы).
Она не является частью Cargo-workspace и не должна использоваться как источник
истины по текущему поведению. `build.ps1`, `bpc.bat`, `.gitlab-ci.yml` и часть
`tools/*` также относятся к legacy-эпохе. Не удаляйте их без явного решения
пользователя.

## Правила для агентов

1. Не переписывать legacy-Zig и не опираться на него в новых изменениях.
2. Не добавлять `unsafe`, `unwrap`, `expect`, `panic!`, `todo!`, `#[allow]`.
3. Не превышать лимиты 300 строк на файл и 100 строк на функцию.
4. Не добавлять комментарии в код; документация живёт в `docs/` и `AGENTS/`.
5. Не менять формат диагностики без обновления схем, тестов и документации.
6. Любая новая возможность должна работать на Windows и Linux и быть покрыта
   тестами (unit + E2E, если применимо).
7. После изменений прогонять fmt, clippy, `cargo test --workspace` и E2E.
