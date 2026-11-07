# Схемы диагностики B+

Машиночитаемые контракты для ИИ-агентов и инструментов. Источник правды —
[JSON Schema 2020-12](https://json-schema.org/draft/2020-12/schema).

## Файлы

| Файл | Схема | Когда печатается |
|------|-------|------------------|
| `meta.schema.json` | `bpc.meta/1` | первая строка потока |
| `diagnostic.schema.json` | `bpc.diagnostic/1` | по одной строке на диагностику |
| `summary.schema.json` | `bpc.summary/1` | последняя строка потока |
| `examples/` | — | эталонные примеры для тестов |

## Формат потока

`bpc check <file> --format=agent` печатает JSON Lines:

```
meta
diagnostic
diagnostic
...
summary
```

`bpc check <file> --format=json` печатает один объект:

```json
{
  "schema": "bpc.report/1",
  "meta": { },
  "diagnostics": [ ],
  "summary": { }
}
```

## Инварианты

1. Поля `schema` всегда присутствуют.
2. `id` соответствует `^E[0-9]{4}$`.
3. `span.start` и `span.end` — байтовые смещения UTF-8, `end` исключающий.
4. `line`, `column` — 1-based.
5. `fixes[].edits` не пересекаются между собой.
6. `internal` не содержит `fixes`, но содержит `trace_id`.
7. `docs` указывает на `AGENTS/ERROR_CODES.md#E....`.
8. Порядок диагностик детерминирован.
9. В машинном режиме нет ANSI-последовательностей.
10. `summary.exit_code` совпадает с кодом возврата процесса.

## Проверка схем

```powershell
npm install -g ajv-cli
ajv validate -s AGENTS/schemas/diagnostic.schema.json -d AGENTS/schemas/examples/diagnostic.json
```

До появления Rust-слоя схемы используются как контракт для тестов и для
ревью новых диагностик.

## Добавление новой диагностики

1. Выбрать свободный код в диапазоне стадии.
2. Описать его в `AGENTS/ERROR_CODES.md`.
3. Добавить пример в `AGENTS/schemas/examples/`.
4. Убедиться, что пример валидируется схемой.
5. Добавить тест: код, спаны, отсутствие каскадов.
6. Только после этого — реализация проверки.
