# B-Plus — язык и компилятор `bpc`

**B-Plus** — компилируемый системный язык с собственным синтаксисом
(`state`/`on`/`entry`/`pipeline`, явные типы, статическая проверка) и
формальной моделью. Каноническая запись — математический синтаксис:
выражение `when`, конвейер `~>`, `guard ... else`, статические диапазоны
`i64[0..N]`, контракты `requires`/`ensures`/`decreases`, `#[total]`,
view-структуры `field Name : Bytes<N>`, векторы `u8x16`/`BitPlane<N>`,
автоматы `state` с `timeout` и `final state`. Название языка пишется
**B-Plus** (не `B+`); исходники — `.bplus`. Компилятор
`bpc` (`0.0.0.10`) написан на Rust (workspace из 24 крейтов, edition 2024)
и переводит один исходник в Windows PE32+ (`x64`) и Linux ELF64 (`x86-64`) без
внешнего линкера, libc и CRT. Нейронная сеть проекта — **Anastasia**
(1.07 млрд параметров); её дневник прогресса — [docs/ANASTASIA.md](docs/ANASTASIA.md).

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
Inv 5.  PE-образ: 60 = 38 + 3 + 19 слотов импорта
        (kernel32.dll: 38, kernelbase.dll: 3, ws2_32.dll: 19),
        DESCRIPTOR_SIZE = 80, IAT_SIZE = 60 · 8 = 480 байт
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
Emp 1 (2026-12-23). `cargo test --workspace` — все тесты зелёные, fmt/clippy
чисты; E2E Windows — 82/82, включая `tls` (debug и release, `--backend llvm`).
Emp 1.1. Linux-цель: 79/79 на 2026-12-30 (3 Windows-only пропущены).
Emp 2.  bpc doctor: llvm available (clang 23.1.8).
Emp 3.  Бенчмарки B-Plus / Rust (отношение по min, 34 задачи,
        benchmarks/RESULTS.md + docs/BENCHMARKS.md, 2027-01-02 15:18,
        5 измерений после 2 прогревов):
        const_modulo 0.45 · simd_hashmap 0.55 · loop_sum 0.57 ·
        mpmc_pipeline 0.59 · fib 0.61 · regex_dfa 0.61 · nbody 0.62 ·
        matmul 0.63 · chacha20 0.67 · lz_compress 0.70 · sieve 0.72 ·
        varint_decode 0.72 · sort 0.73 · sobel_blur_simd 0.84 ·
        byte_scan 0.89 · xorshift_chain 0.89 · hash_probe 0.90 ·
        parallel_reduce 0.91 · http_json_serde 0.92 ·
        conv2d_stencil 0.93 · arena_tree 0.94 · collatz 0.97 ·
        raytrace_bvh 0.98 · sum_xorshift 0.98 · branch_heavy 0.99 ·
        branchless_filter 0.99 · matmul_large 0.99;
        медленнее: mixed_pipeline 1.07, astar_grid 1.12,
        sha256_blocks 1.40, json_scan 1.62, field_stream 3.49,
        neuro_tokens 6.55.
        Пик памяти B-Plus ниже Rust на всех 34 задачах (0.70–0.95x);
        16 буферных пар — ровно 1 аллокация и 0 релокаций на сторону,
        18 compute-only пар — 0 аллокаций.
        GPU-строка neuro_tokens: unavailable (checksum mismatch
        90239850 против 4097375674).
```

Личное примечание автора проекта. Я понимаю, что в некоторых тестах B-Plus
медленнее Rust (сейчас это `neuro_tokens`, `field_stream`, `json_scan`,
`sha256_blocks`, `astar_grid`, `mixed_pipeline`). Прошу простить: я стараюсь
делать язык и доводить его до стабильных цифр, а не прятать проигрыши.
Пожалуйста, не пишите сразу, что язык ужасен — спасибо за понимание.

## 2. Математический синтаксис

Каноническая запись B-Plus — выражения, диапазоны, контракты и модели
памяти, а не императивные цепочки операторов. Грамматика ядра — `Def 1`,
§2.1 [FORMAL.md](docs/FORMAL.md); полные правила —
[docs/language/README.md](docs/language/README.md); математическая модель с
формулами и объяснением решений — [docs/LANGUAGE_MODEL.md](docs/LANGUAGE_MODEL.md).

`when` — выражение с обязательной ветвью `_` (без неё `E0335`), `~>` —
левоассоциативный конвейер (`x ~> f(a)` = `f(x, a)`, приоритет ниже `||`),
`guard` — ранний выход по предусловию:

```bplus
fn double(x: i64) -> i64 { return x * 2 }
fn add(a: i64, b: i64) -> i64 { return a + b }

fn pick(xs: [3]i64, i: i64) -> i64 {
    guard (i >= 0 && i < len(xs)) else { return -1 }
    return xs[i]
}

fn main() {
    let a: i64 = pick([10, 20, 30], 1) ~> double ~> add(3)
    let label: i64 = when {
        a < 0 => -1,
        a == 0 => 0,
        _ => 1,
    }
    print_i64(label)
}
```

Контракты `requires`/`ensures`, статические диапазоны `i64[0..N]`
(полуинтервал `[0, N)`), `pure` и завершаемость `#[total]`/`decreases`
проверяются в `bpc-strict`; недоказанное даёт `E0511`/`E0512`:

```bplus
fn make(x: i64) -> i64 requires(x >= 0) ensures(result >= 0) {
    if x < 0 { return 0 }
    return x
}

pure fn add(a: i64[0..100], b: i64[0..100]) -> i64[0..200] {
    return a + b
}

#[total]
fn countdown(n: i64[0..100]) -> i64[0..100] decreases(n) {
    guard n > 0 else { return 0 }
    return countdown(n - 1)
}
```

Память описывается как байтовая модель: `field Name : Bytes<N>` задаёт
раскладку с явными смещениями (`sizeof(Name) == N`, `alignof == 1`,
выход за границу — `E0323`), `view` — доступ без копирования,
`u8x16`/`u8x32`/`i16x16`/`u64x4` и `BitPlane<N>` — векторные кортежи с
операциями `+ - ^ & | ~ == !=` (AVX2/SSE2):

