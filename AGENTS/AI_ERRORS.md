# Диагностика как API для ИИ-агентов

Компилятор возвращает структурированные диагностики, а не только текст.
Человеческий вывод — один из рендеров; источник правды — данные
`bpc_diagnostics::Diagnostic` и каталог `bpc explain`.

## 1. Правила ядра

- Проверки не печатают ошибки. Frontend/IR возвращают
  `Result<T, Vec<Diagnostic>>` (или ошибку с `into_diagnostics()`); печать
  выполняет только CLI.
- Диагностика детерминирована: сортировка по
  `(file.unwrap_or(""), span.start.unwrap_or(0), id)`.
- Спаны — **байтовые** смещения `ByteSpan { start, end }`; строк и колонок в
  JSON нет (`bpc-source::LineIndex` умеет считать их внутри).
- `Diagnostic::validate`:
  - не-`internal` диагностика обязана иметь `span`;
  - `error` обязан иметь `help` или хотя бы один `fix`;
  - `internal` обязан иметь `trace_id` и не должен нести `fixes`.
- Каскадные ошибки не выдаются: проход останавливается на первом ошибочном
  этапе (парсер/загрузка импортов может вернуть несколько ошибок разбора).

## 2. Модель `Diagnostic`

| Поле | Тип | JSON | Примечание |
|------|-----|------|------------|
| `id` | строка | строка | `E` + 4 цифры, например `E0301` |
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

`Fix`: `{"title": "...", "safety": "safe"|"unsafe", "edits": [{"start": N,
"end": N, "replacement": "..."}]}`. Правки внутри одного `Fix` не должны
пересекаться (`Fix::try_new`), диапазон `end >= start`.

JSON-строка диагностики (`bpc_diagnostics::to_json_line`) содержит **все**
перечисленные поля, без `schema` и `fingerprint`. Пример (иллюстративный):

```json
{"id":"E0403","severity":"error","stage":"strict","message":"duplicate match arm pattern","file":"main.bplus","span":{"start":67,"end":81},"expected":null,"found":null,"help":"remove the arm that repeats an earlier pattern","fixes":[{"title":"remove duplicate match arm","safety":"safe","edits":[{"start":67,"end":81,"replacement":""}]}],"related":[],"docs":[],"trace_id":null}
```

## 3. Рендеры

### CLI (`bpc ...`)

Диагностики печатаются в `stderr` (`crates/bpc-cli/src/render.rs`):

```text
main.bplus:67:81: error[E0403]: duplicate match arm pattern
  help: remove the arm that repeats an earlier pattern
  fix [safe]: remove duplicate match arm
```

- первая строка: `{file}:{start}:{end}: {severity}[{id}]: {message}`;
- нет файла → `<unknown>: `; нет спана → `{file}: `;
- затем опционально `  help: ...` и по строке `  fix [{safety}]: {title}` на
  каждый fix;
- `expected`, `found`, `related` и тела правок в CLI **не печатаются**.
- Ошибки использования/IO/рантайма печатаются как `error: {message}` (для
  usage — с текстом справки).

### Библиотечный human (`bpc-diagnostics::render_human`)

Используется тестами/инструментами, не CLI:

```text
main.bplus:67-81: error: E0403: duplicate match arm pattern
  expected: ...
  found: ...
  help: ...
  fix [safe]: ...
  note other.bplus:10-12: ...
```

Здесь диапазон через дефис, `severity: id`, печатаются все поля.

### JSON Lines

`bpc-diagnostics::render_json_lines(&[Diagnostic])` сортирует и печатает по
одной JSON-диагностике на строку.

## 4. Каталог `bpc explain`

```powershell
bpc explain E0403
bpc explain 403
bpc explain e0403 --format=json
bpc explain E0403 --format=agent
```

- Код можно писать как `E0403`, `e0403` или `403`. `E0000` — заглушка в
  сообщении об ошибке, не активный код.
- `--format=human` (по умолчанию) печатает:
  `ID: title`, затем `stage`, `message`, `help`, `example`.
- `--format=json` и `--format=agent` дают **одинаковый** JSON вида
  `bpc.explain/1`:

