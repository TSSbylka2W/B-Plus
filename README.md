# B-Plus — язык и компилятор `bpc`

**B-Plus** — компилируемый системный язык с собственным синтаксисом (`{}`-блоки,
`fn`, `let`/`let mut`/`var`, явные типы, `state`/`on`/`entry`/`pipeline`),
статической проверкой и формальной моделью. Название языка пишется **B-Plus**
(не `B+`); исходники — `.bplus`. Компилятор
`bpc` (`1.0.0-dev`) написан на Rust (workspace из 16 крейтов, edition 2024)
и переводит один исходник в Windows PE32+ (`x64`) и Linux ELF64 (`x86-64`) без
внешнего линкера, libc и CRT.

## 1. Определение и математическая модель

`Def 1 (язык).` B-Plus задаётся кортежем

```text
B-Plus = (Σ, G, Γ, ⊢, C, ⟦·⟧, Compile)
Σ  — конечный алфавит (Unicode-символы, лексер bpc-lexer)
G  — грамматика (bpc-parser; ядро — FORMAL.md, §2.1)
Γ  — контекст типов; ⊢ — суждение типизации
C  — чекеры: typecheck, borrow, strict
⟦·⟧ : Expr → (State ⇀ Val) — семантика выражений
Compile : Src ⇀ Img — конвейер компиляции
```

`Def 2 (типизация).` Основное суждение:

```text
Γ; Δ ⊢ e : τ ; Δ′
```

читается: в контексте типов `Γ` и линейном контексте ресурсов `Δ` выражение
`e` имеет тип `τ`, а вычисление переводит `Δ` в `Δ′`. Объявление функции
корректно, если `Γ ⊢ d ⇒ ok`.

`Th 1 (сохранение типов, набросок).` Если `Γ; Δ ⊢ e : τ ; Δ′` и состояние
`σ ∈ γ(Γ)`, то при отсутствии захваченных ошибок вычисление `e` завершается
значением `v ∈ γ(τ)` и `σ′ ∈ γ(Γ′)`. Доказательство — индукция по дереву
вывода; для `+` используется замкнутость машинной арифметики по модулю `2^N`
(вне `#[total]`) либо предусловие отсутствия переполнения; для `if` — слияние
контекстов только по переменным, инициализированным на обоих путях.
Допущения: (а) правила реализованы в `bpc-typecheck` без пропусков — проверено
тестами, но не доказано машинно; (б) неустранённые runtime-проверки завершают
выполнение диагностикой до перехода в недопустимое состояние. Полный текст —
[FORMAL.md](docs/FORMAL.md), §2.

```text
compile : Src ⇀ Img
compile = backend ∘ verify_MIR ∘ optimize ∘ lower_MIR
        ∘ lower_HIR ∘ strict ∘ typecheck ∘ resolve ∘ load
```

Инварианты конвейера:

```text
Inv 1.  compile(P) = ok  ⇒  verify_MIR(MIR(P)) = ok        (bpc-cli, Inv 6)
Inv 2.  P проходит strict  ⇒  все индексы либо статически
        доказаны (0 ≤ i < len(a)), либо имеют runtime BoundsCheck
Inv 3.  e₁ : iN, e₂ : iN  ⇒  e₁ / e₂ : iN требует e₂ ≠ 0
        (статически: E0411/E0412/E0448/E0449; иначе runtime-проверка)
Inv 4.  x : T, займы: borrows(x) = shared* ⊕ exclusive?
        (один &mut XOR любое число &T; E0333/E0334)
Inv 5.  PE-образ: 40 = 18 + 3 + 19 слотов импорта
        (kernel32.dll: 18, kernelbase.dll: 3, ws2_32.dll: 19),
        DESCRIPTOR_SIZE = 80, IAT_SIZE = 40 · 8 = 320 байт
        (crates/bpc-backend/src/imports.rs)
```

