# Roadmap

Цель: собственный синтаксис B-Plus (домены METAL/PLAN) и нативная
производительность x64.

## 1. Текущее состояние

`bpc 0.0.0.10` — Rust-workspace из 24 крейтов, edition 2024, исходники
`.bplus`. Конвейер:

```text
load → resolve → typecheck → strict → HIR → BIR → MIR
     → optimize → verify → native PE/ELF | LLVM IR
```

`--release` на host-цели использует `bpc-llvm` (`clang -O3 -march=native`)
при наличии `clang`, иначе откатывается на `bpc-backend`. Debug всегда
нативный.

Проверки:

- `cargo test --workspace` — 1187 тестов (листинг `-- --list`), 0 failed;
- `cargo clippy --workspace --all-targets -- -D warnings` — без
  предупреждений;
- `cargo fmt --all -- --check` — без расхождений;
- `tests/e2e/run.ps1` — Windows: 82/82; `-Target linux` — 79/79 (3
  Windows-only пропущены; ELF на Windows-хосте проверяются структурно;
  2 LLVM-кейса без `clang` в `PATH` — по маркерам IR; freestanding — по
  ELF/flat-структуре);
- 187 активных кодов диагностик, покрытых `bpc explain` и
  `AGENTS/ERROR_CODES.md`.

## 2. Definition of done

- [x] Rust-компилятор собирается одной командой Cargo на Windows и Linux;
- [x] unit-тесты, clippy и E2E зелёные;
- [x] нет жёстко прописанных путей (линкер, SDK, тулчейн);
- [x] версия `0.0.0.10`, есть `CHANGELOG.md` и `bpc --version`;
- [x] каждая описанная конструкция работает или помечена WIP;
- [x] спека языка, примеры, уроки диагностик, формальная модель и бенчмарки;
- [x] `bpc doctor` проходит;
- [ ] финальный релиз `1.0.0`.

## 3. Вехи

| Веха | Содержание | Статус |
|------|------------|--------|
| P0. Воспроизводимая сборка | Cargo workspace, встроенные рантаймы, `.gitignore` | ✅ |
| P1. Тесты | unit-тесты крейтов, E2E Windows/Linux, уроки, `bpc doctor` | ✅ |
| P2. METAL до уровня C | типы, структуры, массивы, срезы, указатели, ссылки, касты | ✅ |
| P3. PLAN | `state`, guard'ы, тела переходов, `Self`, `exit`, `always`, stdin | ✅ |
| P4. Поставка | нативный PE/ELF writer, semver, CHANGELOG, `bpc dll` | 🟡 |
| P5. Эргономика | `import`, stdlib, `bpc fmt`, `bpc fix`, `bpc explain`, диагностика | ✅ |
| P6. Строгость и оптимизации | диапазоны, `#[total]`, контракты, эффекты, трейты, LLVM IR | ✅ |

## 4. Реализовано (Rust-эпоха)

- **Модули.** `.bplus`, `import` с дедупликацией и защитой от циклов,
  непересекающиеся сдвинутые спаны.
- **PLAN.** `state`: переходы по событиям, guard-цепочки, `entry`/`exit`,
  тела переходов, `Self`, `always`, `fire stdin`, переменные состояния между
  `fire`, `final state`; графовые проверки `E0454`–`E0459`; `timeout(ms) ->
  State` с проверкой диапазона (`E0467`).
- **GPU.** `pipeline`: ресурсы и проходы, `bpc hlsl`, проверки `#[no_alloc]`
  и бюджета стека (`E0513`, `E0426`), раскладка (`E0325`–`E0327`).
- **Строгий чекер.** Исчерпываемость `match`, доказываемые границы, деление,
  потоки, сеть, возможности, секреты, линейные ресурсы, `#[must_use]`,
  `#![forbid(unsafe)]`, контракты, эффекты.
- **Диапазоны и завершаемость.** Статические диапазоны `i64[0..N]`,
  символьные границы, `N + C`/`N - C`, реляционные связи (`if a < b`),
  автоматический вывод линейных `decreases` в `#[total]`.
- **Язык.** `comptime`, `defer`, обобщения, const generics, трейты и
  inline-ограничения, `#[derive(Clone, Eq, Debug)]`, замыкания без кучи
  (включая `move`-снимки), `?`, `comptime fn`.
- **Память.** Арены `Arena<N>` с проверкой побега указателей и бюджета;
  `view struct`/`*View` с заморозкой источника; borrow checker `&`/`&mut`
  (`E0333`, `E0334`); layout-атрибуты `#[repr(C)]`/`#[packed]`/`#[align(N)]`;
  big-endian типы; `sizeof`/`alignof`; `field Name : Bytes<N>` с явными
  смещениями и `view`; `Bytes<N>`; `BitPlane<8..256>`; `when`-таблицы;
  оператор `~>` (`lhs ~> f(args)` → `f(lhs, args)`, приоритет ниже `||`).
