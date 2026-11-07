# Каталог кодов ошибок B+

Код ошибки — это стабильный контракт. Он не меняет смысл между версиями и не
переиспользуется. Каждый код имеет описание, стадию, пример и правило
исправления.

## Диапазоны

| Диапазон | Стадия | Владелец |
|----------|--------|----------|
| `E0xxx` | `lex`, `parse` | frontend |
| `E1xxx` | `sema` | frontend |
| `E2xxx` | `type` | Rust strictness |
| `E3xxx` | `borrow` | Rust strictness |
| `E4xxx` | `lower` | middle |
| `E5xxx` | `codegen` | backend |
| `E6xxx` | `link` | linkers |
| `E7xxx` | `io` | driver |
| `E9xxx` | `internal` | компилятор |

## Лексика и парсинг

### E0001 — unexpected token

- **Стадия:** `parse`
- **Сообщение:** `expected {expected}, found {found}`
- **Поля:** `expected`, `found`, `span`
- **Исправление:** вставить/убрать токен по `help`
- **Пример:**

```b+
fn main( {
}
```

```
error[E0001]: expected ')', found '{'
```

### E0002 — unterminated string

- **Стадия:** `lex`
- **Сообщение:** `unterminated string literal`
- **Спан:** от открывающей кавычки до конца строки
- **Исправление:** закрыть кавычку

### E0003 — invalid number literal

- **Стадия:** `lex`
- **Сообщение:** `invalid number literal '{text}'`
- **Исправление:** убрать лишние символы

### E0004 — invalid escape sequence

- **Стадия:** `lex`
- **Сообщение:** `unknown escape sequence '\{ch}'`
- **Исправление:** заменить на допустимую последовательность

## Имена и sema

### E0101 — unknown name

- **Стадия:** `sema`
- **Сообщение:** `cannot find '{name}' in this scope`
- **Поля:** `expected` (похожее имя), `found`
- **Исправление:** `did you mean '{candidate}'?`
- **Фикс:** заменить имя на ближайшее по расстоянию

### E0102 — duplicate declaration

- **Стадия:** `sema`
- **Сообщение:** `'{name}' is already declared`
- **Related:** место первого объявления
- **Исправление:** переименовать или удалить

### E0103 — unknown builtin

- **Стадия:** `sema`
- **Сообщение:** `'{name}' is not a builtin function`
- **Исправление:** список доступных встроенных функций в `help`

### E0104 — unresolved import

- **Стадия:** `sema`
- **Сообщение:** `cannot resolve import '{path}'`
- **Исправление:** проверить путь относительно корня проекта

## Типы

### E0201 — type mismatch

- **Стадия:** `type`
- **Сообщение:** `expected {expected}, found {found}`
- **Поля:** `expected`, `found`
- **Исправление:** явное преобразование или замена значения
- **Пример:**

```b+
let x: i64 = "text"
```

### E0202 — unknown field

- **Стадия:** `type`
- **Сообщение:** `no field '{name}' on type '{type}'`
- **Исправление:** ближайшее поле в `expected`

### E0203 — missing return

- **Стадия:** `type`
- **Сообщение:** `function '{name}' must return '{type}' on all paths`
- **Related:** путь без `return`
- **Исправление:** добавить `return` или изменить тип

### E0204 — not callable

- **Стадия:** `type`
- **Сообщение:** `'{type}' is not callable`
- **Исправление:** убрать вызов или вызвать функцию

### E0205 — condition is not bool

- **Стадия:** `type`
- **Сообщение:** `condition must be bool, found '{type}'`
- **Исправление:** `!= 0`, `is not nil`, `not`

### E0206 — missing match arm

- **Стадия:** `type`
- **Сообщение:** `non-exhaustive match: missing '{variant}'`
- **Исправление:** добавить вариант или `_`

### E0207 — implicit conversion

- **Стадия:** `type`
- **Сообщение:** `cannot convert '{from}' to '{to}' implicitly`
- **Исправление:** явное `as`/конструктор

## Владение

### E0301 — use after move

- **Стадия:** `borrow`
- **Сообщение:** `'{name}' was moved and cannot be used`
- **Related:** место перемещения
- **Исправление:** клонировать или передать по ссылке

### E0302 — mutable borrow conflict

- **Стадия:** `borrow`
- **Сообщение:** `cannot borrow '{name}' mutably while it is borrowed`
- **Related:** существующее заимствование
- **Исправление:** сократить область заимствования

### E0303 — move out of borrowed value

- **Стадия:** `borrow`
- **Сообщение:** `cannot move out of borrowed value`
- **Исправление:** клонировать или взять по ссылке

