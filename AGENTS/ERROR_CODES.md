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

### E0105 — unused variable

- **Стадия:** `sema`
- **Сообщение:** `unused variable '{name}'`
- **Серьёзность:** `error` (в строгом режиме)
- **Исправление:** использовать переменную или удалить объявление
- **Пример:**

```b+
fn main() {
    let unused = 1
}
```

### E0106 — use before declaration

- **Стадия:** `sema`
- **Сообщение:** `'{name}' is used before its declaration`
- **Исправление:** перенести объявление выше первого использования
- **Пример:**

```b+
fn main() {
    print(x)
    let x = 1
}
```

### E0107 — duplicate function

- **Стадия:** `sema`
- **Сообщение:** `function '{name}' is already declared`
- **Related:** спан первого объявления
- **Исправление:** удалить дубликат или переименовать одну из функций
- **Пример:**

```b+
fn f() { return 0 }
fn f() { return 1 }
```

### E0108 — unreachable code

- **Стадия:** `sema`
- **Сообщение:** `unreachable code after '{keyword}'`
- **Исправление:** удалить недостижимый оператор или изменить поток управления
- **Пример:**

```b+
fn f() -> i64 {
    return 0
    print(1)
}
```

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

### E0208 — literal out of range

- **Стадия:** `type`
- **Сообщение:** `literal '{value}' does not fit in '{type}'`
- **Исправление:** выбрать более широкий тип или меньший литерал
- **Пример:**

```b+
let x: i8 = 300
```

### E0209 — wrong argument count

- **Стадия:** `type`
- **Сообщение:** `function '{name}' expects {expected} argument(s), found {found}`
- **Поля:** `expected`, `found`
- **Исправление:** передать ровно столько аргументов, сколько объявлено
- **Пример:**

```b+
fn f(a: i64) { }
f(1, 2)
```

### E0211 — use of uninitialized variable

- **Стадия:** `sema`
- **Сообщение:** `variable '{name}' is used before being initialized`
- **Исправление:** присвоить значение до первого чтения
- **Пример:**

```b+
fn main() {
    var x: i64
    print(x)
}
```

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

### E0306 — assign to immutable

- **Стадия:** `borrow`
- **Сообщение:** `cannot assign to immutable '{name}'`
- **Исправление:** объявить `let mut` или убрать присваивание
- **Фикс:** `safe` — вставить `mut ` перед именем в объявлении
- **Пример:**

```b+
fn main() {
    let x = 1
    x = 2
}
```

### E0309 — division by zero

- **Стадия:** `type`
- **Сообщение:** `division or modulo by zero`
- **Исправление:** защитить делитель или использовать ненулевое значение

### E0311 — self-assignment

- **Стадия:** `borrow`
- **Сообщение:** `self-assignment to '{name}' has no effect`
- **Исправление:** убрать присваивание или изменить правую часть

### E0312 — unused mut

- **Стадия:** `sema`
- **Сообщение:** `binding '{name}' is declared mutable but never reassigned`
- **Исправление:** убрать `mut` или переприсвоить переменную
- **Фикс:** `safe` — удалить `mut `
- **Пример:**

```b+
fn main() {
    let mut x = 1
    print(x)
}
```

## Раскладка и endian

### E0320 — invalid layout attribute

- **Стадия:** `layout`
- **Сообщение:** `unknown layout attribute`, `duplicate layout attribute` или `invalid layout attribute argument`
- **Исправление:** использовать только `#[repr(C)]`, `#[packed]` и `#[align(N)]` с корректным аргументом
- **Пример:**

```b+
#[repr(Rust)]
struct S {
    x: i64
}
```

### E0321 — invalid alignment

- **Стадия:** `layout`
- **Сообщение:** `invalid alignment {value}` или `#[align({value})] lowers natural alignment {base}`
- **Исправление:** использовать степень двойки в `1..=4096`, не понижать естественное выравнивание и не сочетать `#[align]` с `#[packed]`
- **Пример:**

```b+
#[repr(C)]
#[align(2)]
struct S {
    x: u64
}
```

### E0322 — layout overflow or recursion

- **Стадия:** `layout`
- **Сообщение:** `struct layout size overflows 64-bit size` или `recursive struct layout is not supported`
- **Исправление:** уменьшить размер полей или разорвать рекурсию ссылкой
- **Пример:**

```b+
#[repr(C)]
struct Huge {
    data: [18446744073709551615]u8
}
```

### E0324 — implicit endian conversion

- **Стадия:** `type`
- **Сообщение:** `cannot implicitly convert between big-endian and native integers`
- **Исправление:** выполнить явный каст `x as be_u32` или `x as u32`
- **Пример:**

```b+
fn f(x: be_u32) -> u32 {
    return x
}
```

### E0325 — packed struct in GPU resource

- **Стадия:** `layout`
- **Сообщение:** `packed struct \`{name}\` cannot be used in a GPU resource`
- **Исправление:** убрать `#[packed]` и использовать `#[repr(C)]` с естественным GPU-выравниванием
- **Пример:**