```bplus
field Header : Bytes<8> {
    kind: u16 @ 0
    len: u16 @ 2
    payload: u32 @ 4
}

fn total(header: view Header) -> i64 {
    return ((*header).kind as i64) + ((*header).payload as i64)
}

fn main() {
    var raw: [8]u8 = [1, 0, 2, 0, 5, 0, 0, 0]
    let header: view Header = (&mut raw) as view Header
    print_i64(total(header))
}
```

```bplus
fn blend(a: u8x16, b: u8x16) -> u8x16 {
    return (a + b) ^ (a & b)
}

fn main() {
    let a: [16]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
    let b: [16]u8 = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]
    let r: [16]u8 = blend(a as u8x16, b as u8x16) as [16]u8
    print_i64(r[0] as i64)
    print_i64(r[15] as i64)
}
```

Состояние — детерминированный автомат `M = (S, s₀, E, δ, F)`; порядок
перехода `exit(current) → body(transition) → entry(target)`.
`timeout(ms) -> State` — ребро по дедлайну (литерал `1..=600000`, иначе
`E0467`), `final state` — терминальное состояние (граф проверяется кодами
`E0454`–`E0459`):

```bplus
state Wait {
    timeout(5) -> Ready { print("timeout") }
}

state Ready {
    entry { print("ready") }
    always -> Done
}

final state Done {
    entry { print("done") }
}
```

Голое железо: `asm!`, `mmio_*`, `#[stack_limit(N)]`, `--freestanding` /
`--target x86_64-none`; libc, CRT и рантайма нет:

```bplus
#[stack_limit(4096)]
fn kernel_main() -> i64 {
    let cr0: i64 = read_cr0()
    asm!("cli")
    outb(1008, 65)
    asm!("sti")
    if cr0 < 0 { return 1 }
    return 0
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

Исходники примеров: [benchmarks/field_stream.bplus](benchmarks/field_stream.bplus)
(`field Packet : Bytes<32>`, `BitPlane<256>`, `~>`, `when`),
[examples/ergonomics.bplus](examples/ergonomics.bplus) (`guard`, разделители полей),
[examples/stage7_contracts.bplus](examples/stage7_contracts.bplus)
(`requires`/`ensures`/`decreases`/`pure`),
[examples/view_structs.bplus](examples/view_structs.bplus) (`view struct`),
[examples/plan_timeout.bplus](examples/plan_timeout.bplus) (`timeout`,
`final state`), [examples/freestanding_kernel.bplus](examples/freestanding_kernel.bplus)
(`asm!`, `mmio_*`, `#[stack_limit]`), [examples/vectors.bplus](examples/vectors.bplus),
[examples/static_ranges.bplus](examples/static_ranges.bplus),
[examples/generics.bplus](examples/generics.bplus),
[examples/comptime.bplus](examples/comptime.bplus),
[examples/threads.bplus](examples/threads.bplus).