`Th 2 (детерминизм однонитевого фрагмента).` В программе без `asm!`,
`thread_spawn` и внешних недетерминированных вызовов (`monotonic_ms` и т. п.)
шаг `→` детерминирован: из `⟨s, m⟩` достижима не более чем одна нормальная
форма; доказательство — индукция по выводу `→`. См. `FORMAL.md`, §3.

`Th 3 (звуковость интервального анализа).` Если абстрактное состояние `A`
получено проходом `bpc-strict` и `I(x) = [l, u]` — интервал переменной `x`
в `A`, то для любого конкретного вычисления, согласованного с `A`,
`l ≤ x ≤ u`; следствие — доказанный индекс `i ∈ [0, len(a))` действительно не
выходит за границы. Доказательство — индукция по правилам абстрактной
семантики (`Interval = {⊥} ∪ {[l, u] : l ≤ u}`, `γ([l, u]) = {n : l ≤ n ≤ u}`);
см. `FORMAL.md`, §6, `Th 6`.

Прочие утверждения формальной модели: `Th 4` (endian-инволюция), `Th 5`
(отсутствие конфликтующих займов), `Th 7` (линейная корректность),
`Th 8` (неутечка помеченных секретов/taint), `Th 9` (условная завершаемость
`#[total]`), `Th 10` (схема симуляции `HIR → BIR → MIR → native/LLVM`),
`Th 11` (структурная корректность PE/ELF-заголовков). Границы доказанного
перечислены в `FORMAL.md`, §9 (механической формальной верификации нет).

```text
Emp 1.  550 workspace-тестов; E2E: 79 кейсов на Windows-цели,
        76 — на Linux-цели (3 Windows-only). Коммит bc03699.
Emp 2.  bpc doctor: llvm available (clang 23.1.8).
Emp 3.  Бенчмарки B-Plus / Rust (отношение по min, benchmarks/RESULTS.md):
        collatz 1.88 · fib 0.78 · field_stream 0.24 · loop_sum 1.47
        matmul 0.86 · sieve 0.89 · sort 0.95;
        пик памяти B-Plus 3.18–3.39 MiB против Rust 3.48–3.58 MiB.
```

## 2. Примеры языка

Минимальная программа — `METAL`-домен, исполнение от `fn main`:

```bplus
fn main() {
    print("Hello, B-Plus\n")
}
```

PLAN-домен — детерминированная машина состояний `M = (S, s₀, E, δ, F)`.
Порядок перехода: `exit(current) → body(transition) → entry(target)`.

```bplus
state Locked {
    on open [key == 1] -> Opened
    entry { print("locked\n") }
}

state Opened {
    on close -> Locked
    entry { print("opened\n") }
}
```

Явные типы, `let`/`let mut`/`var`, вывод типа из инициализатора:

```bplus
fn sum(values: []i64) -> i64 {
    let mut total: i64 = 0
    let mut i: i64 = 0
    while i < len(values) {
        total += values[i]
        i += 1
    }
    return total
}
```

Строгий контракт `#[total]` со статическим диапазоном `i64[0..N]`: диапазон
`[lo, hi)` исключает верхнюю границу, индекс доказывается статически и
`BoundsCheck` в MIR опускается.

```bplus
#[total]
fn at<const N: i64>(buf: [N]i64, idx: i64[0..N]) -> i64 {
    return buf[idx]
}
```

`async`/`await` — синтаксическая отметка точки ожидания, стирается при
понижении до операнда; `Future`, планировщика и отдельного async-рантайма нет:

```bplus
async fn size_of_file(cap: Fs, path: string) -> i64 {
    let size: i64 = await file_size(path)
    return size
}

async fn main() {
    let path: string = "data.bin"
    let n: i64 = await size_of_file(cap_fs(), path)
    let m: i64 = size_of_file(cap_fs(), path).await
    print_i64(n + m)
}
```

