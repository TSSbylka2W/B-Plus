# Roadmap: B+ → production

Цель: эргономика Python + производительность C, два поддомена (METAL/PLAN),
готовность к презентации.

## Текущий статус

Компилятор `bpc 1.0.0-dev` написан на Rust (workspace из 16 крейтов,
edition 2024). Исходники — `.bplus`. Путь компиляции:
`parser + imports → resolver → typecheck → strict → HIR → BIR → MIR
(оптимизация и верификация) → native x64 PE/ELF или LLVM (`bpc-llvm` +
`clang -O3 -march=native` для `--release` на host-цели с фолбэком на native)`.
Устаревшая Zig-реализация сохранена в `zig/` как история.

Проверки текущего состояния:

- `cargo test --workspace` — unit-тесты всех крейтов + `tests/lessons/`;
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений;
- `tests/e2e/run.ps1` — 79 кейсов (все 79 выполняются на Windows-цели; на
  Linux-цели 76 кейсов, 3 Windows-only пропускаются; ELF-образы на Windows
  проверяются структурно, 2 LLVM-кейса — через `emit-llvm` при отсутствии
  `clang`, 1 freestanding-кейс — по ELF/flat-образу);
- `cargo fmt --all -- --check` — форматирование без расхождений;
- 119 активных кодов диагностик, все покрыты `bpc explain` и
  `AGENTS/ERROR_CODES.md`.

## Definition of done

- [x] Rust-компилятор собирается одной командой Cargo на Windows и Linux;
- [x] unit-тесты, clippy и E2E зелёные;
- [x] нет жёстко прописанных путей (линкер, SDK, тулчейн);
- [x] версия `1.0.0-dev`, есть `CHANGELOG.md` и `bpc --version`;
- [x] каждая описанная конструкция работает или помечена WIP;
- [x] спека языка, примеры, уроки диагностик и бенчмарки;
- [x] `bpc doctor` проходит;
- [ ] финальный релиз `1.0.0` и удаление/архивация `zig/` после решения.

## Вехи

| Веха | Содержание | Статус |
|------|------------|--------|
| P0. Воспроизводимая сборка | Cargo workspace, встроенные рантаймы, `.gitignore` | ✅ |
| P1. Тесты | unit-тесты крейтов, E2E Windows/Linux, уроки, `bpc doctor` | ✅ |
| P2. METAL до уровня C | типы, структуры, массивы, срезы, указатели, ссылки, касты | ✅ |
| P3. PLAN | `state`, guard'ы, тела переходов, `Self`, `exit`, `always`, stdin | ✅ |
| P4. Поставка | нативный PE/ELF writer, semver, CHANGELOG, `bpc dll` | 🟡 |
| P5. Эргономика | `import`, stdlib, `bpc fmt`, `bpc fix`, `bpc explain`, диагностика | ✅ |
| P6. Строгость и оптимизации | диапазоны, `#[total]`, контракты, эффекты, трейты, LLVM IR | ✅ |

## Реализовано (Rust-эпоха)

- Расширение исходников `.bplus`; импорт модулей с дедупликацией и защитой от
  циклов.
- `state`: переходы по событиям, guard-цепочки, `entry`/`exit`, тела переходов,
  `Self`, `always`, `fire stdin`, переменные состояния между `fire`,
  `final state`; строгий анализ графа (`E0454`–`E0459`).
- `pipeline`: ресурсы и проходы, генерация HLSL (`bpc hlsl`), проверки
  `#[no_alloc]` и бюджета стека (`E0513`, `E0426`).
- Строгий чекер: исчерпываемость `match`, провоцируемые границы, деление,
  потоки, сеть, возможности, секреты, линейные ресурсы, `#[must_use]`,
  `#![forbid(unsafe)]`.
- Статические диапазоны `i64[0..N]`, символьные границы, `N + C`/`N - C`,
  реляционные связи (`if a < b`), автоматический вывод `decreases` в `#[total]`.
- Контракты `requires`/`ensures`, `pure`/`total`-трейты, эффекты, `comptime`,
  `defer`, обобщения, const generics, трейты и inline-ограничения,
  `#[derive(Clone, Eq, Debug)]`, замыкания без кучи (включая `move`-снимки).
- Арены `Arena<N>` с проверкой побега указателей и бюджета.
- `view struct`/`*View`: view-указатели на одного корневого владельца с
  заморозкой записи в источник и запретом копирования/хранения view-значений.