- **Async.** `async fn`, `await expr`, `expr.await`; синтаксическая отметка
  точки ожидания, стирается при понижении; вне `async fn` — ошибка парсера;
  общего `Future`/планировщика нет; пример `examples/async_io.bplus`.
- **Диагностика.** 187 кодов, байтовые спаны, `help`, машинные `fixes`,
  `bpc explain` (human/json/agent), `bpc fix`, `BPC_DIAG_LOG`.
- **Кодогенерация.** Нативный x64 PE/ELF, `bpc dll`, LLVM IR
  (`bpc emit-llvm`, `--backend llvm`, `--release` через `bpc-llvm` с
  фолбэком), дампы `ir`/`hir`/`bir`/`cfg`/`dom`/`loops`, `bpc graph`
  (Mermaid/HTML + SVG для PLAN и pipeline).
- **Инструменты.** `bpc fmt`, `bpc test`, `bpc doctor`, `bpc graph`,
  `bpc llms`, `bpc init`, `bpc mcp`, тесты и уроки.
- **Стандартная библиотека.** `std/`: строки/векторы/итераторы, `arena`,
  `sync`, `mmio`, `crypto` (SHA-256, HMAC, base64, X25519,
  ChaCha20-Poly1305), `json`, `http`, `redis`, `pg`, `auth`, `tls` (TLS 1.3
  record и key-schedule helpers), `net`, `raw_net`, `packet`.
- **Безопасность сети и hot-path.** Taint сетевых данных (`E0460`), запрет
  секретов в сеть (`E0461`), `#[heap_budget]` (`E0462`), `NetLocal` для
  локальных эндпоинтов (`E0463`), secret branch/compare (`E0464`), одноразовые
  нонсы (`E0465`), `#[hot_path]`/`#[pin_core]` (`E0466`), SIMD-поиск/суммы и
  `monotonic_ms`, kernel-bypass `af_xdp_*`/`rio_*` с graceful `-1`.
- **Оптимизации.** Stream Fusion в MIR (слияние соседних counted-циклов
  `for i in S..E` с независимыми телами), polyhedral-проход (анализ
  зависимостей, fusion соседних гнёзд, 2D/3D tiling, interchange, skew
  треугольных циклов), произведение доменов интервал × сравнение по модулю ×
  KnownBits с ветвлением по доказанным предикатам, закрытые формулы линейных
  и квадратичных полиномиальных сумм, 4-полосное расщепление моноидных
  циклов, CMOV, AVX2/SSE2 runtime CPUID-dispatch для
  `mem_find_pattern`/`mem_checksum32` (`VPTEST` zero-skip, `vzeroupper`),
  LLVM-аннотации `fastcc`, `@llvm.assume`, `align 16`, `noalias`,
  `nounwind willreturn`; strength reduction степеней двойки и `magic.rs` для
  не-степенных делителей на нативном пути.
- **Сборка.** `bpc build` (как `run`, только запись образа); `bpc doctor`
  печатает строку `llvm:`.

## 5. Дальше (не входит в текущий срез)

- Полный TLS 1.3 handshake с проверкой сертификатов в `std/tls.bplus`
  (сейчас record/ClientHello и HKDF/expand-label).
- Реальные AF_XDP/RIO кольца и NIC-тесты на хостах с привилегиями; сейчас
  рантайм возвращает `-1` (graceful fallback), strict/capability/linearity
  правила и тесты готовы.
- Декларативный `bitstruct`/`net_header`, `#[total]`+`deadline_ms` для
  PLAN-машин, опциональный Linux seccomp.
- YMM tiling, masked tails и учёт регистрового давления для Stream Fusion;
  аппаратный SLP-векторный кодогенератор (сейчас 4-полосное расщепление
  моноидных циклов даёт скалярные независимые полосы, которые бэкенд может
  векторизовать), `VPSHUFB` lookup synthesis, `VPGATHERDD`, `POPCNT`/`PDEP`,
  `std/succinct.bplus`, `Bijection`, SIMD DFA; автопараллельный `~>`.
- Фиберы/зелёные потоки, единый сетевой поллер поверх IOCP/epoll/io_uring.
- Расширенные доказательства границ срезов и реляционных связей.
- SoA-раскладка, стабильный ABI, инструменты DLL.
- Захватывающие замыкания в `thread_spawn`, многоаргументные итераторы
  замыканий, self-host bootstrap.
- Поддержка остальных builtin'ов (`net_set_timeout` и др.) в `bpc-llvm`,
  чтобы `--release` не требовал `--backend native`.
