# Документация B+

Один индекс, из которого видно всё остальное. Документация намеренно разбита
на небольшие файлы: читай только то, что нужно, и переходи по ссылкам.

## С чего начать

| Документ | Для кого | О чём |
|----------|----------|-------|
| [../README.md](../README.md) | все | обзор, сборка, быстрый старт, команды `bpc` |
| [../AGENTS/README.md](../AGENTS/README.md) | ИИ-агенты | точка входа, порядок чтения, запреты |
| [../AGENTS/STATUS.md](../AGENTS/STATUS.md) | агенты | актуальное состояние, проверки, что дальше |
| [language/README.md](language/README.md) | все | справочник языка по темам |
| [language/diagnostics.md](language/diagnostics.md) | все | диагностика и все 119 активных кодов |
| [language/en/README.md](language/en/README.md) | English readers | English language reference |
| [../AGENTS/ERROR_CODES.md](../AGENTS/ERROR_CODES.md) | все | полный каталог кодов с примерами и источниками |
| [ROADMAP.md](ROADMAP.md) | все | дорожная карта и критерии готовности |
| [ZERO_COPY.md](ZERO_COPY.md) | все | zero-copy фундамент: раскладка, endian, GPU, сеть |
| [../CHANGELOG.md](../CHANGELOG.md) | все | канонический changelog на английском |
| [defense/THESES.md](defense/THESES.md) | докладчик | тезисы выступления на защите |
| [defense/RUST_VS_BPLUS.md](defense/RUST_VS_BPLUS.md) | все | сравнение Rust и B+ по строгости |
| [defense/DEMO.md](defense/DEMO.md) | докладчик | сценарий живого демо `E0418`–`E0428` |

## Справочник языка

| Тема | Документ | Статус |
|------|----------|--------|
| Состояния и события PLAN | [language/plan.md](language/plan.md) | ✅ |
| Переменные и присваивания | [language/variables.md](language/variables.md) | ✅ |
| Типы и литералы | [language/types.md](language/types.md) | ✅ |
| Операторы | [language/operators.md](language/operators.md) | ✅ |
| Управляющие конструкции | [language/control-flow.md](language/control-flow.md) | ✅ |
| Функции | [language/functions.md](language/functions.md) | ✅ |
| Массивы и срезы | [language/collections.md](language/collections.md) | ✅ |
| Структуры и enum | [language/structs-enums.md](language/structs-enums.md) | ✅ |
| Комментарии | [language/comments.md](language/comments.md) | ✅ |
| Диагностика | [language/diagnostics.md](language/diagnostics.md) | ✅ |
| METAL | [language/metal.md](language/metal.md) | ✅ |

Английские версии: [language/en/README.md](language/en/README.md).

## Устройство компилятора

| Документ | О чём |
|----------|-------|
| [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) | слои компилятора, бэкенды, рантаймы, форматы PE/ELF |
| [../AGENTS/INTERNALS.md](../AGENTS/INTERNALS.md) | пайплайн от токена до машинного кода |
| [../AGENTS/PLATFORMS.md](../AGENTS/PLATFORMS.md) | Windows PE и Linux ELF из одного `.bplus` |
| [../AGENTS/DEPENDENCIES.md](../AGENTS/DEPENDENCIES.md) | автономность сборки и рантайма |
| [../AGENTS/RUST_LAYER.md](../AGENTS/RUST_LAYER.md) | Rust-крейты, границы и правила |
| [../AGENTS/TREE.md](../AGENTS/TREE.md) | дерево репозитория |

## Правила и строгость

| Документ | О чём |
|----------|-------|
| [../AGENTS/PHILOSOPHY.md](../AGENTS/PHILOSOPHY.md) | зачем язык, идеология, границы |
| [../AGENTS/CODE_STYLE.md](../AGENTS/CODE_STYLE.md) | правила кода и комментариев |
| [../CODE_RULES.md](../CODE_RULES.md) | правила разработки, стека и сборки |
| [../AGENTS/STRICTNESS.md](../AGENTS/STRICTNESS.md) | что именно запрещает строгий чекер |
| [../AGENTS/ERROR_CODES.md](../AGENTS/ERROR_CODES.md) | стабильные коды диагностик |
| [../AGENTS/AI_ERRORS.md](../AGENTS/AI_ERRORS.md) | типичные ошибки ИИ-агентов |

## Работа с репозиторием

| Документ | О чём |
|----------|-------|
| [../AGENTS/COMMANDS.md](../AGENTS/COMMANDS.md) | сборка, тесты, запуск, E2E |
| [../AGENTS/GOTCHAS.md](../AGENTS/GOTCHAS.md) | реальные грабли |
| [../AGENTS/AGENTS_TREE.md](../AGENTS/AGENTS_TREE.md) | дерево папки `AGENTS/` |

## Примеры и тесты

| Где | Что |
|-----|-----|
| [`../examples/`](../examples/README.md) | примеры `.bplus`: METAL, PLAN, GPU, сеть, файлы, память, generics, closures, stage3–stage9 |
| [`../tests/e2e/`](../tests/README.md) | E2E: `cases.txt` (79 кейсов; на Linux-цели 76, 3 Windows-only пропускаются, 1 freestanding), `run.ps1`, `expected/` |
| [`../tests/lessons/`](../tests/README.md) | 14 уроков-регрессий на коды диагностик |
| [`../benchmarks/`](../benchmarks/RESULTS.md) | бенчмарки B+ против Rust (`compare.ps1`: `collatz`, `fib`, `field_stream`, `loop_sum`, `matmul`, `sieve`, `sort`; честные замеры 2026-12-20) |

## Релизы и история

| Где | Что |
|-----|-----|
| [`../releases/`](../releases/README.md) | архивы `bpc` эпохи Zig (исторические) |
| [`../releases/HISTORY.md`](../releases/HISTORY.md) | история версий до Rust-миграции |
| [`../CHANGELOG.md`](../CHANGELOG.md) | текущий changelog, включая `1.0.0-dev` |
| [`../zig/`](../zig/build.zig) | устаревшая Zig-реализация, сохранённая как история |

## Правило поддержки

Каждый новый документ добавляется в этот индекс и в
[../AGENTS/README.md](../AGENTS/README.md). Ссылки всегда относительные,
чтобы документация работала и в GitLab, и в локальном клоне.
