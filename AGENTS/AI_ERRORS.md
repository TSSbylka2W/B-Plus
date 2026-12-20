# Диагностика как API

Компилятор возвращает структурированные диагностики; человеческий текст —
один из рендеров. Источник правды — `bpc_diagnostics::Diagnostic` и каталог
`bpc explain`. Схемы — [schemas/README.md](schemas/README.md).

## 1. Инварианты ядра

- Проверки не печатают: frontend/IR возвращают
  `Result<T, Vec<Diagnostic>>`; печать — только в CLI.
- Сортировка детерминирована:
  `sort_key(d) = (file(d) ?? "", span(d).start ?? 0, id(d))`.
- Спаны — байтовые `ByteSpan { start, end }`; строк и колонок в JSON нет
  (`LineIndex` вычисляет их только при необходимости).
- `Diagnostic::validate`:
  ```text
  stage ≠ internal ⇒ span ≠ none
  severity = error ⇒ help ≠ none ∨ fixes ≠ ∅
  stage = internal ⇒ trace_id ≠ none ∧ fixes = ∅
  ```
- Каскадные ошибки не выдаются: проход останавливается на первом ошибочном
  этапе (исключение — парсер/загрузчик импортов, возвращающий несколько
  ошибок разбора).

## 2. Модель `Diagnostic`

| Поле | Тип | JSON | Примечание |
|------|-----|------|------------|
| `id` | строка | строка | `E` + 4 цифры (`E0301`) |
| `severity` | enum | `error`/`warning`/`note`/`help` | |
| `stage` | enum | `lexer`/`parser`/`frontend`/`hir`/`thir`/`bir`/`mir`/`backend`/`linker`/`internal` | |
| `message` | строка | строка | непустая |
| `file` | `Option<String>` | строка или `null` | путь из аргумента/импорта |
| `span` | `Option<ByteSpan>` | `{"start":N,"end":N}` или `null` | байтовые offsets |
| `expected` | `Option<String>` | строка или `null` | |
| `found` | `Option<String>` | строка или `null` | |
| `help` | `Option<String>` | строка или `null` | |
| `fixes` | `Vec<Fix>` | массив | может быть пустым |
| `related` | `Vec<RelatedInfo>` | массив | `file`, `span`, `message` |
| `docs` | `Vec<String>` | массив строк | |
| `trace_id` | `Option<String>` | строка или `null` | для `internal` |

`Fix = { title, safety ∈ {safe, unsafe}, edits : [Edit] }`,
`Edit = { start, end, replacement }`; `end ≥ start`; правки одного `Fix`
не пересекаются (`Fix::try_new`).

`bpc_diagnostics::to_json_line` сериализует все 13 полей, без `schema` и
`fingerprint`:

```json
{"id":"E0403","severity":"error","stage":"strict","message":"duplicate match arm pattern","file":"main.bplus","span":{"start":67,"end":81},"expected":null,"found":null,"help":"remove the arm that repeats an earlier pattern","fixes":[{"title":"remove duplicate match arm","safety":"safe","edits":[{"start":67,"end":81,"replacement":""}]}],"related":[],"docs":[],"trace_id":null}
```

## 3. Рендеры

### CLI (`bpc ...`), `stderr`

```text
main.bplus:67:81: error[E0403]: duplicate match arm pattern
  help: remove the arm that repeats an earlier pattern
  fix [safe]: remove duplicate match arm
```

- первая строка: `{file}:{start}:{end}: {severity}[{id}]: {message}`;
- нет файла → `<unknown>: `; нет спана → `{file}: `;
- далее опционально `  help: ...` и по строке `  fix [{safety}]: {title}`;
- `expected`, `found`, `related` и тела правок CLI не печатает;
- ошибки использования/IO/рантайма: `error: {message}` (usage — со
  справкой).

### Библиотечный human (`bpc-diagnostics::render_human`)

```text
main.bplus:67-81: error: E0403: duplicate match arm pattern
  expected: ...
  found: ...
  help: ...
  fix [safe]: ...
  note other.bplus:10-12: ...
```

Диапазон через дефис, `severity: id`, печатаются все поля. Форматы CLI и
библиотеки не смешиваются.

### JSON Lines

`render_json_lines(&[Diagnostic])` сортирует и печатает по одной
диагностике на строку.