```json
{"schema":"bpc.explain/1","id":"E0403","title":"duplicate match arm","stage":"strict","message":"duplicate match arm pattern","help":"...","example":"...","docs":"AGENTS/ERROR_CODES.md#E0403"}
```

- Поле `stage` в каталоге — отдельная классификация (`parse`, `sema`, `type`,
  `layout`, `strict`, `frontend`, `hir`, `bir`, `mir`); она не обязана
  совпадать с `Diagnostic::Stage`.
- Каталог содержит 117 активных кодов; `crates/bpc-cli/src/explain_tests.rs`
  требует точного равенства `ACTIVE_CODES` и каталога. Устаревшие коды
  Zig-эпохи (`E0003`, `E0004`, `E0103`, `E0105`, `E0106`, `E0108`, `E0142`,
  `E0203`–`E0209`, `E0211`, `E0901`–`E0904`) не выдаются.

## 5. Машинный журнал `BPC_DIAG_LOG`

Если задать переменную окружения `BPC_DIAG_LOG=<путь>`, каждый **неуспешный**
вызов `bpc` (команда вернула `Err`) дописывает в файл JSONL-строки. Формат
конверта:

```json
{"ts":1766000000.123456789,"event":"diagnostic","kind":"diagnostics","args":["check","bad.bplus"],"diagnostic":{...}}
{"ts":1766000000.123456789,"event":"diagnostic","kind":"io","args":["check","missing.bplus"],"message":"cannot read `missing.bplus`: ..."}
```

- `ts` — секунды Unix с nanoseconds (число, не строка);
- `event` всегда `"diagnostic"`;
- `kind`: `diagnostics` (по строке на каждую диагностику, `diagnostic` —
  объект из раздела 2), `usage`, `io`, `runtime` (одна строка с `message`);
- `args` — аргументы CLI без имени программы;
- поля кода возврата нет; журнал не меняет код возврата;
- при `Ok`-выходе (включая `bpc run`, где дочерняя программа вернула
  ненулевой код) запись не производится;
- ошибки открытия/записи файла журнала игнорируются;
- путь пустой или переменная не задана — журнал отключён.

Это единственный штатный способ получить JSON диагностик из CLI: флага
`--format=json` у `check`/`strict`/`run` нет.

## 6. Проверка и исправления

- `bpc check <file>`: parser + imports → resolver → typecheck → strict → HIR →
  BIR → MIR → optimize → MIR verify; при успехе `ok` и код 0. Не генерирует
  код; BIR verifier не вызывает.
- `bpc strict <file>`: до strict включительно; при успехе `ok`.
- `bpc fix <file>`: применяет только `safe`-правки из frontend-диагностик,
  до 8 раундов; без `-w` печатает исходник, с `-w` перезаписывает (только если
  изменился). `bpc fix` не исправляет ошибки бэкенда.
- `bpc fmt <file> [-w]`: форматирование после проверки синтаксиса.
- `bpc run <file> [--target ...] [-o out] [--backend native|llvm] [--release]`.

## 7. Чего нет в текущем CLI

Не реализованы и не описаны как рабочие: `--format=json|agent` у проверок,
`--max-errors`, baseline-файлы и `--baseline`/`--save-baseline`, `--dry-run`,
`--include-suggested`, отчёты `bpc.meta/1`/`bpc.summary/1`/`bpc.fix/1`/
`bpc.baseline/1`, `safety: "suggested"`. Схемы в `AGENTS/schemas/` описывают
только реальные контракты: `diagnostic.schema.json`, `explain.schema.json`,
`diag_log.schema.json`.

## 8. Практика для агента

1. Прочитайте `bpc explain <код>` (или `AGENTS/ERROR_CODES.md#<код>`) — там
   причина, подсказка и пример.
2. Для машинного разбора запустите команду с временным `BPC_DIAG_LOG` и
   разберите JSONL; помните, что `kind` может быть `usage`/`io`/`runtime`.
3. Исправляйте причину, а не подавляйте линты; после правки прогоните
   `bpc strict`/`bpc check`, затем тесты и E2E.