`await expr` и `expr.await` допустимы только внутри `async fn`; `async fn main`
— валидная точка входа; ABI совпадает с синхронной функцией. Таймауты,
capabilities (`Fs`/`Net`/`Global`) и запрет ожидания под блокировкой (`E0418`)
проверяются одинаково для sync- и async-вызовов. Пример:
[examples/async_io.bplus](examples/async_io.bplus).

Дополнительные примеры: [examples/plan/lock.bplus](examples/plan/lock.bplus),
[examples/pointers.bplus](examples/pointers.bplus),
[examples/view_structs.bplus](examples/view_structs.bplus),
[examples/static_ranges.bplus](examples/static_ranges.bplus),
[examples/generics.bplus](examples/generics.bplus),
[examples/comptime.bplus](examples/comptime.bplus),
[examples/threads.bplus](examples/threads.bplus),
[benchmarks/field_stream.bplus](benchmarks/field_stream.bplus).

## 3. B-Plus и Rust: сопоставление по конструкциям

| Конструкция | B-Plus | Rust |
|---|---|---|
| Целые | `i8..i64`, `u8..u64`, `int`=`i64`, `uint`=`u64` | `i8..i64`, `u8..u64`, `isize`/`usize` |
| Float | `f32`/`float`, `f64`; SSE2 (`addsd`, `ucomisd`), `%` запрещён (`E0302`) | `f32`, `f64`, IEEE-754 |
| Логика | `bool ∈ {0, 1}` | `bool` |
| Массив | `[N]T`, `N` — константа или const-параметр | `[T; N]` + `Vec<T>` |
| Срез | `[]T` = `(ptr : *T, len : i64)`, без времени жизни; коэрция `[N]T → []T` | `&[T]`/`&mut [T]` со временем жизни |
| Указатель | `*T`, один вид сырого указателя | `*const T`, `*mut T` |
| Ссылки | `&T`, `&mut T`; NLL-подобное окончание займа, `E0333`/`E0334` | `&T`, `&mut T`, времена жизни |
| Строка | `string` — NUL-терминированные байты, каст `s as i64` | `str`, `String`, `CStr` |
| Структура | `struct`, естественная раскладка `repr(C)`; `#[packed]`, `#[align(N)]` | `struct`, `#[repr(C)]`, `#[repr(packed)]` |
| View | `view struct` / `*View`; `field Name : Bytes<N>` | `#[repr(C)]` + сырые указатели |
| Перечисление | `enum`: варианты — целочисленные константы; `match` — оператор | `enum` — ADT; `match` — выражение с деструктуризацией |
| Обобщения | мономорфизация `fn f<T>`, `struct Box<T>` | мономорфизация, `impl`-блоки |
| Трейты | `trait`, `impl Trait for T`, границы `T: A + B`; `Self` в сигнатурах | `trait`, `impl`, `where` |
| Const generics | `const N: i64`/`u64`; `[N]i64`, `N + C`, `N - C` | `const N: usize` |
| Замыкания | стековые функции `fn(T) -> U`; `move`-снимок через доп. параметры | `Fn`/`FnMut`/`FnOnce`, heap-замыкания |
| Async | `async fn`, `await expr`, `expr.await`; стирается, без `Future` | `Future`, `async`/`await`, исполнители |
| Память | без GC; bump-аллокатор `mem_alloc`/`mem_free` (no-op); `defer` | владение + `Drop`, `Box`, `defer` нет |
| Unsafe | сырые `*T`; `#![forbid(unsafe)]` запрещает их (`E0515`) | `unsafe { ... }` |
| Макросы | нет процедурных макросов; встроенный `#[derive(Clone, Eq, Debug)]` | `macro_rules!`, proc-macros |
| Ошибки | runtime-паника `134` при выходе за границы; код возврата `-1` в I/O-builtin'ах | `Result<T, E>`, `?` |
| Модули | `import "path.bplus"`, `std/*.bplus` | `mod`, crate, Cargo |
| Точка входа | `fn main()`, `entry main {}`, `async fn main()` | `fn main()` |
| Операторы | фиксированный приоритет, без перегрузки | перегрузка через `std::ops` |
| Проверка | 119 кодов `E0xxx`, `bpc explain`, машинные `fixes` | rustc / clippy |

