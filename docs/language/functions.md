# Функции

## 1. Объявление и вызов

```text
fn_decl ::= ("async" | "comptime" | "pure" | "total")* "fn" ident ("<" params ">")?
            "(" (param ("," param)*)? ")" ("->" type)? block
param   ::= ident ":" type
call    ::= ident ("::" "<" type_args ">")? "(" args ")"
```

```bplus
fn add(a: i64, b: i64) -> i64 {
    return a + b
}

fn main() {
    print_i64(add(3, 4))
}
```

- `return expr` завершает функцию и возвращает значение;
- у функции с объявленным типом результата каждый путь обязан завершаться
  `return` (`E0406`); несовпадение типа — `E0307`;
- неявный возврат последнего выражения не поддерживается;
- тип результата можно опустить только для функции без результата (`void`);
- число аргументов проверяется (`E0305`), типы — `E0306`, вызываемость —
  `E0304`.

## 2. Рекурсия и завершаемость

```bplus
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
```

Рекурсия без доказательства завершаемости отклоняется (`E0425`). Два
способа допуска:

- `#[total]` с мерой `decreases(...)` (в том числе автоматически выведенной
  для счётных циклов; для рекурсивных функций `#[total]` мера задаётся
  явно);
- явный предел глубины `#[depth(N)]`, `1 ≤ N ≤ 4096`, например
  `#[depth(64)] fn walk(n: i64) -> i64`.

Отсутствующий или некорректный аргумент `#[depth]` — `E0425`. `loop`/
`while true` без достижимого `break` также отклоняются `E0425`.

## 3. Встроенные функции

| Функция | Семантика |
|---------|-----------|
| `print("...")` | печать строки |
| `print_i64(x)` | печать целого |
| `print_bool(x)` | печать `true`/`false` |
| `len(x)` | длина массива (`N`) или среза (поле длины); иначе `E0306` |
| `strlen(s)` | длина строки без завершающего нуля |
| `strcmp(a, b)` | лексикографическое сравнение: `-1`, `0`, `1` |
| `abs_i64(x)` | модуль целого |
| `min_i64(a, b)`, `max_i64(a, b)` | минимум/максимум двух целых |
| `read_i64()` | строка из stdin → целое: знак и цифры до первого нецифрового символа; `0` при EOF/ошибке |
| `file_open(path, mode)` | `mode`: 0 — чтение, 1 — запись (создать/усечь), 2 — дозапись; `fd` или `-1` |
| `file_read(fd, buf, len)` | прочитать до `len` байт; число байт или `-1` |
| `file_write(fd, buf, len)` | записать `len` байт; число байт или `-1` |
| `file_close(fd)` | закрыть дескриптор (`0` или `-1`) |
| `file_size(path)` | размер в байтах или `-1` |
| `file_exists(path)` | `bool` |
| `file_remove(path)` | удалить файл (`0` или `-1`) |
| `read_file(path)` | файл целиком в строку (пустая строка при ошибке) |
| `write_file(path, text)` | перезаписать файл; число байт или `-1` |
| `append_file(path, text)` | дописать строку; число байт или `-1` |
| `mem_alloc(size)` | выделить `size` байт в куче рантайма; адрес или `0` |
| `mem_free(ptr)` | освободить блок (в bump-аллокаторе no-op, всегда `0`) |
| `mem_copy(dst, src, len)` | копировать `len` байт; число байт или `-1` |
| `mem_set(dst, value, len)` | заполнить `len` байт значением; число байт или `-1` |
| `mem_read_u8(addr, offset)`, `mem_write_u8(addr, offset, value)` | байт по `addr + offset`; запись возвращает `0` или `-1` |
| `mem_read_i64(addr, offset)` | `i64` little-endian по `addr + offset` |
| `mem_write_i64(addr, offset, value)` | записать `i64`; `0` или `-1` |
| `str_concat(a, b)` | новая строка в куче рантайма |
| `i64_to_string(x)` | десятичная строка в куче рантайма |

Строки — последовательности байт с завершающим нулём. Пустая строка — `""`;
многострочные начинаются с `"""`.

Файловый ввод-вывод работает с NUL-терминированными путями и буферами
(например, `&mut buf[0]`). Низкоуровневые `file_open`/`file_read`/
`file_write`/`file_close` подходят для бинарных данных; `read_file`/
`write_file`/`append_file` — для текста. `read_file` выделяет результат во
внутренней куче. Пример: `examples/file_io.bplus`.