> **Архив.** Старый C-подобный синтаксис (императивные `while`/`let mut`,
> примеры без `when`, `~>`, статических диапазонов, контрактов,
> view-структур и векторов) сохранён в ветке
> [`archive/c-like-syntax`](https://gitlab.com/bylka2W/B-Plus/-/tree/archive/c-like-syntax)
> и помечен там как архив ([ARCHIVE.md](https://gitlab.com/bylka2W/B-Plus/-/blob/archive/c-like-syntax/ARCHIVE.md)).
> Канонический стиль языка — приведённый выше математический синтаксис.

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
| `when` | `when { cond => value, _ => value }` — выражение, ветвь `_` обязательна (`E0335`) | `match`-выражение |
| Конвейер | `x ~> f(a)` = `f(x, a)`, левоассоциативный, приоритет ниже `\|\|` | нет (методы, итераторы) |
| Директивы | `#[total]`, `decreases`, `requires`/`ensures`, `#[depth(N)]`, `#[stack_limit(N)]`, `#[hot_path]`, `#[secret]` | атрибуты, `where`-клаузы, `#[inline]` |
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
| Операторы | фиксированный приоритет, без перегрузки; конвейер `~>` ниже `\|\|` | перегрузка через `std::ops` |
| Проверка | 187 кодов `E0xxx`, `bpc explain`, машинные `fixes` | rustc / clippy |

Полное описание синтаксиса и семантики: [docs/language/README.md](docs/language/README.md)
(RU) и [docs/language/en/README.md](docs/language/en/README.md) (EN).
Правила строгого анализа: [AGENTS/STRICTNESS.md](AGENTS/STRICTNESS.md).
Формальные определения и теоремы: [docs/FORMAL.md](docs/FORMAL.md).

## 4. Документация

| Файл | Содержание |
|---|---|
| [docs/README.md](docs/README.md) | индекс документации |
| [docs/FORMAL.md](docs/FORMAL.md) | формальная модель, теоремы, границы доказанного |
| [docs/LANGUAGE_MODEL.md](docs/LANGUAGE_MODEL.md) | математическая модель языка и объяснение решений |
| [docs/MATH.md](docs/MATH.md) | сводная шпаргалка формул всего проекта |
| [docs/NEURO.md](docs/NEURO.md) | нейро-подсистема: SNN, 7D, алгебры, агент |
| [docs/ANASTASIA.md](docs/ANASTASIA.md) | дневник сети Anastasia: прогресс сети на 1.07 млрд параметров |
| [docs/ANASTASIA_HEMISPHERES.md](docs/ANASTASIA_HEMISPHERES.md) | полное описание сети Anastasia: полушария, доли, память, сознание, обучение |
| [docs/VAULT.md](docs/VAULT.md) | 7D vault, BM25, MCP-память |
| [docs/RUNTIME.md](docs/RUNTIME.md) | рантайм, бэкенды, PE/ELF, сервисы, GPU |
| [docs/OPTIMIZATION.md](docs/OPTIMIZATION.md) | проходы MIR, e-graph, синтез, 7-осевая верификация |
| [docs/TOOLING.md](docs/TOOLING.md) | CLI, LSP, MCP, диагностика и фиксы |
| [docs/LANGUAGE.md](docs/LANGUAGE.md) | хартия языка |
| [docs/language/README.md](docs/language/README.md) | справочник языка по темам |
| [docs/language/en/README.md](docs/language/en/README.md) | English reference |
| [docs/language/diagnostics.md](docs/language/diagnostics.md) | диагностика, 187 кодов |
| [docs/language/en/diagnostics.md](docs/language/en/diagnostics.md) | diagnostics (EN) |
| [AGENTS/ERROR_CODES.md](AGENTS/ERROR_CODES.md) | каталог кодов |
| [AGENTS/ARCHITECTURE.md](AGENTS/ARCHITECTURE.md) | архитектура |
| [AGENTS/INTERNALS.md](AGENTS/INTERNALS.md) | карта исходников |
| [AGENTS/STRICTNESS.md](AGENTS/STRICTNESS.md) | строгий анализ |
| [AGENTS/COMMANDS.md](AGENTS/COMMANDS.md) | команды и отладка |
| [docs/ROADMAP.md](docs/ROADMAP.md) | дорожная карта |
| [docs/BENCHMARKS.md](docs/BENCHMARKS.md) | замеры B-Plus против Rust: 34 пары, таблица, `fair_bench.rs` |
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

### 5.1. Разработка и публикация: Git-процесс

Главный репозиторий (source of truth) — **GitLab**, вторичное зеркало —
**GitHub**.

| Роль | Remote | URL | Назначение |
|------|--------|-----|------------|
| Главный | `origin` | `https://gitlab.com/bylka2W/B-Plus.git` | основная ветка `main` или `feat/<название>` с последующим слиянием в `main` |
| Зеркало | `github` | `https://github.com/TSSbylka2W/B-Plus.git` | синхронизируется после пуша в GitLab |

Публикация изменений:

```powershell
git push origin main
git push github main
```

или одной командой `git push origin main && git push github main`. Все
изменения сначала попадают в GitLab, затем в GitHub. Если истории `main` на
удалённых репозиториях разошлись, чужая история не переписывается: создаётся
новый коммит поверх соответствующей ветки.

Профиль автора коммитов (глобальный, без локальных переопределений и без
`noreply`-адресов):

- основной профиль (GitLab): `user.name = "bylka2W"` и email, привязанный к
  аккаунту GitLab `bylka2W` (значение берётся из глобального
  `git config user.email` и в документации не публикуется);
- при необходимости синхронизации под профилем GitHub:
  `user.name = "TSSbylka2W"` и тот же email аккаунта.

Токены, пароли и приватные ключи не хранятся в репозитории, конфигах и
документации. Проверить текущий профиль: `git config --get user.name` и
`git config --get user.email`; проверить remotes: `git remote -v`.

Обязательный чеклист перед `git push`:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

Все проверки должны быть зелёными; версия `0.0.0.10` заморожена.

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
bpc verify <file>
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
- `bpc verify` запускает 7-осевую проверку компилятора и печатает отчёт по
  осям 1–7, находки `V1-*`…`V7-*`, `result: passed|failed (N finding(s))` и
  `engines: ...`; при находках возвращает код 1. Ось 7 сравнивает вывод VM,
  native x64 и LLVM (если найден `clang`); GPU выполняется только внешним
  валидатором `BPC_GPU_VALIDATOR`, иначе честно помечается
  `unavailable`/`skipped` и не считается провалом. Сужающее приведение
  (`i64 as i8`) даёт `V1-CAST-LOSS`.

## 7. Тесты

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu fmt --all --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

`tests/lessons/` проверяется `crates/bpc-cli/tests/lessons.rs`; VM/native/LLVM
сравниваются в `crates/bpc-cli/tests/differential.rs`; 7-осевой `bpc verify`
проверяется в `crates/bpc-cli/tests/verify_command.rs`. В `tests/e2e/cases.txt`
82 кейса: Windows — 82, Linux-цель — 79 (3 Windows-only: `threads`, `atomics`,
`thread_pool`; ELF-образы на Windows-хосте проверяются структурно; 2 LLVM-кейса
без `clang` в `PATH` проверяются по маркерам IR). Раннер хранит временные файлы
в `target/e2e-tmp`.

## 8. Ограниченные проходы оптимизатора

В `bpc-mir` работают пять экспериментальных MIR-проходов. Все они
ограничены явными бюджетами (инструкции, vregs, число переписываний),
проверяются unit-тестами и дифференциальными тестами VM/native/LLVM
(`crates/bpc-cli/tests/advanced_optimizations.rs`). Общий инвариант: замена
`l → r` принимается только при `⟦l⟧(σ) = ⟦r⟧(σ)` для всех состояний `σ`
(или `P(σ) ⇒ ⟦l⟧(σ) = ⟦r⟧(σ)` при доказанном предусловии `P`).

| Модуль | Тип | Формула / правило | Что достигается |
|---|---|---|---|
| `opt_sat.rs`, `opt_superopt*.rs` | SAT/CEGIS-супероптимизатор битовых конусов (`i64`/`u64`) | `sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^a`, `k ≤ 3`; CEGIS-маска `M ← M ∪ {row(sig(C) ⊕ sig(S))}`, `≤ 12` раундов; цена кандидата `≤ 5`, конус `≤ 12` узлов; кэш `(target, k, max_cost) → expr` | сворачивает `(a ∨ b) ∧ ¬(a ∧ b) → a ⊕ b`; принимает замену только при `|cone′| < |cone|`; бюджет `≤ 64` переписываний, горячие блоки первыми |
| `opt_egraph*.rs` | ограниченная e-graph сатурация и извлечение | классы `find`; `x+0=x`, `x−0=x`, `x−x=0`, `(x+y)−x=y`, `x·1=x`, `x·0=0`, `x∧x=x`, `x⊕x=0`, `¬¬x=x`; `cost(Bin)=1+c_l+c_r`; `≤ 64` переписываний (`+8` лёгких после bilinear), `≤ 256` слияний, `≤ 256` узлов | убирает цепочки тождеств и дубликаты, выбирает минимальную форму слайса |
| `opt_tropical.rs`, `opt_tropical_select.rs` | тропические полукольца `(ℤ∪{∞}, min, +)` и `(ℤ∪{−∞}, max, +)` для `min_i64`/`max_i64` | `⊕(x,x)=x`; `min(x,max(x,y))=x`, `max(x,min(x,y))=x`; `Select(cmp(a,b),a,b) → min`/`max`; свёртка констант; повтор `⊕(x,y)` → предыдущий dest | устраняет повторные вызовы и лишние вычисления; блоки с atomic/fence/mutex/futex/pause пропускаются; `≤ 8` переписываний |
| `opt_conv_fft*.rs` | матчер 4-точечной циклической свёртки/корреляции над 8 листьями (`±2²²`) | 16 произведений → 5: `p0=fa0·fb0`, `p2=fa2·fb2`, `m1=e1·f1`, `m2=o1·g1`, `m3=(e1+o1)(f1+g1)`; выходы `(u ± 2·pr/pi) >> 2`; `≤ 2` переписывания | заменяет 16 умножений на 5 при точном совпадении семейства; численно проверено на 24 входах |
| `opt_dual_numbers.rs`, `opt_counts.rs` | правила дуальных чисел (`ε²=0`) для пар произведений | `x·0=0`; `xy+yx=2p`; `xy+zw=r+zw` при более раннем `r=xy` | удаляет дублирующие и нулевые умножения |

If-conversion (`opt_select_view.rs`) сворачивает короткие ромбы с ветвями до
6 простых инструкций, `opt_if_convert.rs` — чистые `if/else` внутри циклов с
бюджетом до 16 инструкций, а `opt_parity.rs` заменяет `x % 2^k == 0`/`!= 0`
на `x & (2^k-1)` для `i64`. В том числе бриллианты с общим пустым `else`-блоком
(выбор минимума из двух кандидатов), но не трогает ромбы, содержащие
сравнение значения типа `i8`/`u8` с константой: ветвление по байту остаётся
условным переходом и не превращается в лишнюю ALU-нагрузку (`select`/CMOV).
На x86_64 бэкенд передаёт clang `-mllvm -x86-cmov-converter-threshold=20`,
чтобы `select` в горячих циклах оставался CMOV. Заголовки циклов
получают `llvm.loop.align` на 64 байта, чтобы стабилизировать DSB/uop-cache.
LLVM-рантайм получает `alwaysinline` и `memory(...)` для
`MemRead*`/`MemWrite*`/`MemSet`/`MemCopy` и `alwaysinline` для
`MemAlloc*`; пользовательские и несекретные функции используют общий набор
`#2` с `target-features="+avx2,+bmi2,+popcnt,+aes"`, поэтому чтения памяти
инлайнятся в горячие циклы. Повороты (`emit_rotate.rs`) при доказанном
32-битном диапазоне значения (в том числе после загрузки из локального
слота, чьи записи маскированы; анализ `opt_slot_range.rs`) выражаются
через `trunc` + `llvm.fshl.i32` (один `rol`/`rorx` вместо пары сдвигов),
а вне диапазона — одним 64-битным `ashr/shl/or`; `sha256_rotr` маскирует
вход до 32 бит.

Порядок проходов в `optimize_function_core`:

```text
simplify_anf → reduce_superopt → reduce_egraph → reduce_conv_fft →
reduce_dual_products → reduce_bilinear
```

Тяжёлых внешних решателей нет: SAT-синтез перебирает таблицы истинности
для `≤ 3` переменных, e-graph и свёртка ограничены сверху, а FFT-матчер
проверяет только локальные сайты умножений/сложений. Формулы и границы
применимости — в [docs/FORMAL.md](docs/FORMAL.md), §8.8.1.

## 8.1. Математические основы

Весь компилятор и рантайм B-Plus формулируются как конечные математические
системы; ниже — полные формулы, на которых держатся анализ, оптимизации и
кодогенерация.

**Состояние и семантика.** Состояние выполнения —
`σ = (ρ, m, p)`, где `ρ : Var ⇀ ℤ_{2^64}` (локальные vreg-ы), `m : Addr ⇀ ℤ_{2^64}`
(память), `p` — счётчик инструкций. Для инструкции `i`:
`⟦i⟧ : State ⇀ State`, для выражения `e`: `⟦e⟧_σ ∈ ℤ_{2^64}`.
Трасса программы `P`:
`run(P, input) = ω ⟺ ⟨P, m₀(input)⟩ →* ⟨v, m⟩ ∧ ω = obs(m)`.
Замена `l → r` законна, если

```text
∀σ: σ ⊨ P  ⇒  ⟦l⟧_σ = ⟦r⟧_σ   (или ⟦l⟧_σ = ⊥ ∧ ⟦r⟧_σ = ⊥)
```

и проверяется `verify_program` на MIR после каждого прохода. Для
целочисленной арифметики все операции считаются в кольце `ℤ_{2^64}`;
`i64`-сравнения и `min_i64`/`max_i64` интерпретируются в знаковом
`[-2^63, 2^63-1]`, а `nsw`/`nuw`/`inbounds` выдаются только при доказанном
отсутствии переполнения/выхода за границы.

**Абстрактная интерпретация и интервалы.** Интервальный домен

```text
I^♯ = { [lo, hi] | lo, hi ∈ ℤ ∪ {−∞, +∞}, lo ≤ hi },
γ([lo, hi]) = { x ∈ ℤ | lo ≤ x ≤ hi },
α(S) = [min S, max S],   S ≠ ∅,
x ∈ γ(I^♯)  ⇔  α^{∘}(γ(I^♯)) ⊑ I^♯.
```

Трансферы (с насыщением на границах типа):

```text
[lo₁,hi₁] + [lo₂,hi₂] = [lo₁+lo₂, hi₁+hi₂]
[lo₁,hi₁] − [lo₂,hi₂] = [lo₁−hi₂, hi₁−lo₂]
min([lo₁,hi₁],[lo₂,hi₂]) = [min(lo₁,lo₂), min(hi₁,hi₂)]
max([lo₁,hi₁],[lo₂,hi₂]) = [max(lo₁,lo₂), max(hi₁,hi₂)]
[lo,hi] & [lo',hi'] ⊆ [0, min(hi,hi')]  (для неотрицательных операндов)
x % 2^k = 0  ⇒  x = 2^k·q  (q — целое)
```

Для слотов и возвратов используется неподвижная точка `lfp` монотонного
оператора:
`F(X) = X ∪ ⋃_{b} transfer_b(X)`; сходимость гарантирована конечной
высотой домена. KnownBits-анализ хранит пары `(known_zero, known_one)` и
выводит маски:

```text
z(x & y) = z(x) ∪ z(y),   o(x & y) = o(x) ∩ o(y)
z(x | y) = z(x) ∩ z(y),   o(x | y) = o(x) ∪ o(y)
z(x ^ y) = (z(x)∩z(y)) ∪ (o(x)∩o(y))
o(x ^ y) = (z(x)∩o(y)) ∪ (o(x)∩z(y))
```

**Потоки данных и специализация.** Для программы строится
`C_f : VReg ⇀ ℤ_{2^64}` как неподвижная точка правил
`Const(c) ↦ c`, `Copy(x) ↦ C_f(x)`, `Unary/Binary/Cast/Select` — покомпонентно.
Сигнатура сайта вызова:

```text
σ = (f, [c₁,…,cₙ]),   cᵢ = C_f(aᵢ)  или  ⊥
f_σ: params pᵢ с cᵢ ≠ ⊥ заменяются на Const(cᵢ)
⟦f_σ⟧(a) = ⟦f⟧(a[c/p])    (лемма о специализации)
```

Бюджеты: `≤ 32` вариантов и `≤ 512` функций; варианты с `secret`,
`main`, builtin или экранированным `FuncAddr` не создаются.

**Тропические полукольца.** Для `min_i64`/`max_i64`:

```text
(ℤ ∪ {+∞}, ⊕=min, ⊗=+) :  x⊕x = x,  x⊗(+∞) = +∞,  x⊗0 = x
(ℤ ∪ {−∞}, ⊕=max, ⊗=+) :  x⊕x = x,  x⊗(−∞) = −∞,  x⊗0 = x
min(x, max(x,y)) = x,    max(x, min(x,y)) = x
Select(cmp(a,b), a, b) → min(a,b) / max(a,b)
```

**E-graph и стоимость.** Классы эквивалентности задаются отношением
`≡`, порождённым переписываниями `R`; насыщение —
`E_{k+1} = close(E_k ∪ R(E_k))`, `find(e) = root(e)`. Извлечение
минимальной формы:

```text
cost(Const) = cost(Var) = 0,   cost(Mul) = 2,   cost(др. Binary) = 1
cost(node) = cost(op) + Σ cost(child)
e* = argmin_{e ≡ e₀} cost(e)
```

Принимается только строгое уменьшение `slice_cost(new) < slice_cost(old)`;
пределы: `≤ 64` переписываний, `≤ 256` слияний и узлов.

**SAT/CEGIS-супероптимизация.** Для конуса `e` от `k ≤ 3` входов:

```text
sig(e) = Σ_{a ∈ {0,1}^k} [e(a)=1] · 2^{idx(a)}
C ← synth(sig(S), max_cost)
M ← M ∪ { row(sig(C) ⊕ sig(S)) }   (контрпример)
S ← S ∧ (sig(e) = sig(S[src]))
```

Кандидат `C` принимается при `sig(C) = sig(S)` и `|cone(C)| < |cone(S)|`;
`≤ 12` раундов, `≤ 64` переписываний, кэш
`(target, k, max_cost) → expr`.

**Полиэдральная модель.** Доступы к массивам в гнезде циклов имеют вид
`a_k·i + b_k`; зависимость — целочисленное решение

```text
A·i − A'·i' = c,   i, i' ∈ ℤ^d,   i ≥ 0, i' ≥ 0
θ(i) = c·i + c₀   (аффинное расписание)
легальность:  ∀i,i': (i → i') ⇒ θ(i) ≤ θ(i')
```

Кандидат на fusion/tile/skew/interchange принимается, если все
зависимости сохраняют знак `θ`, границы гнезда доказаны, а число
инструкций/доступов не превышает бюджет (`≤ 2048` инструкций,
`≤ 256` обращений к памяти); иначе планировщик завершается за `0` мс.
Tile-размеры выбираются каскадом 3D/5D/7D по функции стоимости
`T = min(workers, units)·lanes·bandwidth`,
`box = units·max(8, bytes_per_unit)+64`,
`compute = ⌈box/T⌉`,
`cost = compute + phases·workers + [nodes>1]·⌈compute/32⌉`.

**SoA-раскладка.** Для слота `S` размера `bytes` и масштаба `s > 0`
(`count = bytes/s ≥ 2`) поля `(w_k, tail_k)` упаковываются с выравниванием:

```text
a₀ = 0,   a_k = ⌈(a_{k−1} + w_{k−1}) / w_k⌉ · w_k
base + index·s + tail_k   ↦   base + index·w_k + a_k + tail_k
инвариант: [i·w_k+a_k, i·w_k+a_k+w_k) ↔ [i·s+tail_k, i·s+tail_k+w_k)
пролога: ZeroRanges ⊇ [0, bytes)  до любого живого чтения
```

**Гетерогенная стоимость и планирование.**

```text
T = min(workers, units)·lanes·bandwidth
box = units·max(8, bytes_per_unit) + 64
compute = ⌈box / T⌉
cost = compute + phases·workers + [nodes > 1]·⌈compute / 32⌉
phases = 2  или  2·depth (wavefront)
```

План выбирает минимум `cost` по `{CPU, SIMD, GPU(BPC_GPU_LANES)}`;
полуинтервалы `[start, start+len)` образуют разбиение `[0, units)`,
`≤ 4·workers` чанков, распределённых по NUMA-узлам пропорционально
процессорам и по воркерам round-robin.

**Кодогенерация и образ.**

```text
Win64: arg₁=rcx, arg₂=rdx, arg₃=r8, arg₄=r9,
       arg_{k>4} = [rsp + 32 + 8(k−5)]
SysV:  arg₁=rdi, arg₂=rsi, arg₃=rdx, arg₄=rcx, arg₅=r8, arg₆=r9,
       arg_{k>6} = [rsp + 8(k−7)]
Image = Header ⊕ Code ⊕ Data ⊕ Imports ⊕ Reloc?
entry_PE  = base_PE  + 0x1000 + entry_offset   (base_PE = 0x140000000)
entry_ELF = base_ELF + 0x100  + entry_offset   (base_ELF = 0x400000)
```

**Эмпирическая проверка.** `cargo test --workspace` — все тесты зелёные,
E2E Windows — `82/82` (включая `tls`), `tls` на release-компиляторе
`bpc run examples/tls.bplus --release --backend llvm` компилируется и
выдаёт эталонный вывод за ~12 с (debug-компилятор — ~20 с); подробные
таблицы и границы применимости — в [docs/FORMAL.md](docs/FORMAL.md).

## 9. Структура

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
  bpc-services      детерминированные сервисы: часы, ФС, RNG, сеть, stdio
  bpc-lsp           языковой сервер LSP 2.0
  bpc-mcp-host      MCP-хост для агентов
  bpc-mem-mcp       MCP-сервер памяти 7D vault
  bpc-vault         7D vault: индексы, BM25, бит-планы
  bpc-synth         e-graph, аксиомы, доказательный синтез
  bpc-verify        7-осевая верификация и дифференциальные кампании
  bpc-neuro         SNN (сеть Anastasia, 1.07 млрд параметров), 7D-состояние, нейро-агент
examples/           примеры .bplus
std/                стандартная библиотека
tests/e2e/          E2E-кейсы и раннер
tests/lessons/      регрессии на коды ошибок
docs/               документация
AGENTS/             документация для разработчиков
```

## 10. Лицензия

MIT. См. [LICENSE](LICENSE).

---

# B-Plus — language and `bpc` compiler

**B-Plus** is a compiled systems language with its own syntax
(`state`/`on`/`entry`/`pipeline`, explicit types, static checking) and a
formal model. The canonical notation is the mathematical syntax: `when`
expressions, the `~>` pipeline, `guard ... else`, static ranges `i64[0..N]`,
contracts `requires`/`ensures`/`decreases`, `#[total]`, view structs
`field Name : Bytes<N>`, vectors `u8x16`/`BitPlane<N>`, and `state` automata
with `timeout` and `final state`. The language name is written **B-Plus**
(not `B+`); sources are `.bplus`. `bpc` (`0.0.0.10`)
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
PE imports: 60 = 38 (kernel32) + 3 (kernelbase) + 19 (ws2_32)
DESCRIPTOR_SIZE = 80, IAT_SIZE = 60 · 8 = 480 bytes
```

No mechanical formal proof exists; the limits are listed in
[docs/FORMAL.md](docs/FORMAL.md), §9. Empirical baseline: 1187 workspace tests;
E2E 82 on Windows and 79 on the Linux target (release `bpc` binary);
benchmarks (B-Plus/Rust by min, 34 tasks, 2027-01-02 15:18, 5 runs after
2 warm-ups): const_modulo 0.45, simd_hashmap 0.55, loop_sum 0.57,
mpmc_pipeline 0.59, fib 0.61, regex_dfa 0.61, nbody 0.62, matmul 0.63,
chacha20 0.67, lz_compress 0.70, sieve 0.72, varint_decode 0.72, sort 0.73,
sobel_blur_simd 0.84, byte_scan 0.89, xorshift_chain 0.89, hash_probe 0.90,
parallel_reduce 0.91, http_json_serde 0.92, conv2d_stencil 0.93,
arena_tree 0.94, collatz 0.97, raytrace_bvh 0.98, sum_xorshift 0.98,
branch_heavy 0.99, branchless_filter 0.99, matmul_large 0.99; slower on
mixed_pipeline 1.07, astar_grid 1.12, sha256_blocks 1.40, json_scan 1.62,
field_stream 3.49 and neuro_tokens 6.55.
B-Plus peak memory is lower on all 34 tasks (0.70-0.95x); 16 buffer pairs
do exactly 1 allocation and 0 reallocations per side, 18 compute-only pairs
do 0 allocations. The GPU row for neuro_tokens is unavailable (checksum
mismatch 90239850 vs 4097375674)
([benchmarks/RESULTS.md](benchmarks/RESULTS.md),
[docs/BENCHMARKS.md](docs/BENCHMARKS.md)).

A personal note from the project author. I know B-Plus is slower than Rust on
some benchmarks (`neuro_tokens`, `field_stream`, `json_scan`, `sha256_blocks`,
`astar_grid`, `mixed_pipeline`). Please forgive me: I am doing my best to
develop the language and bring it to stable numbers instead of hiding the
losses. Please do not immediately say the language is terrible — thank you.

## Mathematical syntax (canonical)

`when` is an expression whose `_` arm is mandatory (`E0335`), `~>` is a
left-associative pipeline (`x ~> f(a)` = `f(x, a)`), `guard ... else` exits
early on a precondition:

```bplus
fn double(x: i64) -> i64 { return x * 2 }
fn add(a: i64, b: i64) -> i64 { return a + b }

fn pick(xs: [3]i64, i: i64) -> i64 {
    guard (i >= 0 && i < len(xs)) else { return -1 }
    return xs[i]
}

fn main() {
    let a: i64 = pick([10, 20, 30], 1) ~> double ~> add(3)
    let label: i64 = when {
        a < 0 => -1,
        a == 0 => 0,
        _ => 1,
    }
    print_i64(label)
}
```

Contracts `requires`/`ensures`, static ranges `i64[0..N]` (`[0, N)`), `pure`
and termination `#[total]`/`decreases` are checked by `bpc-strict`
(`E0511`/`E0512`):

```bplus
fn make(x: i64) -> i64 requires(x >= 0) ensures(result >= 0) {
    if x < 0 { return 0 }
    return x
}

pure fn add(a: i64[0..100], b: i64[0..100]) -> i64[0..200] {
    return a + b
}

#[total]
fn countdown(n: i64[0..100]) -> i64[0..100] decreases(n) {
    guard n > 0 else { return 0 }
    return countdown(n - 1)
}
```

Memory as a byte model (`field Name : Bytes<N>`, `view`) and vectors as
tuples (`u8x16`, `BitPlane<N>`):

```bplus
field Header : Bytes<8> {
    kind: u16 @ 0
    len: u16 @ 2
    payload: u32 @ 4
}

fn total(header: view Header) -> i64 {
    return ((*header).kind as i64) + ((*header).payload as i64)
}

fn blend(a: u8x16, b: u8x16) -> u8x16 {
    return (a + b) ^ (a & b)
}
```

State machines: `timeout(ms) -> State` (`1..=600000`, else `E0467`) and
terminal `final state` (`E0454`–`E0459`):

```bplus
state Wait {
    timeout(5) -> Ready { print("timeout") }
}

state Ready {
    entry { print("ready") }
    always -> Done
}

final state Done {
    entry { print("done") }
}
```

Bare metal: `asm!`, `mmio_*`, `#[stack_limit(N)]`, `--freestanding`. The old
C-like syntax (imperative `while`/`let mut`, examples without `when`, `~>`,
static ranges, contracts, view structs and vectors) is archived in the branch
[`archive/c-like-syntax`](https://gitlab.com/bylka2W/B-Plus/-/tree/archive/c-like-syntax)
and labelled there as the archive
([ARCHIVE.md](https://gitlab.com/bylka2W/B-Plus/-/blob/archive/c-like-syntax/ARCHIVE.md)).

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
| `when` | `when { cond => value, _ => value }` expression, `_` arm required (`E0335`) | `match` expression |
| Pipeline | `x ~> f(a)` = `f(x, a)`, left-associative, below `\|\|` | none (methods, iterators) |
| Directives | `#[total]`, `decreases`, `requires`/`ensures`, `#[depth(N)]`, `#[stack_limit(N)]`, `#[hot_path]`, `#[secret]` | attributes, `where` clauses, `#[inline]` |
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
| Operators | fixed precedence, no overloading; `~>` pipeline below `\|\|` | overloading via `std::ops` |
| Diagnostics | 187 codes `E0xxx`, `bpc explain`, machine `fixes` | rustc / clippy |

## Bounded optimizer passes

`bpc-mir` includes five experimental MIR passes. Each is bounded by explicit
limits (instructions, vregs, rewrites) and covered by unit tests plus
VM/native/LLVM differential tests (`crates/bpc-cli/tests/advanced_optimizations.rs`).
A replacement `l → r` is accepted only when `⟦l⟧(σ) = ⟦r⟧(σ)` for every state
`σ` (or `P(σ) ⇒ ⟦l⟧(σ) = ⟦r⟧(σ)` under a proven precondition `P`).

| Module | Type | Formula / rule | What it achieves |
|---|---|---|---|
| `opt_sat.rs`, `opt_superopt*.rs` | SAT/CEGIS superoptimizer for bit cones (`i64`/`u64`) | `sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^a`, `k ≤ 3`; CEGIS `M ← M ∪ {row(sig(C) ⊕ sig(S))}`, `≤ 12` rounds; candidate cost `≤ 5`, cone `≤ 12` nodes; cache `(target, k, max_cost) → expr` | rewrites `(a ∨ b) ∧ ¬(a ∧ b) → a ⊕ b`; accepts only when `|cone′| < |cone|`; budget `≤ 64` rewrites, hot blocks first |
| `opt_egraph*.rs` | bounded e-graph saturation and extraction | `find` classes; `x+0=x`, `x−0=x`, `x−x=0`, `(x+y)−x=y`, `x·1=x`, `x·0=0`, `x∧x=x`, `x⊕x=0`, `¬¬x=x`; `cost(Bin)=1+c_l+c_r`; `≤ 64` rewrites (`+8` light after bilinear), `≤ 256` merges, `≤ 256` nodes | removes identity chains and duplicates, picks the cheapest slice form |
| `opt_tropical.rs`, `opt_tropical_select.rs` | tropical semirings `(ℤ∪{∞}, min, +)` and `(ℤ∪{−∞}, max, +)` for `min_i64`/`max_i64` | `⊕(x,x)=x`; `min(x,max(x,y))=x`, `max(x,min(x,y))=x`; `Select(cmp(a,b),a,b) → min`/`max`; constant folding; repeated `⊕(x,y)` → previous dest | removes repeated calls and redundant work; blocks with atomic/fence/mutex/futex/pause are skipped; `≤ 8` rewrites |
| `opt_conv_fft*.rs` | matcher for 4-point cyclic convolution/correlation over 8 leaves (`±2²²`) | 16 products → 5: `p0=fa0·fb0`, `p2=fa2·fb2`, `m1=e1·f1`, `m2=o1·g1`, `m3=(e1+o1)(f1+g1)`; outputs `(u ± 2·pr/pi) >> 2`; `≤ 2` rewrites | replaces 16 multiplications by 5 on an exact family match; numerically checked on 24 inputs |
| `opt_dual_numbers.rs`, `opt_counts.rs` | dual-number rules (`ε²=0`) for product pairs | `x·0=0`; `xy+yx=2p`; `xy+zw=r+zw` when earlier `r=xy` | removes duplicate and zero products |

Pass order in `optimize_function_core`:

```text
simplify_anf → reduce_superopt → reduce_egraph → reduce_conv_fft →
reduce_dual_products → reduce_bilinear
```

There are no heavy external solvers: SAT synthesis enumerates truth tables
over `≤ 3` variables, e-graph work and convolution matching are capped, and
the FFT matcher inspects only local multiply/add sites. Formulas and limits
are in [docs/FORMAL.md](docs/FORMAL.md), §8.8.1.

## Mathematical foundations

The compiler is a set of finite mathematical systems; the full formulas are:

**Semantics.** A state is `σ = (ρ, m, p)` with registers `ρ : Var ⇀ ℤ_{2^64}`,
memory `m : Addr ⇀ ℤ_{2^64}`, and a program counter `p`. Each instruction is a
partial map `⟦i⟧ : State ⇀ State`; an expression is `⟦e⟧_σ ∈ ℤ_{2^64}`. A rewrite
`l → r` is legal only if

```text
∀σ: σ ⊨ P  ⇒  ⟦l⟧_σ = ⟦r⟧_σ   (or both are ⊥ on the guarded path)
```

and `verify_program` checks every MIR pass. Integer arithmetic is in the ring
`ℤ_{2^64}`; `min_i64`/`max_i64` use signed `[-2^63, 2^63-1]`, while
`nsw`/`nuw`/`inbounds` are emitted only when overflow or out-of-bounds is proven
impossible.

**Abstract interpretation and intervals.** The interval domain is

```text
I^♯ = { [lo, hi] | lo, hi ∈ ℤ ∪ {−∞, +∞}, lo ≤ hi }
γ([lo, hi]) = { x ∈ ℤ | lo ≤ x ≤ hi }
α(S) = [min S, max S]  (S ≠ ∅),   x ∈ γ(I^♯) ⇔ α^{∘}(γ(I^♯)) ⊑ I^♯
[lo₁,hi₁]+[lo₂,hi₂] = [lo₁+lo₂, hi₁+hi₂]
[lo₁,hi₁]−[lo₂,hi₂] = [lo₁−hi₂, hi₁−lo₂]
min([lo₁,hi₁],[lo₂,hi₂]) = [min(lo₁,lo₂), min(hi₁,hi₂)]
max([lo₁,hi₁],[lo₂,hi₂]) = [max(lo₁,lo₂), max(hi₁,hi₂)]
```

The fixed point is `lfp(F)` where `F(X) = X ∪ ⋃_b transfer_b(X)`.
KnownBits computes `(known_zero, known_one)` with
`z(x&y)=z(x)∪z(y)`, `o(x&y)=o(x)∩o(y)`,
`z(x|y)=z(x)∩z(y)`, `o(x|y)=o(x)∪o(y)`,
`z(x^y)=(z(x)∩z(y))∪(o(x)∩o(y))`,
`o(x^y)=(z(x)∩o(y))∪(o(x)∩z(y))`.

**Whole-program dataflow and specialization.** `C_f : VReg ⇀ ℤ_{2^64}` is the
least fixed point of `Const(c) ↦ c`, `Copy(x) ↦ C_f(x)` and componentwise
unary/binary/cast/select rules. For a call site:
`σ = (f, [c₁,…,cₙ])`, `cᵢ = C_f(aᵢ)` or `⊥`;
`f_σ` substitutes `Const(cᵢ)` for constant parameters, with
`⟦f_σ⟧(a) = ⟦f⟧(a[c/p])`. Limits: `≤ 32` variants, `≤ 512` functions.

**Tropical semirings.**

```text
(ℤ ∪ {+∞}, ⊕=min, ⊗=+): x⊕x=x, x⊗(+∞)=+∞, x⊗0=x
(ℤ ∪ {−∞}, ⊕=max, ⊗=+): x⊕x=x, x⊗(−∞)=−∞, x⊗0=x
min(x, max(x,y)) = x,  max(x, min(x,y)) = x
Select(cmp(a,b), a, b) → min(a,b) / max(a,b)
```

**E-graphs.** Saturation closes classes under rewrites:
`E_{k+1} = close(E_k ∪ R(E_k))`, `find(e) = root(e)`. Extraction minimizes

```text
cost(Const)=cost(Var)=0, cost(Mul)=2, cost(other Binary)=1
cost(node)=cost(op)+Σ cost(child),  e* = argmin_{e≡e₀} cost(e)
```

with `slice_cost(new) < slice_cost(old)`, `≤ 64` rewrites, `≤ 256` merges/nodes.

**SAT/CEGIS superoptimization.** For `k ≤ 3` inputs:

```text
sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^{idx(a)}
C ← synth(sig(S), max_cost),  M ← M ∪ {row(sig(C) ⊕ sig(S))}
```

Accept only if `sig(C)=sig(S)`, `|cone(C)| < |cone(S)|`; `≤ 12` rounds,
`≤ 64` rewrites.

**Polyhedral model.** Array accesses are `a_k·i + b_k`; dependencies solve
`A·i − A'·i' = c`, `i,i' ∈ ℤ^d`; an affine schedule `θ(i)=c·i+c₀` is legal iff
`∀i,i': (i→i') ⇒ θ(i) ≤ θ(i')`. Fusion/tiling/skew/interchange are accepted
only when all dependence signs are preserved and budgets hold (`≤ 2048`
instructions, `≤ 256` memory accesses), otherwise the planner bails out in
`0 ms`.

**SoA layout.** For slot `S` of `bytes` bytes and stride `s > 0`
(`count = bytes/s ≥ 2`):

```text
a₀ = 0, a_k = ⌈(a_{k−1}+w_{k−1})/w_k⌉·w_k
base + index·s + tail_k  ↦  base + index·w_k + a_k + tail_k
[i·w_k+a_k, i·w_k+a_k+w_k) ↔ [i·s+tail_k, i·s+tail_k+w_k)
ZeroRanges ⊇ [0, bytes) before any live read
```

**Heterogeneous planning.**

```text
T = min(workers, units)·lanes·bandwidth
box = units·max(8, bytes_per_unit) + 64
compute = ⌈box/T⌉
cost = compute + phases·workers + [nodes>1]·⌈compute/32⌉
phases = 2 or 2·depth (wavefront)
```

Choose the minimum over `{CPU, SIMD, GPU(BPC_GPU_LANES)}`; work `[0, units)`
is partitioned into `≤ 4·workers` contiguous half-open chunks distributed over
NUMA nodes and workers round-robin.

**Code generation and images.**

```text
Win64: arg₁=rcx, arg₂=rdx, arg₃=r8, arg₄=r9, arg_{k>4}=[rsp+32+8(k−5)]
SysV:  arg₁=rdi, arg₂=rsi, arg₃=rdx, arg₄=rcx, arg₅=r8, arg₆=r9,
       arg_{k>6}=[rsp+8(k−7)]
Image = Header ⊕ Code ⊕ Data ⊕ Imports ⊕ Reloc?
entry_PE  = base_PE  + 0x1000 + entry_offset  (base_PE = 0x140000000)
entry_ELF = base_ELF + 0x100  + entry_offset  (base_ELF = 0x400000)
```

Verification: `cargo test --workspace` green, E2E Windows `82/82` (including
`tls`), `tls.bplus` compiles and matches expected output in ~12 s with the
release compiler (`--release --backend llvm`) and ~20 s with the debug
compiler. Details and applicability limits are in
[docs/FORMAL.md](docs/FORMAL.md).

## Build (Windows)

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

On Linux use plain `cargo`. Test commands and docs links are the same as in
the Russian section above; the E2E runner keeps scratch files in
`target/e2e-tmp`.

## Git workflow (development and publishing)

GitLab is the primary repository (source of truth); GitHub is a secondary
mirror. Remotes: `origin` = `https://gitlab.com/bylka2W/B-Plus.git` (main
branch `main` or `feat/<name>` merged into `main`), `github` =
`https://github.com/TSSbylka2W/B-Plus.git`. Push to GitLab first, then mirror:
`git push origin main && git push github main`. Commit identity: always
`user.name = "bylka2W"` with the email bound to that GitLab account (read it
with `git config --get user.email`; it is not published in the docs); the
GitHub profile name `TSSbylka2W` uses the same email; never store tokens or
keys in the repository. Before every push run `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
and the E2E suites for Windows and `-Target linux`.

## License

MIT. See [LICENSE](LICENSE).