Полное описание синтаксиса и семантики: [docs/language/README.md](docs/language/README.md)
(RU) и [docs/language/en/README.md](docs/language/en/README.md) (EN).
Правила строгого анализа: [AGENTS/STRICTNESS.md](AGENTS/STRICTNESS.md).
Формальные определения и теоремы: [docs/FORMAL.md](docs/FORMAL.md).

## 4. Документация

| Файл | Содержание |
|---|---|
| [docs/README.md](docs/README.md) | индекс документации |
| [docs/FORMAL.md](docs/FORMAL.md) | формальная модель, теоремы, границы доказанного |
| [docs/LANGUAGE.md](docs/LANGUAGE.md) | хартия языка |
| [docs/language/README.md](docs/language/README.md) | справочник языка по темам |
| [docs/language/en/README.md](docs/language/en/README.md) | English reference |
| [docs/language/diagnostics.md](docs/language/diagnostics.md) | диагностика, 119 кодов |
| [docs/language/en/diagnostics.md](docs/language/en/diagnostics.md) | diagnostics (EN) |
| [AGENTS/ERROR_CODES.md](AGENTS/ERROR_CODES.md) | каталог кодов |
| [AGENTS/ARCHITECTURE.md](AGENTS/ARCHITECTURE.md) | архитектура |
| [AGENTS/INTERNALS.md](AGENTS/INTERNALS.md) | карта исходников |
| [AGENTS/STRICTNESS.md](AGENTS/STRICTNESS.md) | строгий анализ |
| [AGENTS/COMMANDS.md](AGENTS/COMMANDS.md) | команды и отладка |
| [docs/ROADMAP.md](docs/ROADMAP.md) | дорожная карта |
| [benchmarks/RESULTS.md](benchmarks/RESULTS.md) | замеры производительности |
| [CHANGELOG.md](CHANGELOG.md) | история версий |
| [CODE_RULES.md](CODE_RULES.md) | правила кода |

## 5. Сборка и запуск

Rust stable, edition 2024. Windows:

```powershell
cd C:\B-Plus
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

Linux:

```bash
cargo build -p bpc-cli --release
./target/release/bpc run examples/hello.bplus
```

## 6. Команды

```text
bpc run <file> [--target windows|linux|x86_64-none] [-o <output>]
        [--backend native|llvm] [--release]
        [--freestanding] [--flat] [--base <addr>] [--entry <name>]
