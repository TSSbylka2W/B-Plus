# Справочник языка B-Plus

Индекс тем справочника. B-Plus — компилируемый язык с собственным синтаксисом:
`{}`-блоки, `fn`, `let`/`let mut`/`var`, явные типы, домены METAL и PLAN.
Формальная модель и границы утверждений — [docs/FORMAL.md](../FORMAL.md);
обзор языка — [docs/LANGUAGE.md](../LANGUAGE.md); математическая модель с
формулами и объяснением решений — [docs/LANGUAGE_MODEL.md](../LANGUAGE_MODEL.md).

## 1. Темы

| Тема | Документ | Статус |
|------|----------|--------|
| Состояния, события, guard, тело перехода | [plan.md](plan.md) | ✅ |
| Переменные и присваивания | [variables.md](variables.md) | ✅ |
| Типы и литералы | [types.md](types.md) | ✅ |
| Операторы и приоритеты | [operators.md](operators.md) | ✅ |
| `if`, `while`, `for`, `break`, `continue`, `match`, `when` | [control-flow.md](control-flow.md) | ✅ |
| Функции, параметры, `return`, `extern fn` | [functions.md](functions.md) | ✅ |
| Массивы и срезы | [collections.md](collections.md) | ✅ |
| Структуры и перечисления | [structs-enums.md](structs-enums.md) | ✅ |
| Комментарии | [comments.md](comments.md) | ✅ |
| Ошибки и диагностика | [diagnostics.md](diagnostics.md) | ✅ |
| Обзор домена METAL | [metal.md](metal.md) | ✅ |

Английские версии: [en/README.md](en/README.md).

Обозначения: ✅ — реализовано и покрыто проверками; 🟡 — синтаксис
принимается, поведение ограничено; ⛔ — не реализовано, в продакшене не
использовать.

## 2. Два домена

```text
B-Plus = METAL ∪ PLAN
METAL : fn, let/let mut/var, типы, struct/enum, pipeline, HLSL
PLAN  : state, on, always, timeout, entry, exit, fire, final state
```

- **METAL** — обычный код: функции, переменные, типы, циклы, `extern fn`,
  `pipeline`/HLSL.
- **PLAN** — детерминированные машины состояний: `state`, переходы `on`/
  `always`/`timeout`, `entry`/`exit`, `fire`.

Компилятор разбирает файл целиком и классифицирует объявление по виду:
`state` относится к PLAN, `fn` и `pipeline` — к METAL. Один файл может
содержать оба домена.

## 3. Базис проверки

Текущая реализация — Rust-компилятор `bpc 0.0.0.10`, 16 крейтов в
`crates/`. Проверка возможностей:

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
```

`cargo test --workspace` включает unit-тесты крейтов и уроки
`tests/lessons/`; E2E-раннер исполняет `tests/e2e/cases.txt` (82 кейса на
Windows-цели, 79 — на Linux-цели; 3 Windows-only пропускаются). Для
англоязычной среды: `cargo test --workspace` и `cargo build -p bpc-cli`.

## 4. Границы

Документация фиксирует только проверенные свойства. Конструкция, помеченная
⛔, может разбираться парсером, но не обязана давать корректный код; в рабочих
программах она не используется. Если поведение не описано в этом справочнике,
источник истины — `crates/` и тесты.

## 5. Ссылки

- [Общий индекс документации](../README.md)
- [Формальная модель](../FORMAL.md)
- [Дорожная карта](../ROADMAP.md)
- [Состояние проекта](../../AGENTS/STATUS.md)
- [Коды ошибок](../../AGENTS/ERROR_CODES.md)
