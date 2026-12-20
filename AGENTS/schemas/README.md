# Схемы диагностики

Машиночитаемые контракты `bpc 1.0.0-dev`: JSON Schema 2020-12, только
реально существующие форматы и поля.

## 1. Файлы

| Файл | Контракт | Источник |
|------|----------|----------|
| `diagnostic.schema.json` | объект `bpc_diagnostics::Diagnostic` | `to_json_line`, `diagnostic` в `BPC_DIAG_LOG`, `render_json_lines` |
| `explain.schema.json` | карточка `bpc.explain/1` | `bpc explain <code> --format=json` и `--format=agent` (вывод одинаков) |
| `diag_log.schema.json` | одна JSONL-строка журнала | `BPC_DIAG_LOG` |
| `examples/` | эталоны | `diagnostic.json`, `explain.json`, `diag_log.jsonl` |

## 2. `Diagnostic`

Сериализуются все 13 полей всегда, включая `null` и пустые массивы:

```text
D = {
  id : ^E[0-9]{4}$,
  severity : error|warning|note|help,
  stage : lexer|parser|frontend|hir|thir|bir|mir|backend|linker|internal,
  message : Text \ {""},
  file : Path | null,
  span : { start : ℕ, end : ℕ } | null,    -- байты UTF-8, end исключающий
  expected : Text | null,
  found : Text | null,
  help : Text | null,
  fixes : [Fix],
  related : [{ file, span, message }],
  docs : [Text],
  trace_id : Text | null
}

Fix  = { title, safety : safe|unsafe, edits : [Edit] }
Edit = { start : ℕ, end : ℕ, replacement : Text }
```

- `Fix::try_new` / `Edit::try_new`: `end ≥ start`; правки одного `Fix` не
  пересекаются.
- `Diagnostic::validate`:
  ```text
  stage ≠ internal ⇒ span ≠ null
  severity = error ∧ stage ≠ internal ⇒ help ≠ null ∨ |fixes| > 0
  stage = internal ⇒ trace_id ≠ null ∧ |fixes| = 0
  ```
- `stage` — `Diagnostic::Stage`; слой каталога `explain` (`parse`, `sema`,
  `type`, `layout`, `strict`, `frontend`, `hir`, `bir`, `mir`) —
  независимая классификация.
- Полей `line`, `column`, `schema`, `fingerprint` нет.
- `docs` — массив строк, например `["AGENTS/ERROR_CODES.md#E0403"]`.
- Порядок диагностик:
  `key(d) = (file ?? "", span.start ?? 0, id)`.

## 3. `bpc explain` JSON

```json
{"schema":"bpc.explain/1","id":"E0403","title":"duplicate match arm","stage":"strict","message":"duplicate match arm pattern","help":"remove the arm that repeats an earlier pattern","example":"match x { 0 => 1, 0 => 2, _ => 3 }","docs":"AGENTS/ERROR_CODES.md#E0403"}
```

Все 8 полей обязательны; `schema = "bpc.explain/1"`; каталог содержит 119
кодов; `docs = "AGENTS/ERROR_CODES.md#" + id`.

## 4. `BPC_DIAG_LOG`

При непустой `BPC_DIAG_LOG` каждый вызов `bpc`, вернувший `Err`,
дописывает JSONL-строки:

```text
Envelope = {
  ts : number,                 -- Unix-секунды с дробной частью
  event : "diagnostic",
  kind : diagnostics|usage|io|runtime,
  args : [Text],               -- аргументы CLI без имени программы
  diagnostic? : Diagnostic,    -- iff kind = diagnostics
  message? : Text              -- iff kind ∈ {usage, io, runtime}
}
```

- `kind = diagnostics` — по строке на диагностику, поле `diagnostic`.
- `kind ∈ {usage, io, runtime}` — одна строка с `message`.
- Поля кода возврата нет; журнал не меняет код возврата; ошибки
  открытия/записи игнорируются.
- При `Ok`-выходе записи нет, включая `bpc run` с ненулевым кодом дочерней
  программы.
- `--format` у `check`/`strict`/`run`/`fix` отсутствует: JSON диагностик из
  CLI доступен только через `BPC_DIAG_LOG`.

## 5. Проверка примеров

```powershell
npx ajv-cli validate --spec=draft2020 -s AGENTS/schemas/diagnostic.schema.json -d AGENTS/schemas/examples/diagnostic.json
npx ajv-cli validate --spec=draft2020 -s AGENTS/schemas/explain.schema.json -d AGENTS/schemas/examples/explain.json
npx ajv-cli validate --spec=draft2020 -s AGENTS/schemas/diag_log.schema.json -d AGENTS/schemas/examples/diag_log.jsonl --data-format=jsonl
```

`diag_log.schema.json` ссылается на `diagnostic.schema.json`; при проверке
вне `AGENTS/schemas/` подключать обе схемы (`-r`). `ajv-cli` не нужен для
сборки и в репозитории не хранится.

## 6. Добавление кода диагностики

1. Выбрать свободный код и слой (каталог генерируется из `explain_*.rs`).
2. Добавить `Entry` в `crates/bpc-cli/src/explain_*.rs`.
3. Обновить `ACTIVE_CODES` в `crates/bpc-cli/src/explain_tests.rs` (точное
   равенство множеств).
4. Реализовать проверку в соответствующем крейте и тест на код/спан.
5. Перегенерировать `AGENTS/ERROR_CODES.md` и таблицы
   `docs/language[/en]/diagnostics.md`.
6. Убедиться, что `Diagnostic` проходит `validate` и сериализуется по
   `diagnostic.schema.json`.