### E0304 — missing borrow

- **Стадия:** `borrow`
- **Сообщение:** `expected reference '{expected}', found '{found}'`
- **Исправление:** добавить `&`

### E0305 — reference outlives owner

- **Стадия:** `borrow`
- **Сообщение:** `reference to '{name}' outlives its owner`
- **Исправление:** сократить время жизни или передать владение

## Понижение

### E0401 — lowering failed

- **Стадия:** `lower`
- **Сообщение:** `cannot lower {what}: {reason}`
- **Исправление:** зависит от причины; обычно упростить конструкцию

### E0402 — unsupported construct

- **Стадия:** `lower`
- **Сообщение:** `'{construct}' is not supported yet`
- **Исправление:** обходной путь в `help`

## Кодоген

### E0501 — codegen failure

- **Стадия:** `codegen`
- **Сообщение:** `cannot generate code for {what}`
- **Исправление:** сообщить о баге, если конструкция валидна

### E0502 — register allocation failure

- **Стадия:** `codegen`
- **Сообщение:** `register allocation failed: {reason}`
- **Исправление:** упростить функцию или сообщить о баге

## Линковка

### E0601 — unresolved symbol

- **Стадия:** `link`
- **Сообщение:** `undefined symbol '{name}'`
- **Исправление:** объявить функцию или добавить встроенную

### E0602 — missing entry

- **Стадия:** `link`
- **Сообщение:** `entry point '{name}' not found`
- **Исправление:** проверить рантайм и имя точки входа

### E0603 — unsupported relocation

- **Стадия:** `link`
- **Сообщение:** `unsupported relocation {type} for '{symbol}'`
- **Исправление:** добавить поддержку в линкер

### E0604 — truncated object

- **Стадия:** `link`
- **Сообщение:** `{format} object is truncated`
- **Исправление:** пересобрать объект

## Ввод-вывод

### E0701 — file not found

- **Стадия:** `io`
- **Сообщение:** `cannot read '{path}'`
- **Исправление:** проверить путь

### E0702 — permission denied

- **Стадия:** `io`
- **Сообщение:** `permission denied: '{path}'`
- **Исправление:** проверить права

## Внутренние

### E0901 — internal invariant violated

- **Стадия:** `internal`
- **Сообщение:** `internal error: {what}`
- **Поля:** `trace_id`
- **Фиксы:** запрещены
- **Действие агента:** остановиться и сообщить о баге

### E0902 — undefined vreg

- **Стадия:** `internal`
- **Сообщение:** `undefined virtual register in function '{name}'`
- **Причина:** чаще всего неизвестный тип возврата
- **Действие:** проверить pre-pass `func_return_types`

### E0903 — verifier failure

- **Стадия:** `internal`
- **Сообщение:** `verifier failed at {stage}: {detail}`
- **Действие:** не отключать проверку, найти источник

### E0904 — linker invariant

- **Стадия:** `internal`
- **Сообщение:** `linker invariant violated: {detail}`
- **Действие:** проверить индексы символов, addend, терминаторы

## Правила добавления кода

1. Код занимает свободный номер в диапазоне стадии.
2. Описание содержит: сообщение, поля, пример, исправление.
3. Код не переиспользуется.
4. Для кода есть пример в `AGENTS/schemas/examples/`.
5. Для кода есть тест: срабатывание, спан, отсутствие каскада.
6. `docs` в диагностике указывает на этот файл и якорь `#E....`.

## Дополнение: реализованные строгие проверки

| Код | Стадия | Сообщение | Исправление |
|-----|--------|-----------|-------------|
| `E0105` | `sema` | `unused variable '{name}'` | использовать или удалить |
| `E0203` | `type` | `function '{name}' must return '{type}' on all paths` | добавить `return` |
| `E0205` | `type` | `condition must be bool, found '{type}'` | сравнить явно |
| `E0207` | `type` | `cannot convert '{from}' to '{to}' implicitly` | явное преобразование |
| `E0208` | `type` | `literal '{value}' does not fit in '{type}'` | другой литерал или тип |
| `E0306` | `borrow` | `cannot assign to immutable '{name}'` | `let mut`, фикс `safe` |
| `E0309` | `type` | `division or modulo by zero` | защитить делитель |
| `E0311` | `borrow` | `self-assignment to '{name}' has no effect` | убрать или изменить |

В строгом режиме `E0105` имеет серьёзность `error`, а не `warning`:
неиспользуемая переменная считается ошибкой, потому что код пишут агенты,
а не люди.
