# Документация B-Plus

Индекс документов. Ссылки относительные; каждый новый документ добавляется
сюда и в [../AGENTS/README.md](../AGENTS/README.md).

## 1. Основные документы

| Документ | Содержание |
|----------|------------|
| [../README.md](../README.md) | обзор, сборка, команды, тесты |
| [FORMAL.md](FORMAL.md) | формальная модель: определения, теоремы, доказательства, границы применимости |
| [LANGUAGE.md](LANGUAGE.md) | хартия языка v1: правила, домены, границы |
| [LANGUAGE_MODEL.md](LANGUAGE_MODEL.md) | математическая модель языка и объяснение решений: формулы и «почему так» |
| [MATH.md](MATH.md) | сводная математическая шпаргалка формул всего проекта |
| [NEURO.md](NEURO.md) | нейро-подсистема: SNN, 7D, алгебры, STDP, агент |
| [ANASTASIA.md](ANASTASIA.md) | дневник сети Anastasia: прогресс сети на 1.07 млрд параметров |
| [ANASTASIA_HEMISPHERES.md](ANASTASIA_HEMISPHERES.md) | полное описание сети Anastasia: два полушария, лобные доли, 7D Vault, сознание и тело, речь, обучение, оракулы |
| [VAULT.md](VAULT.md) | 7D vault: слои, BM25, активация, MCP-память |
| [RUNTIME.md](RUNTIME.md) | рантайм: бэкенды, PE/ELF, ABI, сервисы, GPU, сеть |
| [BENCHMARKS.md](BENCHMARKS.md) | замеры B-Plus против Rust: 34 пары, таблица, честный паритет и `fair_bench.rs` |
| [OPTIMIZATION.md](OPTIMIZATION.md) | проходы MIR, e-graph, синтез, 7-осевая верификация |
| [TOOLING.md](TOOLING.md) | CLI, LSP, MCP, диагностика, форматирование, фиксы |
| [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) | конвейер, крейты, диагностика, платформы |
| [../AGENTS/INTERNALS.md](../AGENTS/INTERNALS.md) | карта исходников и инварианты проходов |
| [../AGENTS/STRICTNESS.md](../AGENTS/STRICTNESS.md) | абстрактные области и правила `bpc-strict` |
| [../AGENTS/STATUS.md](../AGENTS/STATUS.md) | состояние репозитория и проверки |
| [../AGENTS/README.md](../AGENTS/README.md) | точка входа для разработчиков и агентов |
| [../CODE_RULES.md](../CODE_RULES.md) | правила кода и границ проекта |
| [../CHANGELOG.md](../CHANGELOG.md) | история изменений |

## 2. Справочник языка

| Тема | Документ |
|------|----------|
| Индекс справочника | [language/README.md](language/README.md) |
| Состояния и события PLAN | [language/plan.md](language/plan.md) |
| Переменные и присваивания | [language/variables.md](language/variables.md) |
| Типы и литералы | [language/types.md](language/types.md) |
| Операторы | [language/operators.md](language/operators.md) |
| Управляющие конструкции | [language/control-flow.md](language/control-flow.md) |
| Функции | [language/functions.md](language/functions.md) |
| Массивы и срезы | [language/collections.md](language/collections.md) |
| Структуры и enum | [language/structs-enums.md](language/structs-enums.md) |
| Комментарии | [language/comments.md](language/comments.md) |
| Диагностика | [language/diagnostics.md](language/diagnostics.md) |
| METAL | [language/metal.md](language/metal.md) |
| English reference | [language/en/README.md](language/en/README.md) |

## 3. Устройство и правила

| Документ | Содержание |
|----------|------------|
| [ZERO_COPY.md](ZERO_COPY.md) | раскладка, endian, GPU-раскладка, сетевой слой |
| [../AGENTS/PLATFORMS.md](../AGENTS/PLATFORMS.md) | PE32+ и ELF64 из одного исходника |
| [../AGENTS/DEPENDENCIES.md](../AGENTS/DEPENDENCIES.md) | зависимости и автономность |
| [../AGENTS/RUST_LAYER.md](../AGENTS/RUST_LAYER.md) | Rust-крейты и границы |
| [../AGENTS/PHILOSOPHY.md](../AGENTS/PHILOSOPHY.md) | инварианты и границы проекта |
| [../AGENTS/CODE_STYLE.md](../AGENTS/CODE_STYLE.md) | стиль кода |
| [../AGENTS/ERROR_CODES.md](../AGENTS/ERROR_CODES.md) | каталог кодов диагностик |
| [../AGENTS/AI_ERRORS.md](../AGENTS/AI_ERRORS.md) | протокол структурированных диагностик |
| [../AGENTS/COMMANDS.md](../AGENTS/COMMANDS.md) | сборка, тесты, отладка |
| [../AGENTS/GOTCHAS.md](../AGENTS/GOTCHAS.md) | известные ловушки |
| [../AGENTS/TREE.md](../AGENTS/TREE.md) | дерево репозитория |
| [../AGENTS/AGENTS_TREE.md](../AGENTS/AGENTS_TREE.md) | дерево каталога `AGENTS/` |

## 4. Защита и примеры

| Документ | Содержание |
|----------|------------|
| [ROADMAP.md](ROADMAP.md) | дорожная карта и критерии готовности |
| [defense/THESES.md](defense/THESES.md) | тезисы доклада |
| [defense/RUST_VS_BPLUS.md](defense/RUST_VS_BPLUS.md) | сравнение Rust и B-Plus |
| [defense/DEMO.md](defense/DEMO.md) | сценарий демо `E0418`–`E0428` |
| [../examples/README.md](../examples/README.md) | примеры `.bplus` |
| [../tests/README.md](../tests/README.md) | E2E, уроки, формат `cases.txt` |
| [../benchmarks/RESULTS.md](../benchmarks/RESULTS.md) | замеры B-Plus против Rust |
