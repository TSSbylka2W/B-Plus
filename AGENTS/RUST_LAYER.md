# Rust-слой: строгость поверх скорости

Решение проекта: **Zig — для скорости, Rust — для строгости, B+ — для
пользователя.** Три языка делят обязанности, а не дублируют друг друга.

## Роли языков

| Язык | Где работает | Задача | Строгость |
|------|--------------|--------|-----------|
| **B+** | код пользователя | Python-синтаксис, скорость C, строгость Rust | максимальная на уровне языка |
| **Zig** | `zig/src/` | кодоген, регистры, объектные файлы, линкеры, рантаймы | прагматичная, без фанатизма |
| **Rust** | `rust/` (план) | драйвер, проверка типов, borrow checker, диагностика, обёртка ошибок | максимальная |

Ключевая мысль: **Zig не обязан быть максимально строгим.** Его дело —
быстро и предсказуемо выдавать машинный код и байты объектных файлов.
Строгость, которая ловит ошибки до кодогена, живёт в Rust.

## Что переходит в Rust

### 1. Драйвер компилятора

- разбор аргументов CLI;
- выбор цели (`windows` / `linux`);
- порядок стадий;
- кэш и инкрементальность;
- запуск собранной программы;
- коды возврата.

### 2. Проверка типов и владения

- типы и вывод типов;
- проверка `let`/`mut`;
- ownership и borrowing (подмножество Rust);
- проверка `match` на исчерпываемость;
- проверка `Result`/`?`;
- проверка `unsafe`-границ.

### 3. Диагностика

- спаны, метки, заметки;
- форматирование в терминал;
- JSON-вывод для редакторов;
- коды ошибок;
- «что делать» в сообщении.

### 4. Обёртка ошибок

Все вызовы Zig-ядра проходят через один слой:

```
Zig: bpc_status (i32) + out-параметры
        │
        ▼
Rust: bpc-sys (raw, unsafe)
        │
        ▼
Rust: bpc-core (safe API, Result<T, BpcError>)
        │
        ▼
Rust: bpc-cli (пользовательские сообщения)
```

Пользователь никогда не видит сырых кодов и `panic`. Он видит:

```
error[E0142]: cannot move out of borrowed value
  --> examples/lock.b+:12:9
   |
12 |     consume(state)
   |             ^^^^^ value is borrowed here
   |
   = help: clone the value or take it by reference
```

## Диагностика для ИИ-агентов

Ядро проектируется не для людей, а для агентов. Человеческий текст — один из
рендеров. Источник правды — структурированная диагностика.

- Zig возвращает код, стадию, байтовые границы и параметры.
- `bpc-sys` превращает это в `#[repr(C)]`-структуры.
- `bpc-core::Diagnostic` валидирует полноту и сериализуется в JSON.
- `bpc-cli` умеет `human`, `agent` (JSON Lines) и `json` (один объект).

Обязательные поля диагностики: `id`, `severity`, `stage`, `message`, `file`,
`span`, `expected`, `found`, `help`, `fixes`, `related`, `docs`.
Спаны — байтовые, порядок — детерминированный, каскады — запрещены.

Полная спецификация: [AI_ERRORS.md](AI_ERRORS.md).
Схемы: [schemas/](schemas/).
Каталог кодов: [ERROR_CODES.md](ERROR_CODES.md).

## Что остаётся в Zig

| Компонент | Почему Zig |
|-----------|------------|
| x64 isel | нужен полный контроль над инструкциями |
| regalloc | скорость и предсказуемость |
| frame layout | точный контроль стека |
| encoder | байты без накладных расходов |
| COFF/ELF эмиттеры | прямая запись структур |
| PE/ELF линкеры | парсинг байтов без GC |
| Windows/Linux рантаймы | freestanding, syscall'ы |
| PLAN runtime | низкоуровневый event loop |

Zig-код может использовать `@setRuntimeSafety(false)`, указатели, `asm`,
`unreachable` — там, где это оправдано. Это не «грязный» код, это
скоростной слой с чётким контрактом.

## C ABI между Rust и Zig

Граница — только C ABI. Никаких Rust-типов в Zig и наоборот.

### Статусы

```c
typedef enum bpc_status {
    BPC_OK = 0,
    BPC_ERR_PARSE = 1,
    BPC_ERR_SEMA = 2,
    BPC_ERR_TYPE = 3,
    BPC_ERR_BORROW = 4,
    BPC_ERR_LOWER = 5,
    BPC_ERR_CODEGEN = 6,
    BPC_ERR_LINK = 7,
    BPC_ERR_IO = 8,
    BPC_ERR_INTERNAL = 9
} bpc_status;
```

### Ошибка

```c
typedef struct bpc_error {
    bpc_status code;
    uint32_t stage;
    uint32_t span_start;
    uint32_t span_end;
    const char* message;
    const char* help;
} bpc_error;

void bpc_error_free(bpc_error* err);
```

### Контракт

1. Zig никогда не разматывает стек через FFI: только коды возврата.
2. Rust не передаёт Zig владение своей памятью.
3. Строки передаются как `(ptr, len)` и живут на время вызова.
4. Буферы, выделенные Zig, освобождаются `bpc_*_free`.
5. `panic = "abort"` в release; на границе — `catch_unwind` в debug.
6. Все структуры — `#[repr(C)]`.
7. Один `unsafe`-крейт (`bpc-sys`), остальные крейты — `#![forbid(unsafe_code)]`.
8. `BpcError` создаётся только из `bpc_error`; никаких «голых» `i32` в
   публичном API.

