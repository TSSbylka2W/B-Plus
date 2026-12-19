# Справочник языка B+

Один индекс по темам. Большие разделы README разбиты на небольшие документы,
чтобы каждую тему можно было читать отдельно.

## С чего начать

| Тема | Документ | Статус |
|------|----------|--------|
| Состояния, события, guard, тело перехода | [plan.md](plan.md) | ✅ |
| Переменные и присваивания | [variables.md](variables.md) | ✅ |
| Типы и литералы | [types.md](types.md) | ✅ |
| Операторы и приоритеты | [operators.md](operators.md) | ✅ |
| `if`, `while`, `for`, `break`, `continue` | [control-flow.md](control-flow.md) | ✅ |
| Функции, параметры, `return`, `extern fn` | [functions.md](functions.md) | ✅ |
| Массивы и срезы | [collections.md](collections.md) | ✅ |
| Структуры и перечисления | [structs-enums.md](structs-enums.md) | ✅ |
| Комментарии | [comments.md](comments.md) | ✅ |
| Ошибки и диагностика | [diagnostics.md](diagnostics.md) | ✅ |
| Обзор домена METAL | [metal.md](metal.md) | ✅ |

Английские версии: [en/README.md](en/README.md).

## Обозначения

| Знак | Значение |
|------|----------|
| ✅ | работает и проверено на практике |
| 🟡 | синтаксис принимается, поведение ограничено |
| ⛔ | WIP: не реализовано, не использовать в продакшене |

## Два домена

B+ описывает ровно два домена в одном синтаксисе:

- **PLAN** — машины состояний: `state`, `on`, `always`, `entry`, `exit`, `fire`.
- **METAL** — обычный код: `fn`, `var`, `if`, `while`, `for`, `extern fn`.
  GPU/pipeline (`pipeline`, генерация HLSL) относится к METAL, а не к
  отдельному домену.

Компилятор разбирает файл целиком и сам определяет, к какому домену относится
объявление.

## Проверенный базис

Текущая реализация — Rust-компилятор `bpc 1.0.0-dev`. Возможности проверяются
командами:

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
```

`cargo test --workspace` включает unit-тесты всех крейтов и уроки
`tests/lessons/`; E2E-раннер прогоняет кейсы из `tests/e2e/cases.txt`.
Дерево `zig/` и `build.ps1` относятся к устаревшей Zig-реализации.

## Важно

Документация честно отмечает границы возможностей. Если конструкция помечена
⛔, она может разбираться парсером, но ещё не даёт корректный код. Не
используйте её в рабочих программах до снятия пометки.

## Ссылки

- [Общий индекс документации](../README.md)
- [Дорожная карта](../ROADMAP.md)
- [Состояние проекта](../../AGENTS/STATUS.md)
- [Коды ошибок](../../AGENTS/ERROR_CODES.md)
