# Документация B+

Один индекс, из которого видно всё остальное. Документация намеренно разбита
на небольшие файлы: читай только то, что нужно, и переходи по ссылкам.

## С чего начать

| Документ | Для кого | О чём |
|----------|----------|-------|
| [../README.md](../README.md) | все | установка, быстрый старт, синтаксис, примеры |
| [../AGENTS/README.md](../AGENTS/README.md) | ИИ-агенты | точка входа, порядок чтения, запреты |
| [../AGENTS/STATUS.md](../AGENTS/STATUS.md) | агенты | что сделано, что сломано, что дальше |
| [ROADMAP.md](ROADMAP.md) | все | вехи P0–P5 и definition of done |
| [ZERO_COPY.md](ZERO_COPY.md) | все | zero-copy фундамент: раскладка, endian, GPU, `std::net` (M1–M5) |
| [language/README.md](language/README.md) | все | справочник языка по темам |
| [LANGUAGE.md](LANGUAGE.md) | все | краткая спека и границы языка |
| [defense/THESES.md](defense/THESES.md) | докладчик | тезисы выступления на защите |
| [defense/RUST_VS_BPLUS.md](defense/RUST_VS_BPLUS.md) | все | сравнение Rust и B+ по строгости |
| [defense/DEMO.md](defense/DEMO.md) | докладчик | сценарий живого демо `E0418`–`E0428` |

## Справочник языка

Большие разделы README разбиты на небольшие документы:

| Тема | Документ | Статус |
|------|----------|--------|
| Состояния и события PLAN | [language/plan.md](language/plan.md) | ✅ |
| Переменные | [language/variables.md](language/variables.md) | 🟡 |
| Типы | [language/types.md](language/types.md) | ✅ |
| Операторы | [language/operators.md](language/operators.md) | ✅ |
| Управляющие конструкции | [language/control-flow.md](language/control-flow.md) | ✅ |
| Функции | [language/functions.md](language/functions.md) | ✅ |
| Массивы и срезы | [language/collections.md](language/collections.md) | 🟡 |
| Структуры и enum | [language/structs-enums.md](language/structs-enums.md) | 🟡 |
| Комментарии | [language/comments.md](language/comments.md) | ✅ |
| Диагностика | [language/diagnostics.md](language/diagnostics.md) | ✅ |
| METAL | [language/metal.md](language/metal.md) | ✅ |

Английские версии: [language/en/README.md](language/en/README.md).

## Устройство компилятора

| Документ | О чём |
|----------|-------|
| [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) | слои компилятора, линкеры, рантаймы |
| [../AGENTS/INTERNALS.md](../AGENTS/INTERNALS.md) | пайплайн от токена до машинного кода |
| [../AGENTS/PLATFORMS.md](../AGENTS/PLATFORMS.md) | Windows PE и Linux ELF из одного `.b+` |
| [../AGENTS/DEPENDENCIES.md](../AGENTS/DEPENDENCIES.md) | самописность, ноль внешних зависимостей |
| [../AGENTS/RUST_LAYER.md](../AGENTS/RUST_LAYER.md) | строгий драйвер, типы, диагностика на Rust |
| [../AGENTS/TREE.md](../AGENTS/TREE.md) | полное дерево репозитория |

## Правила и строгость

| Документ | О чём |
|----------|-------|
| [../AGENTS/PHILOSOPHY.md](../AGENTS/PHILOSOPHY.md) | зачем язык, идеология, границы |
| [../AGENTS/CODE_STYLE.md](../AGENTS/CODE_STYLE.md) | правила кода, включая запрет комментариев |
| [../AGENTS/STRICTNESS.md](../AGENTS/STRICTNESS.md) | что именно запрещает строгий чекер |
| [../AGENTS/ERROR_CODES.md](../AGENTS/ERROR_CODES.md) | стабильные коды диагностик |
| [../AGENTS/AI_ERRORS.md](../AGENTS/AI_ERRORS.md) | типичные ошибки ИИ-агентов и как их чинить |

## Работа с репозиторием

| Документ | О чём |
|----------|-------|
| [../AGENTS/COMMANDS.md](../AGENTS/COMMANDS.md) | сборка, тесты, запуск, отладка, синхронизация |
| [../AGENTS/GOTCHAS.md](../AGENTS/GOTCHAS.md) | реальные грабли |
| [../AGENTS/AGENTS_TREE.md](../AGENTS/AGENTS_TREE.md) | дерево папки `AGENTS/` и правила поддержки |

## Примеры и тесты

| Где | Что |
|-----|-----|
| [`../examples/`](../examples/README.md) | `hello`, `fib`, `fizzbuzz`, `basics`, `arrays`, `slices`, `imports`, `bounds`, `bounds_fail`, `types_lite`, `struct_literals`, `references`, `floats`, `plan/*` (включая `statevar`, `stdin_events`, `always`, `guards_chain`, `prelude`), `gpu/blur` |
| [`../tests/e2e/`](../tests/README.md) | E2E: `cases.txt`, `run.ps1`, `expected/` (22 кейса: Windows PE и ELF-образы) |
| [`../benchmarks/`](../benchmarks/RESULTS.md) | `fib`, `loop_sum`, `sieve`, `collatz`, `sort`, `matmul` на B+, C, C++, Zig, Rust и Python + [`compare.ps1`](../benchmarks/compare.ps1) и [`RESULTS.md`](../benchmarks/RESULTS.md) |

## Релизы

| Где | Что |
|-----|-----|
| [`../releases/`](../releases/README.md) | архивы `bpc` для Windows и Linux, по папке на версию |
| [`../releases/HISTORY.md`](../releases/HISTORY.md) | история всех версий: что менялось и когда |
| [`../releases/0.2.2/`](../releases/0.2.2/NOTES.md) | заметки текущего релиза и отчёт о тестах |
| [`../CHANGELOG.md`](../CHANGELOG.md) | канонический changelog на английском |

## Правило поддержки

Каждый новый документ добавляется в этот индекс и в
[../AGENTS/README.md](../AGENTS/README.md). Ссылки всегда относительные,
чтобы документация работала и в GitLab, и в локальном клоне.
