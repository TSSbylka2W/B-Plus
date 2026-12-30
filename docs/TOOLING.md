# Инструменты: CLI, LSP, MCP и диагностика

Документ описывает пользовательские и агентные интерфейсы проекта:
бинарник `bpc` (`bpc-cli`), языковой сервер `bpc-lsp`, MCP-хосты
(`bpc-mcp-host`, `bpc-memory-7d`) и подсистему диагностики
(`bpc-diagnostics`).

## 1. Команды `bpc`

Полный список — `bpc --help` (`crates/bpc-cli/src/commands.rs::HELP`).
Версия печатается как `bpc 0.0.0.10`.

### 1.1. Сборка и запуск

| Команда | Назначение | Ключевые флаги |
|---------|------------|----------------|
| `bpc run <file>` | собрать и запустить | `--target windows\|linux\|x86_64-none`, `-o`, `--backend vm\|native\|llvm`, `--release`, `--freestanding`, `--flat`, `--base`, `--entry`, `--opt-report`, `--dry-run` |
| `bpc build <file>` | собрать образ | `--target`, `-o`, `--backend native\|llvm`, `--release`, `--freestanding`, `--flat`, `--base`, `--entry`, `--opt-report`, `--dry-run` |
| `bpc dry-run <file>` | символическая проверка опасностей без сборки | — |
| `bpc emit-llvm <file>` | LLVM IR с аннотациями | `-o` |
| `bpc dll <file>` | Windows DLL с таблицей экспорта | `-o`, `-exports a,b` |

### 1.2. Проверка и инспекция

| Команда | Назначение |
|---------|------------|
| `bpc check <file>` | parse → resolve → typecheck → lower (с кэшем `check_cache`) |
| `bpc strict <file>` | строгий чекер (`bpc-strict`) |
| `bpc test <file>` | встроенные тест-блоки (`tester`, `tester_property`) |
| `bpc verify <file>` | 7-осевая верификация (`bpc-verify`) |
| `bpc ir <file>` | MIR |
| `bpc hir <file>` | HIR |
| `bpc bir <file>` / `bpc bpl <file>` | BIR (синоним `bpl`) |
| `bpc cfg <file>` | граф потока управления MIR |
| `bpc dom <file>` | доминаторы MIR |
| `bpc loops <file>` | естественные циклы MIR |
| `bpc graph <file>` | граф состояний PLAN/стадии pipeline (`--mermaid`, `--html`, `-o`) |
| `bpc doctor` | само-проверка компилятора и бэкендов |

### 1.3. Диагностика и правка

```text
bpc explain <code> [--format human|json|agent]
bpc fmt <file> [-w]     форматирование исходника
bpc fix <file> [-w]     применение безопасных машинных исправлений
```

`bpc explain` понимает 187 активных кодов (`ACTIVE_CODES` в
`crates/bpc-cli/src/explain_tests.rs`), форматы — человекочитаемый,
JSON и агентный (стабильный контракт для инструментов). Почему так:
у агента и IDE один источник истины — каталог диагностик; формат
`agent` уменьшает объём и убирает неоднозначность.

### 1.4. Синтез и GPU

| Команда | Артефакт | Детали |
|---------|----------|--------|
| `bpc synth axioms <file>` | база аксиом `.bpc-axioms` | — |
| `bpc synth deduce <file> --goal <expr>` | выведенное тело | `--param`, `--require`, `--substitute`, `-o` |
| `bpc hlsl <file> [-o <output.hlsl>]` | HLSL из `pipeline` | `input`/`transient`/`output`/`texture*`/`structured`, `dispatch`, `#include`, `tN`/`uN`; без `-o` — stdout |
| `bpc ptx <file> [-o <output.ptx>] [--sm <arch>]` | PTX для `#[gpu]` | `.version 8.8`, `.address_size 64`, цель по умолчанию `sm_120`; без `#[gpu]`-функций — ошибка |
| `bpc spirv <file> [-o <output.spv>] [--local-size X,Y,Z]` | бинарный SPIR-V | версия 1.5, `Shader`, `GLCompute`, по умолчанию `64,1,1` (разделители `,`/`x`/`X`) |
| `bpc gpu-bench <file> [--kernel <name>] [--runs <n>]` | отчёт запуска через `nvcuda` | `--kernel run_token_kernel`, `--runs 10` (`>0`); `BUFFER_BYTES = 16_384_000`, `EXPECTED_CHECKSUM = 4_097_375_674`; при отсутствии драйвера/устройства `gpu-bench: unavailable (...)` и код 0, при несовпадении — `GPU checksum mismatch` |

