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
| [LANGUAGE.md](LANGUAGE.md) | все | краткая спека языка |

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
| [`../examples/`](../examples/README.md) | `hello`, `fib`, `fizzbuzz`, `plan/lock`, `plan/counter`, `plan/guard`, `plan/body` |
| [`../tests/e2e/`](../tests/README.md) | E2E: `cases.txt`, `run.ps1`, `expected/` |

## Правило поддержки

Каждый новый документ добавляется в этот индекс и в
[../AGENTS/README.md](../AGENTS/README.md). Ссылки всегда относительные,
чтобы документация работала и в GitLab, и в локальном клоне.