## 4. Каталог `bpc explain`

```powershell
bpc explain E0403
bpc explain 403
bpc explain e0403 --format=json
bpc explain E0403 --format=agent
```

- Код: `E0403`, `e0403` или `403` (`403` → `E0403`). `E0000` — заглушка в
  сообщении об ошибке, не активный код. Неизвестный код — ошибка
  использования (код 1).
- `--format=human` (по умолчанию): `ID: title`, затем `stage`, `message`,
  `help`, `example`.
- `--format=json` и `--format=agent` дают одинаковый JSON `bpc.explain/1`:

```json
{"schema":"bpc.explain/1","id":"E0403","title":"duplicate match arm","stage":"strict","message":"duplicate match arm pattern","help":"...","example":"...","docs":"AGENTS/ERROR_CODES.md#E0403"}
```

- `stage` каталога (`parse`, `sema`, `type`, `layout`, `strict`, `frontend`,
  `hir`, `bir`, `mir`) не совпадает с `Diagnostic::Stage`.
- Активных кодов 119; `explain_tests.rs` требует точного равенства
  `ACTIVE_CODES` и каталога. Не выдаются: `E0003`, `E0004`, `E0103`,
  `E0105`, `E0106`, `E0108`, `E0142`, `E0203`–`E0209`, `E0211`,
  `E0901`–`E0904`.

## 5. Машинный журнал `BPC_DIAG_LOG`

При `BPC_DIAG_LOG=<path>` каждый вызов `bpc`, завершившийся `Err`,
дописывает JSONL-строки:

```json
{"ts":1766000000.123456789,"event":"diagnostic","kind":"diagnostics","args":["check","bad.bplus"],"diagnostic":{...}}
{"ts":1766000000.123456789,"event":"diagnostic","kind":"io","args":["check","missing.bplus"],"message":"cannot read `missing.bplus`: ..."}
```

- `ts` — секунды Unix с долями (число);
- `event` всегда `"diagnostic"`;
- `kind`: `diagnostics` (по строке на диагностику, поле `diagnostic`),
  `usage`, `io`, `runtime` (одна строка с `message`);
- `args` — аргументы CLI без имени программы;
- поля кода возврата нет; журнал не меняет код возврата;
- при `Ok`-выходе запись не производится, включая `bpc run` с ненулевым
  кодом дочерней программы;
- ошибки открытия/записи журнала игнорируются; пустой путь или отсутствие
  переменной отключают журнал.

Другого способа получить JSON диагностик из CLI нет: `--format=json` у
`check`/`strict`/`run` отсутствует.

## 6. Команды проверки и правок

- `bpc check <file>`: parser + imports → resolver → typecheck → strict →
  HIR → BIR → MIR → optimize → MIR verify; при успехе `ok`, код 0; код не
  генерируется, BIR-верификатор не вызывается.
- `bpc strict <file>`: до strict включительно; при успехе `ok`.
- `bpc fix <file>`: только `safe`-правки frontend-диагностик, до 8 раундов;
  без `-w` печатает исходник, с `-w` перезаписывает при изменении; ошибки
  бэкенда не исправляет.
- `bpc fmt <file> [-w]`: форматирование после проверки синтаксиса.
- `bpc run <file> [--target ...] [-o out] [--backend native|llvm] [--release]`.

## 7. Чего нет в CLI

Не реализованы и не описываются как рабочие: `--format=json|agent` у
проверок, `--max-errors`, baseline-файлы и `--baseline`/`--save-baseline`,
`--dry-run`, `--include-suggested`, отчёты `bpc.meta/1`, `bpc.summary/1`,
`bpc.fix/1`, `bpc.baseline/1`, `safety: "suggested"`. Схемы в
`AGENTS/schemas/` описывают только `diagnostic.schema.json`,
`explain.schema.json`, `diag_log.schema.json`.

## 8. Практика для агента

1. Прочитать `bpc explain <код>` или `AGENTS/ERROR_CODES.md#<код>`.
2. Для машинного разбора — запуск с временным `BPC_DIAG_LOG` и разбор
   JSONL; помнить, что `kind` может быть `usage`/`io`/`runtime`.
3. Исправлять причину; после правки — `bpc strict`, `bpc check`, затем
   `cargo test --workspace` и E2E.