GPU-путь (`gpu_cmd.rs`, `gpu_exec.rs`, `hlsl*.rs`) не требует CUDA Toolkit:
PTX/SPIR-V/HLSL пишутся собственными генераторами `bpc-backend`/`bpc-cli`,
а `nvcuda.dll`/`libcuda.so` загружается динамически. `gpu_exec` дополнительно
исполняет батч `std/neuro_7d.bplus` (ядра `neuro_gpu_popc`,
`neuro_tropical_max`, `neuro_dual_margin`, `neuro_gf256_xtime`,
`LAUNCH_LANES = 64`) и при ошибке/несовпадении откатывается на
`cpu-parallel`. Подробности — [RUNTIME.md](RUNTIME.md) §8.

### 1.5. Нейро-инструменты

| Команда | Назначение |
|---------|------------|
| `bpc neuro train` | STDP-обучение 7D-модели (`--steps`) |
| `bpc neuro agent --std` | sandbox-проверка улучшений `std/*.bplus` (`--limit`, `--apply`) |
| `bpc neuro fix <file>` | компиляторно-направленное нейро-исправление |
| `bpc neuro corpus` | генерация чистых strict-модулей (`--count`) |
| `bpc neuro phase1` | обучение SNN с нуля (`--docs`, `--samples`, `--neurons`, `--batch`) |
| `bpc neuro phase2` | sandbox-задачи с плотной наградой (`--tasks`, `--iterations`, `--no-clippy`) |
| `bpc neuro agent --task <blueprint.json>` | исполнение чертежа архитектора (`--batch`, `--iterations`, `--cargo`) |
| `bpc neuro calibrate` | сбор калибровочных источников и покрытия терминалов |
| `bpc neuro ask "<query>"` | обоснованный ответ по 7D brain |
| `bpc bake <weights.bin>` | компиляция разреженных весов в `#[plastic]` слой |

Нейро-агент проверяет кандидатов через `verify_pool` (награда
`1000/-500/-200`, пол `-4000`, `DEFAULT_WORKERS = 22`), iron oracle
(`iron_oracle`: Rust → `verify_rust_oracle` + `oracle_quality` /
`verify_rust_quality`, B-Plus → `verify_bplus_oracle`), `compiler_repair`
(до 8 диагностик: `E0308`, `E0369` и др.) и `QualityPolicy`; генератор
`typed_synth` намеренно пуст (правило честности синтеза). Бенчмарки —
`tests/hard_v2.rs` и `tests/hard_benchmark.rs`. Подробности —
[NEURO.md](NEURO.md).

### 1.6. Прочее

```text
bpc init [dir]   стартовый проект: main.bplus + llms.txt
bpc llms         краткое руководство LLM (llms.txt)
bpc mcp          MCP-сервер на stdin/stdout
bpc --version    версия
bpc --help       справка
```

Внутренние модули CLI: `args*`, `commands`, `compile`, `pipeline`,
`check_cache*`, `diag_log`, `doctor`, `dump`, `error`, `explain*`,
`fixer`, `formatter`, `gpu_cmd`, `gpu_exec`, `graph*`, `hlsl*`, `hybrid`,
`init`, `llms`, `mcp*`, `modernize*`, `native`, `neuro_*`, `render`,
`synth`, `tester`, `tester_property`, `tooling_cmd`, `verify`, `bake`.
`check_cache` кэширует проверки между запусками; `diag_log` сохраняет
диагностики для разбора; `modernize*` и `hybrid` — служебные миграции и
гибридные прогоны.

## 2. Языковой сервер (`bpc-lsp`)

`bpc-lsp` реализует Language Server Protocol 2.0 поверх JSON-RPC.
Модули: `lib`, `check`, `hover`, `json`, `lsp`, `transport`, `uri`;
бинарник — `src/main.rs`.

| Возможность | Поддержка |
|-------------|-----------|
| `initialize` | capabilities сервера |
| синхронизация документов | `openClose`, `change = 1` (полная замена), `save` с `includeText` |
| `hover` | `hoverProvider` — типы, сигнатуры, документация |
| диагностика | `publishDiagnostics` через `check_source`/`diagnostics_json` |

Протокол обмена:

```text
Content-Length: <длина в байтах>\r\n\r\n<JSON-RPC сообщение>
```

`uri.rs` преобразует `file://` URI в путь; `json.rs` — минимальный
парсер/сериализатор JSON без внешних зависимостей. Почему так: LSP —
единственный протокол, который понимают редакторы, но тянуть внешние
JSON/JSON-RPC крейты ради нескольких методов проекта не нужно.

## 3. MCP-серверы

### 3.1. `bpc mcp` / `bpc-mcp-host`

MCP-сервер компилятора (stdio) и хост MCP-клиентов. Инструменты
вызываются через JSON-RPC (`initialize`, `tools/list`, `tools/call`).
Используется для доступа агентов к компиляции, проверке и памяти
проекта без прямого доступа к файловой системе.

### 3.2. `bpc-memory-7d` (`bpc-mem-mcp`)