### Пример безопасной обёртки

```rust
pub fn compile(request: &CompileRequest) -> Result<Artifact, BpcError> {
    let mut raw = ffi::BpcCompileRequest::from(request);
    let mut error = std::mem::MaybeUninit::<ffi::BpcError>::zeroed();
    let status = unsafe { ffi::bpc_compile(&mut raw, error.as_mut_ptr()) };
    if status == ffi::BPC_OK {
        Ok(Artifact::from_raw(raw.output))
    } else {
        Err(BpcError::from_raw(unsafe { error.assume_init() }))
    }
}
```

Правила:

- `unsafe` — только в `bpc-sys`;
- `unwrap`/`expect`/`panic!` — запрещены в продакшене;
- ошибки только через `Result`;
- `?` вместо ручных проверок;
- `#[deny(warnings)]` + `clippy::pedantic` в CI.

## Структура Rust-проекта (план)

```
rust/
├── Cargo.toml                  workspace
├── rust-toolchain.toml         зафиксированная версия stable
├── .cargo/config.toml          panic = abort, линковка с Zig-библиотекой
├── crates/
│   ├── bpc-sys/                сырые FFI-биндинги, единственный unsafe
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   ├── bpc-core/               безопасный API, BpcError, стадии
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── error.rs        обёртка ошибок
│   │       ├── session.rs      сессия компиляции
│   │       ├── request.rs      запрос на сборку
│   │       └── diagnostics.rs  рендер ошибок
│   ├── bpc-cli/                бинарник bpc
│   │   ├── Cargo.toml
│   │   └── src/main.rs
│   └── bpc-tests/              интеграционные тесты
│       ├── Cargo.toml
│       └── tests/
└── README.md
```

## Сборка

### Сейчас (Zig-only)

```powershell
cd C:\B-Plus\zig
..\.toolchain\zig\zig.exe build
```

### После появления Rust-слоя

```powershell
cd C:\B-Plus\zig
..\.toolchain\zig\zig.exe build lib        # libbpc.a / bpc.lib

cd C:\B-Plus\rust
cargo build --release
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

`build.ps1` получит задачи:

| Task | Действие |
|------|----------|
| `build-rust` | `zig build lib` + `cargo build --release` |
| `test-rust` | `cargo test` |
| `check-rust` | `cargo fmt --check` + `cargo clippy -D warnings` + `cargo test` |
| `check` | всё вышеперечисленное + E2E обеих платформ |

До готовности Rust-слоя задачи `*-rust` могут отсутствовать: сборка не
должна ломаться.

## Этапы миграции

| Этап | Что делаем | Результат |
|------|------------|-----------|
| R0 | документы, FFI-контракт, правила строгости | этот файл |
| R1 | `bpc-sys` + `bpc-core` + один вызов (`bpc_version`) | граница работает |
| R2 | драйвер и CLI на Rust, ядро на Zig | `bpc` — Rust-бинарник |
| R3 | проверка типов и владения в Rust | строгость B+ |
| R4 | диагностика и обёртка ошибок | человеческие сообщения |
| R5 | вывод старого Zig-CLI | одна точка входа |

Критерий завершения этапа: `build.ps1 check` зелёный, E2E обеих платформ
не изменился, старый и новый `bpc` дают одинаковый вывод.

## Правила для агентов

1. Не переписывать Zig-ядро на Rust «для красоты».
2. Не добавлять `unsafe` вне `bpc-sys`.
3. Не использовать `unwrap`, `expect`, `panic!` в продакшене.
4. Не пробрасывать `panic` через FFI.
5. Не менять C ABI без обновления обеих сторон и тестов.
6. Не тянуть crates, которые дублируют Zig-функциональность.
7. Новый код B+ сначала проверяется в Rust-слое, потом идёт в кодоген.
8. Комментариев в коде по-прежнему нет.

## Почему не «всё на Rust»

- Кодоген и линкеры требуют предсказуемой раскладки и ручной работы с
  байтами; Zig даёт это без накладных расходов.
- Rust-слой не должен знать, как кодируется `mov` или пишется PE-заголовок.
- Смена языка ядра — риск для уже зелёных E2E.
- Разделение обязанностей проще тестировать: Rust проверяет, Zig исполняет.

## Почему не «всё на Zig»

- Проверка владения и типов — это графовые алгоритмы с большим количеством
  ошибок; Rust-компилятор ловит их за нас.
- `Result` и `?` дают дисциплину обработки ошибок бесплатно.
- `clippy` и `rustfmt` задают единый стиль без ручных договорённостей.
- `#![forbid(unsafe_code)]` в проверяющем слое — сильная гарантия.

## Итог

```
B+   — язык пользователя: Python-синтаксис, строгость Rust, скорость C.
Zig  — мотор: кодоген, линкеры, рантаймы. Быстро и без лишней строгости.
Rust — руль и тормоза: типы, владение, диагностика, ошибки. Строго.
```

Такое разделение даёт максимум скорости там, где она нужна, и максимум
надёжности там, где ошибки дороже всего.