`mem_*` работают с сырыми адресами кучи (bump-аллокатор): `mem_alloc`
выдаёт блок, `mem_free` оставлен для совместимости и память не освобождает;
отрицательные смещения и длины возвращают `-1`. `str_concat` и
`i64_to_string` выделяют результат в той же куче. Пример:
`examples/memory_strings.bplus`.

Сетевые встроенные функции (`net_tcp_listen`, `net_tcp_accept`,
`net_tcp_connect`, `net_send`, `net_recv`, `net_close`, `net_udp_bind`,
`net_local_port`, `net_udp_send_to`, `net_udp_recv_from`,
`net_set_nonblocking`) принимают и возвращают `i64`; таймауты, статусы и
обязательства проверяются `bpc-strict` (`E0418`, `E0419`, `E0422`).

## 4. `extern fn`, потоки, атомики, сеть

```bplus
extern fn print_i64(x: i64);
extern fn read_i64() i64;
extern fn bplus_malloc(size: i64) i64;
extern fn bplus_free(ptr: i64);
extern fn bplus_exit(code: i64);
```

`extern fn` описывает функцию, реализованную рантаймом или библиотекой.
Динамический вызов C-функций (`dll_open`, `dll_sym`, `c_call`) запрещён в
B-Plus коде: любое обращение отклоняется строгим чекером с `E0450`.
Взаимодействие с ОС и железом — только через проверенные системные вызовы и
встроенные драйверы (сеть, файлы, `io_uring`, METAL).

Потоки (Windows x64 и Linux x64): `thread_spawn(func, arg)` запускает
`fn(arg: i64) -> i64` в отдельном потоке и возвращает хэндл (или `0` при
ошибке); `thread_join(handle)` ждёт завершения и возвращает результат.
Windows — `CreateThread`, Linux — `clone`/`wait4`. Память потока не
разделяется с вызывающим кодом. Строгий чекер требует `thread_join` на
каждом пути (`E0420`), запрещает запись в общие глобалы из worker (`E0415`)
и передачу не-`Send`/`Sync` или секретных значений (`E0436`). Пример:
`examples/threads.bplus`.

Атомики: `func_addr(fn)` возвращает адрес функции B-Plus внутри процесса
(передача адреса в C заблокирована `E0450`);
`atomic_load(addr)`, `atomic_store(addr, value)`, `atomic_add(addr, value)`
(возвращает старое значение), `atomic_cas(addr, expected, desired)`
(возвращает старое значение), `atomic_fence()` работают с `i64`-ячейкой по
адресу на Windows и Linux x64 (`lock`/`mfence`). Пример:
`examples/atomics.bplus`.

Сеть и hot-path: `#[heap_budget(N)]` ограничивает аллокации функции
(`E0462`), `#[pin_core(N)]` (`0 ≤ N ≤ 63`) закрепляет поток за ядром,
`#[hot_path]` требует `no_alloc`, кадр ≤ 4096 байт и `pin_core(0)` (`E0466`).
Данные из сети недоверенны до `sanitize_string`/`sanitize_i64` или
`taint_slice_checked(buf, offset, len, recv_len)` (`E0460`); секреты нельзя
передавать в сеть (`E0461`) или использовать в ветвях/сравнениях без
`secret_eq_ct`/`mem_eq_secret`/`constant_time_equal` (`E0434`, `E0464`);
`nonce_consume(ptr, len)` расходует буфер `csprng_fill` ровно один раз
(`E0465`). Локальные адреса требуют `NetLocal` (`E0463`). Для поиска и
контрольных сумм — `mem_find_pattern`/`mem_checksum32`, для дедлайнов —
`monotonic_ms`; `raw_net_*`, `af_xdp_*`, `rio_*` требуют `NetRaw` и на
неподдерживаемых платформах возвращают `-1`. Хелперы: `std/net.bplus`,
`std/raw_net.bplus`, `std/packet.bplus`; пример — `examples/net_helpers.bplus`.

## 5. Обобщения, трейты, const generics

Функции и структуры могут иметь параметры типа; применяется мономорфизация:
для каждого набора аргументов создаётся отдельная функция/структура.

```bplus
struct Box<T> {
    value: T
}

fn identity<T>(x: T) -> T {
    return x
}

fn main() {
    print_i64(identity::<i64>(42))
    let boxed: Box<i64> = Box::<i64> { value: 7 }
    print_i64(boxed.value)
}
```