```b+
#[packed]
struct S {
    x: f32
}
pipeline P {
    resource r {
        type = structured
        element = S
    }
}
```

### E0326 — big-endian field in GPU resource

- **Стадия:** `layout`
- **Сообщение:** `big-endian type \`{type}\` is not allowed in a GPU resource`
- **Исправление:** использовать little-endian тип и явно конвертировать в compute pass
- **Пример:**

```b+
#[repr(C)]
struct S {
    x: be_u32
}
```

### E0327 — invalid GPU layout

- **Стадия:** `layout`
- **Сообщение:** размер/выравнивание GPU-структуры не совпадает с HLSL, элемент не кратен 16 байтам или неверно объявлен `element`
- **Исправление:** использовать `#[repr(C)]` без `#[align]`, поля с естественным выравниванием и дополнить элемент до кратности 16 байтам
- **Пример:**

```b+
#[repr(C)]
struct S {
    x: f32
}
pipeline P {
    resource r {
        type = structured
        element = S
    }
}
```

### E0328 — constant array index out of bounds

- **Стадия:** `type`
- **Сообщение:** `array index {value} is out of bounds for length {length}`
- **Исправление:** использовать индекс в диапазоне `0..length`
- **Пример:**

```b+
fn main() {
    let xs = [1, 2]
    let y = xs[2]
}
```

### E0329 — constant division by zero

- **Стадия:** `type`
- **Сообщение:** `constant division by zero in \`/\`` или `constant division by zero in \`%\``
- **Исправление:** делитель равен нулю на этапе компиляции; заменить его ненулевым
- **Пример:**

```b+
fn main() {
    let x = 10 / 0
}
```

### E0330 — duplicate struct field initializer

- **Стадия:** `type`
- **Сообщение:** `field \`{name}\` is specified more than once`
- **Исправление:** удалить повторный инициализатор поля
- **Пример:**

```b+
struct P {
    x: i64
}

fn main() {
    let p = P { x: 1, x: 2 }
}
```

### E0331 — constant expression overflow

- **Стадия:** `type`
- **Сообщение:** `constant expression overflows \`{type}\``
- **Исправление:** использовать более широкий целочисленный тип или явный каст
- **Пример:**

```b+
fn main() {
    let x: i8 = 100 + 100
}
```

### E0332 — constant shift amount out of range

- **Стадия:** `type`
- **Сообщение:** `shift amount {value} is out of range for \`{type}\``
- **Исправление:** использовать сдвиг в диапазоне `0..bits`
- **Пример:**

```b+
fn main() {
    let x = 1 << 64
}
```

## Понижение

### E0401 — lowering failed

- **Стадия:** `lower`
- **Сообщение:** `cannot lower {what}: {reason}`
- **Исправление:** зависит от причины; обычно упростить конструкцию

### E0402 — unsupported construct

- **Стадия:** `lower`
- **Сообщение:** `'{construct}' is not supported yet`
- **Исправление:** обходной путь в `help`

### E0403 — break or continue outside loop

- **Стадия:** `sema`
- **Сообщение:** `'{keyword}' outside of a loop`
- **Исправление:** перенести внутрь `while` или `for`
- **Пример:**

```b+
fn main() {
    break
}
```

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
| `E0101` | `sema` | `cannot find '{name}' in this scope` | объявить имя или исправить написание |
| `E0103` | `sema` | `unknown function '{name}'` | объявить, импортировать или исправить имя |
| `E0105` | `sema` | `unused variable '{name}'` | использовать или удалить |
| `E0106` | `sema` | `'{name}' is used before its declaration` | перенести объявление выше |
| `E0107` | `sema` | `function '{name}' is already declared` | удалить дубликат |
| `E0108` | `sema` | `unreachable code after '{keyword}'` | удалить или изменить поток |
| `E0203` | `type` | `function '{name}' must return '{type}' on all paths` | добавить `return` |
| `E0205` | `type` | `condition must be bool, found '{type}'` | сравнить явно |
| `E0207` | `type` | `cannot convert '{from}' to '{to}' implicitly` | явное преобразование |
| `E0208` | `type` | `literal '{value}' does not fit in '{type}'` | другой литерал или тип |
| `E0209` | `type` | `function '{name}' expects {expected} argument(s), found {found}` | передать верное число аргументов |
| `E0211` | `sema` | `variable '{name}' is used before being initialized` | инициализировать до чтения |
| `E0306` | `borrow` | `cannot assign to immutable '{name}'` | `let mut`, фикс `safe` |
| `E0309` | `type` | `division or modulo by zero` | защитить делитель |
| `E0311` | `borrow` | `self-assignment to '{name}' has no effect` | убрать или изменить |
| `E0312` | `sema` | `binding '{name}' is declared mutable but never reassigned` | убрать `mut`, фикс `safe` |
| `E0403` | `sema` | `'{keyword}' outside of a loop` | перенести внутрь цикла |

В строгом режиме `E0105` имеет серьёзность `error`, а не `warning`:
неиспользуемая переменная считается ошибкой, потому что код пишут агенты,
а не люди.