bpc build <file> [те же флаги]
bpc emit-llvm <file> [-o <output.ll>]
bpc check <file>
bpc strict <file>
bpc test <file>
bpc ir <file>        # MIR
bpc hir <file>       # HIR
bpc bir <file>       # BIR (псевдоним: bpc bpl)
bpc cfg <file>       # CFG MIR
bpc dom <file>       # доминаторы MIR
bpc loops <file>     # циклы MIR
bpc graph <file> [--mermaid|--html] [-o <output>]
bpc fmt <file> [-w]
bpc fix <file> [-w]
bpc explain <code> [--format=human|json|agent]
bpc dll <file> [-o <output.dll>] [-exports a,b]
bpc hlsl <file> [-o <output.hlsl>]
bpc doctor
bpc llms
bpc init [dir]
bpc mcp
bpc --version
bpc --help
```

- `bpc run` исполняет образ только при совпадении цели с хостом; для
  не-host цели с `-o` файл пишется, затем возвращается
  `cannot run <Target> image on this host` (код 1); без `-o` файл не пишется.
- Debug всегда использует `bpc-backend`. `--release` без `--backend` на
  host-цели выбирает `bpc-llvm`, если `clang` найден, иначе native;
  `--backend llvm` требует `clang` и только host-цель (не freestanding).
- `--freestanding`/`--target x86_64-none` пишет автономный образ только в `-o`.
- `bpc check` печатает `ok` при успехе. Диагностики:
  `{file}:{start}:{end}: {severity}[{id}]: {message}`, затем `  help: ...`,
  `  fix [safety]: ...`.

## 7. Тесты

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu fmt --all --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

`tests/lessons/` проверяется `crates/bpc-cli/tests/lessons.rs`; VM/native/LLVM
сравниваются в `crates/bpc-cli/tests/differential.rs`. В `tests/e2e/cases.txt`
79 кейсов: Windows — 79, Linux-цель — 76 (3 Windows-only: `threads`, `atomics`,
`thread_pool`; ELF-образы на Windows-хосте проверяются структурно; 2 LLVM-кейса
без `clang` в `PATH` проверяются по маркерам IR). Раннер хранит временные файлы
в `target/e2e-tmp`.

## 8. Структура

```text
crates/
  bpc-diagnostics   коды, спаны, рендер, fix/apply
  bpc-source        SourceFile, SourceMap, LineIndex
  bpc-lexer         токены
  bpc-parser        AST, парсер, импорт, generic/trait/derive rewrite
  bpc-resolver      имена, области, импорты
  bpc-typecheck     типы, borrow checker, match, layout, const-eval
  bpc-strict        строгий чекер, интервалы, total, contracts, PLAN/pipeline
  bpc-hir           HIR
  bpc-bir           BIR, PLAN-машина, верификатор
  bpc-mir           MIR, оптимизатор, верификатор
  bpc-llvm          LLVM IR и вызов clang
  bpc-backend       x64-кодоген, PE/ELF/DLL, рантаймы
  bpc-vm            байткод-VM для тестов семантики
  bpc-cli           бинарник bpc и команды
  bpc-proto         протокольные типы
  bpc-sys           сокеты, события, SIMD
examples/           примеры .bplus
std/                стандартная библиотека
tests/e2e/          E2E-кейсы и раннер
tests/lessons/      регрессии на коды ошибок
docs/               документация
AGENTS/             документация для разработчиков
```

## 9. Лицензия

MIT. См. [LICENSE](LICENSE).

---

# B-Plus — language and `bpc` compiler

**B-Plus** is a compiled systems language with its own syntax (`{}` blocks, `fn`,
`let`/`let mut`/`var`, explicit types, `state`/`on`/`entry`/`pipeline`),
static checking and a formal model. The language name is written **B-Plus**
(not `B+`); sources are `.bplus`. `bpc` (`1.0.0-dev`)
is written in Rust (16-crate workspace, edition 2024) and builds one source
into Windows PE32+ (`x64`) and Linux ELF64 (`x86-64`) without an external
linker, libc or CRT.

## Formal core

```text
Def.  Typing:  Γ; Δ ⊢ e : τ ; Δ′
Th 1. Preservation (sketch): Γ; Δ ⊢ e : τ ; Δ′, σ ∈ γ(Γ)
      ⇒ ⟦e⟧σ = v ∈ γ(τ), σ′ ∈ γ(Γ′) under runtime-check assumptions
Th 3. Interval soundness: I(x) = [l, u] in strict analysis
      ⇒ l ≤ x ≤ u on every concrete run consistent with the abstract state
Th 7. Linear correctness (resources); Th 8. secret/taint non-leakage;
Th 9. conditional termination under #[total]; Th 10. lowering simulation;
Th 11. structural correctness of PE/ELF headers.
```

Compilation pipeline and invariants:

```text
compile = backend ∘ verify_MIR ∘ optimize ∘ lower_MIR
        ∘ lower_HIR ∘ strict ∘ typecheck ∘ resolve ∘ load