Синтаксис: аннотация `Box<i64>` (без `::`), литерал `Box::<i64> { ... }`,
вызов `identity::<i64>(...)`. Поддерживаются несколько параметров, вложенные
обобщения (`Wrap<Wrap<i64>>`) и `sizeof(T)`. Пример:
`examples/generics.bplus`.

Ограничения типов записываются в параметрах:

```bplus
pure trait Score {
    fn score(x: Self) -> i64;
}

impl Score for i64 {
    fn score(x: i64) -> i64 { return x + 1 }
}

fn apply<T: Score>(x: T) -> i64 {
    return Score.score(x)
}
```

Несколько ограничений — через `+` (`fn f<T: Add + Scale>(...)`). В сигнатурах
методов `Self` обозначает тип реализации. Каждый конкретный аргумент типа
обязан реализовать все ограничения, иначе `E0443`; некорректный trait/impl —
`E0440`. Эффектные обязательства (`pure`/`total`/capability-limited) —
`E0438`, `E0439`. Пример: `examples/trait_bounds.bplus`.

Const-параметры объявляются как `const N: i64` или `const N: u64` и
смешиваются с параметрами типов:

```bplus
struct Buf<const N: i64> {
    data: [N]i64
}

fn count<const N: i64>() -> i64 {
    return N
}

fn main() {
    let b: Buf<3> = Buf::<3> { data: [1, 2, 3] }
    print_i64(count::<5>() + b.data[0])
}
```

Const-параметры допустимы в длинах массивов (`[N]i64`, `[N + 1]i64`,
`[N - 1]i64`) и выражениях. `N + C` / `N - C` вычисляются при мономорфизации
в длинах массивов и границах статических диапазонов. Для const требуется
целочисленный аргумент, для типа — аргумент-тип. Примеры:
`examples/const_generics.bplus`, `examples/stage4_const_arith.bplus`.

## 6. Замыкания

Замыкания `|x: i64| x + 1`, `|| 7` и блочные тела `|x: i64| -> i64 { ... }`
понижаются в обычные стековые функции с типом `fn(T) -> U`. Они не выделяют
память и не захватывают окружение; обращение к внешней локальной переменной
отклоняется resolver'ом. Кадр замыкания подчиняется бюджету стека (`E0426`);
функциональные значения без захвата передаются в `thread_spawn`. Пример:
`examples/closures.bplus`.

Захватывающие замыкания записываются с `move` и копируют захваченные
локальные переменные в момент создания:

```bplus
fn apply(f: fn(i64) -> i64, x: i64) -> i64 {
    return f(x)
}

fn main() {
    var offset: i64 = 10
    let add = move |x: i64| x + offset
    offset = 100
    print_i64(add(5))
    print_i64(apply(add, 7))
}
```

Первый вызов печатает `15`: изменение `offset` после создания не влияет на
снимок. Захваченные переменные становятся дополнительными параметрами
поднятой стековой функции — нет ни аллокации в куче, ни объекта замыкания.
Захватывающее замыкание можно связать через `let`, вызывать напрямую (в том
числе через `let`-псевдоним), вызывать сразу или передать в необобщённую
пользовательскую функцию (она специализируется под захваченные значения).
Выход за пределы функции (возврат, сохранение в агрегате), передача в
обобщённые/builtin-функции и иное использование, кроме прямого вызова или
поддерживаемого аргумента, дают `E0001`. Замыкания без `move` не
захватывают окружение. Пример: `examples/stage7_closures.bplus`.

## 7. Статические диапазоны, символьные границы, `total`

Целочисленные типы могут иметь суффикс `base[lo..hi]` с исключительной
верхней границей: `i64[0..100]` — значения `0..99`. Основы — `i8..i64`,
`u8..u64`; границы знаковые, в десятичной/hex/двоичной/восьмеричной форме.
Граница может ссылаться на const-параметр (включая знак) или `N + C`/`N - C`,
связывая индекс с размером буфера (`i64[0..N - 1]`, `i64[1..N]`). Символьные
границы подставляются при мономорфизации до строгого анализа. В рантайме
диапазон стирается до базового типа; строгий анализатор сохраняет интервалы.