Сервер памяти над 7D vault (подробности — [VAULT.md](VAULT.md)):
`mem7d_briefing`, `mem7d_recall`, `mem7d_file`, `mem7d_context`,
`mem7d_search`, `mem7d_refs`, `mem7d_files`, `mem7d_check`, `mem7d_store`,
`mem7d_ingest`. Транспорт — stdio JSON-RPC; `TOOLS_JSON` содержит схемы
аргументов. Память хранится в `.bpc/vault.idx` и сохраняет узлы `mem-*`
при синхронизации. Почему так: один MCP-процесс на проект позволяет
переиспользовать уже загруженный индекс и не сканировать workspace на
каждый запрос.

## 4. Диагностика

`bpc-diagnostics` — коды `E0xxx`, байтовые спаны, рендер с исходной
строкой и подчёркиванием, `help`, машинные `fixes` (JSON), применение
безопасных исправлений (`bpc fix`). Каталог — `AGENTS/ERROR_CODES.md`,
объяснения — `bpc explain`, источник истины по числу активных кодов —
`ACTIVE_CODES` (187 кодов `E0001`…`E0702`).

Структура диагностики:

```text
Diagnostic = (code, severity, message, span [start, end), label, help, fixes[])
Fix = (title, edit { start, end, replacement })
```

Почему так: байтовые спаны детерминированы и не зависят от кодировки;
машинные `fixes` позволяют IDE и `bpc fix` применять правки без
повторного парсинга человеком.

## 5. Форматирование и исправления

- `formatter.rs` (`bpc fmt [-w]`) — каноническое форматирование без
  изменения семантики; `-w` пишет файл на месте.
- `fixer.rs` (`bpc fix [-w]`) — применяет только безопасные `fixes`
  диагностик; конфликтующие/перекрывающиеся правки отклоняются.
- `modernize*` — автоматические миграции синтаксиса.

Инвариант форматтера: `parse(format(src)) ≡ parse(src)` по AST. Почему
так: форматирование не должно менять программу; проверка на уровне AST
дешевле и строже сравнения текста.

## 6. Тесты и само-проверка

| Инструмент | Что делает |
|------------|-----------|
| `bpc test <file>` | компилирует и запускает `test`-блоки файла |
| `tester_property` | прогон свойств/генерации входов |
| `bpc doctor` | проверяет компилятор, бэкенды, окружение |
| `bpc verify` | 7-осевые дифференциальные и статические проверки |
| `cargo test --workspace` | модульные и интеграционные тесты Rust |

Тесты Rust покрывают парсер, типы, `bpc-strict`, MIR, бэкенды,
диагностику, vault, neuro, synth и verify; счёт `#[test]` — свыше 1200
атрибутов, точный прогон — `cargo +stable-x86_64-pc-windows-gnu test
--workspace`.

## 7. Формулы и контракты инструментов

```text
версия CLI:        bpc 0.0.0.10
активных кодов:    187 (E0001 … E0702)
форматы explain:   human | json | agent
LSP:               JSON-RPC 2.0, Content-Length framing, change=1
MCP:               stdio JSON-RPC, инструменты mem7d_* / neuro_agent
форматтер:         parse(format(src)) ≡ parse(src)
фикс:              применяется, если правки не пересекаются и помечены safe
PTX:               .version 8.8, sm_120 по умолчанию (--sm)
SPIR-V:            1.5, GLCompute, LocalSize [64,1,1] (--local-size)
gpu-bench:         --kernel run_token_kernel, --runs 10,
                   EXPECTED_CHECKSUM = 4_097_375_674
нейро-оракул:      reward ∈ [-4000, 1000], timeout 30/10/30 с
                   каталог oracle: BPC_NEURO_ORACLE_DIR | target/neuro_oracle
```

## 8. Почему так

| Решение | Причина |
|---------|---------|
| один бинарник `bpc` для всех задач | нет расхождений версий между компилятором, форматтером и тестером |
| JSON/agent форматы `explain` | стабильный машинный контракт для IDE и агентов |
| LSP без внешних библиотек | переносимость и малый размер; протокол покрывает нужное подмножество |
| MCP поверх stdio | работает в любом окружении без сетевых портов |
| `fixes` только безопасные | автоматическая правка не должна менять семантику |
| `doctor` и `verify` отдельными командами | диагностика окружения и семантики отделена от сборки |

## 9. Ссылки

- [RUNTIME.md](RUNTIME.md) — бэкенды и сервисы, которые запускает CLI;
- [VAULT.md](VAULT.md) — MCP-память `bpc-memory-7d`;
- [NEURO.md](NEURO.md) — команды `bpc neuro` и `neuro_agent`;
- [OPTIMIZATION.md](OPTIMIZATION.md) — `bpc synth` и `bpc verify`;
- [../AGENTS/COMMANDS.md](../AGENTS/COMMANDS.md) — сборка, тесты, отладка;
- [../AGENTS/ERROR_CODES.md](../AGENTS/ERROR_CODES.md) — каталог кодов;
- [language/diagnostics.md](language/diagnostics.md) — диагностика языка.