PE imports: 40 = 18 (kernel32) + 3 (kernelbase) + 19 (ws2_32)
DESCRIPTOR_SIZE = 80, IAT_SIZE = 40 · 8 = 320 bytes
```

No mechanical formal proof exists; the limits are listed in
[docs/FORMAL.md](docs/FORMAL.md), §9. Empirical baseline: 550 workspace tests;
E2E 79 on Windows and 76 on the Linux target; benchmarks (B-Plus/Rust by min):
collatz 1.88, fib 0.78, field_stream 0.24, loop_sum 1.47, matmul 0.86,
sieve 0.89, sort 0.95; B-Plus peak memory 3.18–3.39 MiB vs Rust 3.48–3.58 MiB
([benchmarks/RESULTS.md](benchmarks/RESULTS.md)).

## B-Plus vs Rust

| Construct | B-Plus | Rust |
|---|---|---|
| Integers | `i8..i64`, `u8..u64`, `int`=`i64`, `uint`=`u64` | `i8..i64`, `u8..u64`, `isize`/`usize` |
| Float | `f32`/`float`, `f64`; SSE2, `%` rejected (`E0302`) | `f32`, `f64` |
| Array | `[N]T`, `N` constant or const parameter | `[T; N]` + `Vec<T>` |
| Slice | `[]T` = `(ptr : *T, len : i64)`, no lifetime; `[N]T → []T` | `&[T]`/`&mut [T]` with lifetimes |
| Pointer | `*T` (single raw pointer type) | `*const T`, `*mut T` |
| References | `&T`, `&mut T`; NLL-like last-use borrow, `E0333`/`E0334` | `&T`, `&mut T` with lifetimes |
| String | `string` — NUL-terminated bytes | `str`, `String`, `CStr` |
| Struct | `struct`, natural `repr(C)` layout; `#[packed]`, `#[align(N)]` | `struct`, `#[repr(C)]`, `#[repr(packed)]` |
| View | `view struct`/`*View`; `field Name : Bytes<N>` | `#[repr(C)]` + raw pointers |
| Enum/match | variants are integer constants; `match` is a statement | ADT enum; `match` expression |
| Generics | monomorphized `fn f<T>`, `struct Box<T>` | monomorphized generics |
| Traits | `trait`, `impl Trait for T`, bounds `T: A + B` | `trait`, `impl`, `where` |
| Const generics | `const N: i64`/`u64`; `[N]i64`, `N + C`, `N - C` | `const N: usize` |
| Closures | stack functions `fn(T) -> U`; `move` snapshot via extra parameters | `Fn`/`FnMut`/`FnOnce`, heap closures |
| Async | `async fn`, `await expr`, `expr.await`; erased, no `Future` | `Future`, `async`/`await`, executors |
| Memory | no GC; bump `mem_alloc`/`mem_free` (no-op); `defer` | ownership + `Drop`, `Box` |
| Unsafe | raw `*T`; `#![forbid(unsafe)]` (`E0515`) | `unsafe { ... }` |
| Macros | no proc macros; built-in `#[derive(Clone, Eq, Debug)]` | `macro_rules!`, proc-macros |
| Errors | runtime panic `134` on out-of-bounds; `-1` in I/O builtins | `Result<T, E>`, `?` |
| Modules | `import "path.bplus"`, `std/*.bplus` | `mod`, crate, Cargo |
| Entry | `fn main()`, `entry main {}`, `async fn main()` | `fn main()` |
| Operators | fixed precedence, no overloading | overloading via `std::ops` |
| Diagnostics | 119 codes `E0xxx`, `bpc explain`, machine `fixes` | rustc / clippy |

## Build (Windows)

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

On Linux use plain `cargo`. Test commands and docs links are the same as in
the Russian section above; the E2E runner keeps scratch files in
`target/e2e-tmp`.

## License

MIT. See [LICENSE](LICENSE).