```bplus
struct Buf<const N: i64> {
    data: [N]i64
}

#[total]
fn at<const N: i64>(buf: Buf<N>, idx: i64[0..N]) -> i64 {
    return buf.data[idx]
}

total trait Bounded {
    fn add(x: i64[0..100], y: i64[0..100]) -> i64[0..200];
}

impl Bounded for i64 {
    fn add(x: i64[0..100], y: i64[0..100]) -> i64[0..200] {
        let sum: i64[0..200] = x + y;
        return sum
    }
}
```

Инварианты строгого анализа:

- индекс обязан лежать в `[0, длина)` массива/среза; доказанный индекс
  проносит флаг через HIR/BIR/MIR, и `BoundsCheck` опускается;
- в `#[total]` недоказанный индекс — `E0448`, в обычных функциях — `E0411`;
- обычные `i64` сужаются path-sensitive анализом (`if idx >= 0 && idx < N`,
  `for i in 0..N`);
- в `#[total]` `/` и `%` требуют доказуемо ненулевого делителя (`E0449`); в
  обычных функциях — `E0412`;
- битовые интервалы: `x & mask` при неотрицательной константной маске лежит
  в `[0, mask]`; `x | y`, `x ^ y` — в пределах покрывающей маски; сдвиги
  учитывают диапазон; guard `(x & mask) < K` сужает `x`, если маска покрывает
  все биты его диапазона (`buf[flags & 7]` для `[8]i64`, `if (x & 63) < 8`
  сужает `i64[0..64]` до `0..8`);
- некорректный диапазон — `E0444` (парсер или мономорфизация; `E0001` для
  неизвестного const-параметра);
- значение при инициализации/присваивании/передаче/возврате вне диапазона —
  `E0445`;
- переполнение арифметики в `#[total]`/`total`-трейтах — `E0446`;
- `#[total]`-функция вызывает только `#[total]`-функции — `E0447`;
- совместимость по типу и в рантайме определяется базовым целым типом.

Примеры: `examples/static_ranges.bplus`, `examples/stage3_ranges.bplus`.

## 8. `#[total]`, контракты, эффекты

- `#[total]` — функция обязана завершаться и не переполняться; рекурсия и
  циклы доказываются мерой `decreases`;
- `requires(...)`/`ensures(...)` — предусловие/постусловие; недоказанное —
  `E0512`;
- `pure fn`, `#[pure]`, `#[no_alloc]`, `#[no_io]` — обещания эффектов;
  нарушение — `E0513`;
- `#[must_use]` — результат нельзя отбросить (`E0424`, `E0514`);
- `#![forbid(unsafe)]`/`#![forbid(unsafe_code)]` — запрет сырых указателей и
  `unsafe`-идентификаторов (`E0515`);
- `#[secret]` — функция и её вызывающие получают `optnone` в LLVM IR;
  MIR не инлайнит и не оптимизирует такие функции;
- `#[stack_limit(N)]` — лимит кадра `1 ≤ N ≤ 65536` байт; некорректный или
  дублирующийся атрибут — `E0452`, превышение кадра — `E0426`;
- `#[depth(N)]` — предел рекурсии `1 ≤ N ≤ 4096` (`E0425`).

## 9. Оптимизатор MIR (Stage 5)

Диапазоны параметров переносятся из сигнатур через HIR/BIR в MIR и задают
branch-sensitive анализ:

- `x / 2^k`, `x % 2^k` при доказанном `x ≥ 0` → сдвиг и маска;
- ветви с доказанным исходом сворачиваются;
- цепочки `Offset`/`Index` сливаются;
- загрузки из разных стековых слотов/глобалов не считаются алиасами;
- малые функции и не-захватывающие замыкания инлайнятся в точку вызова;
- бэкенд убирает проверку отрицательного смещения `mem_read_*`/
  `mem_write_*` при доказанной неотрицательности; для непроверенных смещений
  ветка ошибки сохраняется.

Stream Fusion в MIR сливает соседние counted-циклы `for i in S..E` с
независимыми телами; strength reduction степеней двойки и `magic.rs` для
не-степенных делителей работают на нативном пути. Пример:
`examples/stage5_optimizer.bplus`.

## 10. Гибридный LLVM-бэкенд (Stage 6)

```text
bpc run <file.bplus> --backend=native|llvm [-o <output>] [--release]
bpc emit-llvm <file.bplus> [-o <output.ll>]
bpc build <file.bplus> [те же флаги]
```