- Borrow checker `&`/`&mut` (`E0333`, `E0334`), layout-атрибуты
  `#[repr(C)]`/`#[packed]`/`#[align(N)]`, big-endian типы, `sizeof`/`alignof`.
- Диагностика: 119 кодов, байтовые спаны, `help`, машинные `fixes`,
  `bpc explain` (human/json/agent), `bpc fix`, `BPC_DIAG_LOG`.
- Вывод: нативный x64 PE/ELF, `bpc dll`, LLVM IR (`bpc emit-llvm`,
  `bpc run --backend llvm`, `bpc run --release` и `bpc build --release` через
  `bpc-llvm` с фолбэком на native), дампы `ir`/`hir`/`bir`/`cfg`/`dom`/`loops`,
  `bpc graph` (Mermaid/HTML + SVG для PLAN и pipeline).
- Инструменты: `bpc fmt`, `bpc test`, `bpc doctor`, `bpc graph`, `bpc llms`,
  `bpc init`, `bpc mcp`, тесты и уроки.
- Стандартная библиотека `std/`: строки/векторы/итераторы, `arena`, `sync`,
  `mmio`, `crypto` (SHA-256, HMAC, base64, X25519, ChaCha20-Poly1305), `json`,
  `http`, `redis`, `pg`, `auth`, `tls` (TLS 1.3 record и key-schedule helpers),
  `net` (дедлайны и валидация эндпоинтов), `raw_net`, `packet` (zero-copy
  разбор и контрольные суммы).
- Безопасность сети и hot-path: taint сетевых данных (`E0460`), запрет
  секретов в сеть (`E0461`), `#[heap_budget]` (`E0462`), `NetLocal` для
  локальных эндпоинтов (`E0463`), secret branch/compare (`E0464`), одноразовые
  нонсы (`E0465`), `#[hot_path]`/`#[pin_core]` (`E0466`), SIMD-поиск/чексуммы
  и `monotonic_ms`, kernel-bypass `af_xdp_*`/`rio_*` с graceful `-1`.
- Производительность и выразительность: `when`-таблицы, `field Name : Bytes<N>`
  с явными смещениями и `view`, `Bytes<N>`, `BitPlane<8..256>`, оператор
  конвейера `~>` (`lhs ~> f(args)` → `f(lhs, args)`, приоритет ниже `||`),
  Stream Fusion в MIR (слияние соседних counted-циклов `for i in S..E` с
  независимыми телами), CMOV, AVX2/SSE2 runtime CPUID-dispatch для
  `mem_find_pattern`/`mem_checksum32` (`VPTEST` zero-skip, `vzeroupper`),
  LLVM-аннотации `fastcc`, `@llvm.assume`, `align 64`.

- `bpc build` (то же, что `bpc run`, но только запись образа); `--release` и
  `bpc run --release` используют `bpc-llvm` (`clang -O3 -march=native`) с
  автофолбэком на native; `bpc doctor` печатает строку `llvm:`.

## Дальше (не входит в текущий срез)

- Полный TLS 1.3 handshake с проверкой сертификатов в `std/tls.bplus`
  (сейчас реализованы record/ClientHello и HKDF/expand-label helpers).
- Реальные AF_XDP/RIO кольца и NIC-тесты на Linux/Windows-хостах с
  соответствующими привилегиями; сейчас рантайм возвращает `-1` (graceful
  fallback), а strict/capability/linearity-правила и тесты готовы.
- Декларативный `bitstruct`/`net_header`, `#[total]`+`deadline_ms` для
  PLAN-машин и опциональный Linux seccomp.
- YMM tiling, masked tails и слияние с учётом регистрового давления для
  Stream Fusion; `VPSHUFB` lookup synthesis и `VPGATHERDD`.
- Файберы/зелёные потоки и единый сетевой поллер поверх IOCP/epoll.
- Расширенные доказательства границ срезов и реляционных связей.
- SoA-раскладка, стабильный ABI и инструменты для DLL.
- Захватывающие замыкания в `thread_spawn`, многоаргументные итераторы
  замыканий.
- Финальная полировка LLVM-пути (неподдерживаемые builtin'ы вроде `str_concat`
  пока требуют нативного бэкенда); бенчмарки B+ против Rust на LLVM-пути
  записаны в `benchmarks/RESULTS.md`.
- Решение по судьбе `zig/`, `build.ps1`, `bpc.bat`, `.gitlab-ci.yml` и
  `tools/*` (сейчас относятся к legacy Zig-эпохе).
