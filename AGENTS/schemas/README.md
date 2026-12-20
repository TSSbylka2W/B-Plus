# Схемы диагностики B+

Машиночитаемые контракты текущего Rust-компилятора `bpc 1.0.0-dev`.
Схемы написаны на [JSON Schema 2020-12](https://json-schema.org/draft/2020-12/schema)
и описывают только реально существующие форматы; полей и команд, которых нет
в CLI, здесь нет.

## Файлы

| Файл | Что описывает | Кто и когда выдаёт |
|------|---------------|--------------------|
| `diagnostic.schema.json` | объект `bpc_diagnostics::Diagnostic` | `to_json_line`, строки `diagnostic` в `BPC_DIAG_LOG`, `render_json_lines` |
| `explain.schema.json` | карточка `bpc.explain/1` | `bpc explain <code> --format=json` и `--format=agent` (вывод одинаковый) |
| `diag_log.schema.json` | одну JSONL-строку журнала | `BPC_DIAG_LOG`, по строке на диагностику или сообщение об ошибке |
| `examples/` | эталонные примеры | `diagnostic.json`, `explain.json`, `diag_log.jsonl` (JSONL) |

## `Diagnostic`

Сериализуются все 13 полей, всегда, включая `null` и пустые массивы:
`id`, `severity`, `stage`, `message`, `file`, `span`, `expected`, `found`,
`help`, `fixes`, `related`, `docs`, `trace_id`.

- `id` — `^E[0-9]{4}$`; `severity` — `error|warning|note|help`.
- `stage` — `lexer|parser|frontend|hir|thir|bir|mir|backend|linker|internal`.
  Это перечисление `Diagnostic::Stage`; слой в `bpc explain` (`parse`, `sema`,
  `type`, `layout`, `strict`, `frontend`, `hir`, `bir`, `mir`) — отдельная
  классификация каталога.
- `file` — строка или `null`; `span` — `{"start":N,"end":N}` (байтовые
  смещения UTF-8, `end` исключающий) или `null`. Полей `line`/`column`,
  `schema`, `fingerprint` нет.
- `fixes[]`: `{title, safety, edits}`; `safety` только `safe|unsafe`;
  `edits[]`: `{start, end, replacement}`. Правки одного `Fix` не пересекаются,
  `end >= start` (проверяет `Fix::try_new`/`Edit::try_new`).
- `related[]`: `{file, span, message}`; `docs` — массив строк (например
  `["AGENTS/ERROR_CODES.md#E0403"]`).
- `Diagnostic::validate`: не-`internal` диагностика обязана иметь `span`;
  `error` (не `internal`) обязан иметь `help` или хотя бы один `fix`;
  `internal` обязан иметь `trace_id` и не должен нести `fixes`.
- Порядок диагностик детерминирован:
  `(file.unwrap_or(""), span.start.unwrap_or(0), id)`.

## `bpc explain` JSON

`bpc explain E0403 --format=json` и `--format=agent` печатают одну строку:

```json
{"schema":"bpc.explain/1","id":"E0403","title":"duplicate match arm","stage":"strict","message":"duplicate match arm pattern","help":"remove the arm that repeats an earlier pattern","example":"match x { 0 => 1, 0 => 2, _ => 3 }","docs":"AGENTS/ERROR_CODES.md#E0403"}
```

Все восемь полей обязательны; `schema` всегда `"bpc.explain/1"`. Каталог
содержит 117 кодов, `docs` всегда `AGENTS/ERROR_CODES.md#<id>`.

## `BPC_DIAG_LOG`

Если переменная `BPC_DIAG_LOG` задана и не пуста, каждый неуспешный вызов
`bpc` (команда вернула `Err`) дописывает в файл JSONL-строки:

- конверт: `ts` (число — Unix-секунды с дробной частью), `event` всегда
  `"diagnostic"`, `kind` (`diagnostics|usage|io|runtime`), `args` (массив
  строк — аргументы CLI без имени программы);
- при `kind == "diagnostics"` — поле `diagnostic` (объект из
  `diagnostic.schema.json`), по строке на каждую диагностику;
- при `kind` `usage`/`io`/`runtime` — поле `message` (строка).

Поля кода возврата нет; журнал не меняет код возврата; ошибки открытия или
записи файла игнорируются. При `Ok`-выходе записи нет (в том числе если
дочерняя программа `bpc run` вернула ненулевой код). У `check`/`strict`/
`run`/`fix` нет флага `--format` — JSON диагностик из CLI доступен только
через `BPC_DIAG_LOG`.

## Проверка примеров

```powershell
npx ajv-cli validate --spec=draft2020 -s AGENTS/schemas/diagnostic.schema.json -d AGENTS/schemas/examples/diagnostic.json
npx ajv-cli validate --spec=draft2020 -s AGENTS/schemas/explain.schema.json -d AGENTS/schemas/examples/explain.json
npx ajv-cli validate --spec=draft2020 -s AGENTS/schemas/diag_log.schema.json -d AGENTS/schemas/examples/diag_log.jsonl --data-format=jsonl
```

`diag_log.schema.json` ссылается на `diagnostic.schema.json`; при проверке
вне каталога `AGENTS/schemas/` подключайте обе схемы (`-r`). Узел `ajv-cli`
не нужен для сборки и в репозитории не хранится.

## Как добавить код диагностики

1. Выбрать свободный код и слой в `AGENTS/ERROR_CODES.md` (каталог
   генерируется из `explain_*.rs`).
2. Добавить карточку `Entry` в `crates/bpc-cli/src/explain_*.rs`.
3. Обновить `ACTIVE_CODES` в `crates/bpc-cli/src/explain_tests.rs` — тест
   требует точного равенства множеств.
4. Реализовать проверку в соответствующем крейте и тест на код/спан.
5. Перегенерировать `AGENTS/ERROR_CODES.md` и таблицы
   `docs/language[/en]/diagnostics.md`.
6. Убедиться, что `Diagnostic` проходит `validate` и сериализуется по
   `diagnostic.schema.json`.