- `--backend=native` (по умолчанию) — нативный x64-бэкенд после MIR;
- `--backend=llvm` — `MIR → LLVM IR → clang -O3 -march=native`; требует
  `clang` (поиск: `BPC_CLANG` → `PATH` → стандартные каталоги), только
  host-цель; без `clang` — ошибка `LLVM backend requires 'clang' ...`;
- `--release` без `--backend` на host-цели выбирает LLVM при доступном
  `clang`, иначе откатывается на native; debug всегда native;
- `bpc emit-llvm` печатает `.ll` в stdout или `-o` без вызова `clang`.

Аннотации IR: `nounwind willreturn`, `range(...)` для `#[total]` и статических
диапазонов, `noalias` для заимствованных буферов и результатов `mem_alloc`,
`fastcc`, `@llvm.assume`, `align 16`, `nsw`/`nuw` для доказанной арифметики,
`!range` на загрузках и прямых вызовах, `!alias.scope`/`!noalias` для
стековых слотов, `&mut`-параметров/sret и свежих аллокаций (shared `&T` могут
алиасить и взаимный `noalias` не получают),
`"target-features"="+avx2,+bmi2,+popcnt,+aes"`. Доказанные
`BoundsCheck` и отрицательные смещения `mem_read_*`/`mem_write_*` не
эмитируются; невозможные ветви свёрнуты. `#[secret]`-функции и
`mem_mark_secret`/`mem_free_secret`/`mem_const_eq` получают `optnone`
(`nounwind willreturn noinline`).

Пример: `examples/stage6_llvm_hybrid.bplus`.

## 11. `defer` и встроенные тесты

`defer { ... }` исполняется при каждом выходе из функции, включая ранние
`return`; несколько `defer` исполняются в обратном порядке (LIFO). Пример:
`examples/defer.bplus`.

```bplus
fn load(flag: bool) -> i64 {
    defer {
        print("cleanup")
    }
    if flag {
        return 1
    }
    return 0
}
```

Блоки `test "имя" { ... }` на верхнем уровне файла (и импортируемых модулей)
исключаются из обычной сборки; `bpc test <file.bplus>` собирает их в
отдельную программу, запускает по порядку и печатает
`test <имя> ... ok`. Встроенный `assert(condition)` завершает процесс с кодом
1 при ложном условии; при провале `bpc test` возвращает ошибку. Пример:
`examples/inline_tests.bplus`.

## 12. Привилегированные инструкции, MMIO, freestanding

Привилегированные x86-64 инструкции доступны через `asm!("...")` и как
встроенные функции: `cli`, `sti`, `hlt`, `iretq`, `inb(port)`,
`outb(port, value)`, `lgdt(addr)`, `lidt(addr)`, `read_cr0/3/4()`,
`write_cr0/3/4(value)`.

Типизированный MMIO: `mmio_read_u8/u16/u32/u64(addr)` и
`mmio_write_u8/u16/u32/u64(addr, value)`; обёртки `std/mmio.bplus`
(`MmioU8`/`U16`/`U32`/`U64`, `mmio_u*_new`, `mmio_u*_valid`, `mmio_u*_read`,
`mmio_u*_write`) проверяют адрес, выравнивание и диапазон значения.

`bpc run/build <file> --freestanding` (`--target x86_64-none`) собирает
автономный образ без сисколлов и импортов: `-o` обязателен; без `--flat` —
ELF64 с `--base` (по умолчанию `0x100000`) и `--entry`; с `--flat` — плоский
бинарник по `--base`. Точка входа по умолчанию — первая из `_start`,
`__bpc_main`, `main`. Сисколл-зависимые builtin'ы (`print*`, файлы, сеть,
`read_i64`, `mem_alloc`, строки и т. п.) отклоняются. Исполнение
freestanding-образа на хосте невозможно: после записи `bpc run` возвращает
код 1 (`cannot run a freestanding image on this host`). Пример:
`examples/freestanding_kernel.bplus`.

## 13. `std` и точка входа

- `std/vec.bplus` — обобщённый `Vec<T>` (`vec_new`, `vec_len`, `vec_get`,
  `vec_set`, `vec_push`, `vec_pop`, `vec_try_get`, `vec_try_pop`, `vec_clear`,
  `vec_free`) поверх `mem_alloc`/`mem_copy`/`mem_free`; `vec_try_get` и
  `vec_try_pop` возвращают `Option<T>` с проверкой границ, `vec_set`
  игнорирует выход за длину. Освобождение памяти — явным `vec_free` или
  `defer { vec_free::<T>(&mut v) }`;
- `std/option.bplus` — лёгкий `Option<T>` (`value`, `ok`), `option_ok`,
  `option_err`, `option_is_ok`, `option_value`, `option_unwrap_or`,
  `parse_i64` и `try_read_i64` (читает строку через `read_line`, невалидный
  ввод и переполнение дают `ok = false`). Операторы `==`, `!=` и `+` для
  `string` работают напрямую и понижаются в `strcmp`/`str_concat` без
  изменения машинного кода;
- `std/string.bplus` — `str_empty`, `str_append`, `str_equals`, `str_at`,
  `str_repeat`, `str_reverse`;
- `std/arena.bplus` — `Arena<T>` с `Handle<T>` и проверкой поколения
  (`arena_new`, `arena_alloc`, `handle_new`, `arena_get`, `arena_get_or`,
  `arena_is_valid`, `arena_remove`, `arena_len`, `arena_free`): удалённый или
  устаревший хэндл не читает чужой слот, удалённые слоты переиспользуются
  через O(1) free-list, ёмкость до 1 048 576 элементов;
- `std/iter.bplus` — `Iterator`, `RangeIter`, `SliceIter<T>`, `MapIter<T>`,
  `FilterIter<T>`, `map_iter`/`filter_iter`/`fold`.

Подключение: `import "../std/vec.bplus"`. Строки приводятся к `i64` и обратно
(`s as i64`, `ptr as string`).

```bplus
entry main {
    print("Starting...\n")
}
```

`entry` выполняется один раз при старте. Для DLL — `export entry <Имя> { ... }`.

## 14. Async/await

```text
item ::= [async] fn name "(" params ")" ("->" type)? block
expr ::= "await" unary | postfix ".await"
```

Правила:

- `await` допустим только внутри `async fn`; вне него парсер выдаёт ошибку
  `` `await` is only allowed inside an `async fn` ``;
- `async fn` — обычная функция с атрибутом `async`: тип, ABI и кодогенерация
  совпадают с синхронной функцией; `async fn main` допустима как точка входа;
- `await expr` (префикс) и `expr.await` (постфикс) при понижении стираются до
  операнда; `Future`, `Promise`, планировщика, переключения потоков и
  отдельного async-рантайма нет — используется общий I/O-рантайм;
- таймауты, capabilities (`Fs`/`Net`/`Global`), статусы и запрет ожидания под
  блокировкой (`E0418`) проверяются одинаково для sync- и async-вызовов.

```bplus
async fn size_of_file(cap: Fs, path: string) -> i64 {
    let size: i64 = await file_size(path)
    if size < 0 {
        return size
    }
    return size
}

async fn main() {
    let first: i64 = await size_of_file(cap_fs(), "data.bin")
    let second: i64 = size_of_file(cap_fs(), "data.bin").await
    if first == second {
        print_i64(first)
    }
}
```

Полный пример: `examples/async_io.bplus`.

## 15. `comptime`

`comptime fn` объявляет чистую целочисленную функцию, вызовы которой
вычисляются на этапе компиляции, если все аргументы — целочисленные константы.
Поддерживаются циклы, ветвления, локальные переменные и вызовы
`comptime`-функций. Вызовы с неконстантными аргументами остаются обычными
runtime-вызовами; рекурсия подчиняется правилам завершаемости. `sizeof`/
`alignof` дают отражение раскладки на этапе компиляции. Пример:
`examples/comptime.bplus`.

## 16. Статус

| Возможность | Статус |
|-------------|--------|
| `fn`, параметры, `return` | ✅ |
| рекурсия (`#[depth]`/`#[total]`) | ✅ |
| `extern fn` | ✅ |
| встроенные `print*`, файлы, память, строки | ✅ |
| неявный возврат последнего выражения | ⛔ |
| замыкания без захвата | ✅ |
| захватывающие `move`-замыкания | ✅ (стековые снимки, прямые/специализированные вызовы) |
| обобщения, трейты, const generics | ✅ |
| статические диапазоны, `#[total]`, контракты | ✅ |
| `defer` | ✅ |
| встроенные `test` и `bpc test` | ✅ |
| `async fn`/`await` | ✅ (стирается при понижении) |
| `comptime fn` | ✅ |

## 17. Смотрите также

- [Переменные](variables.md)
- [Управляющие конструкции](control-flow.md)
- [METAL](metal.md)
- [Диагностика](diagnostics.md)
