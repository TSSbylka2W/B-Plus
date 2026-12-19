# Roadmap: B+ → production

Цель: эргономика Python + производительность C, два поддомена (METAL/PLAN),
готовность к презентации.

## Текущий статус

Компилятор `bpc 1.0.0-dev` написан на Rust (workspace из 16 крейтов,
edition 2024). Исходники — `.bplus`. Путь компиляции:
`parser + imports → resolver → typecheck → strict → HIR → BIR → MIR
(оптимизация и верификация) → native x64 PE/ELF или LLVM IR`.
Устаревшая Zig-реализация сохранена в `zig/` как история.

Проверки текущего состояния:

- `cargo test --workspace` — unit-тесты всех крейтов + `tests/lessons/`;
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений;
- `tests/e2e/run.ps1` — 62 кейса на Windows-цели; на Linux-цели 58 кейсов
  (4 Windows-only пропускаются; ELF-образы на Windows проверяются структурно,
  2 LLVM-кейса — через `emit-llvm` при отсутствии `clang`);
- `cargo fmt --all -- --check` — форматирование без расхождений;
- 98 активных кодов диагностик, все покрыты `bpc explain` и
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
  `Self`, `always`, `fire stdin`, переменные состояния между `fire`.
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
- Borrow checker `&`/`&mut` (`E0333`, `E0334`), layout-атрибуты
  `#[repr(C)]`/`#[packed]`/`#[align(N)]`, big-endian типы, `sizeof`/`alignof`.
- Диагностика: 98 кодов, байтовые спаны, `help`, машинные `fixes`,
  `bpc explain` (human/json/agent), `bpc fix`, `BPC_DIAG_LOG`.
- Вывод: нативный x64 PE/ELF, `bpc dll`, LLVM IR (`bpc emit-llvm`,
  `bpc run --backend llvm`), дампы `ir`/`hir`/`bir`/`cfg`/`dom`/`loops`.
- Инструменты: `bpc fmt`, `bpc test`, `bpc doctor`, тесты и уроки.

## Дальше (не входит в текущий срез)

- `std/sync.bplus`: типизированные lock-free каналы.
- Файберы/зелёные потоки и единый сетевой поллер поверх IOCP/epoll.
- Расширенные доказательства границ срезов и реляционных связей.
- SoA-раскладка, стабильный ABI и инструменты для DLL.
- Захватывающие замыкания в `thread_spawn`, многоаргументные итераторы
  замыканий.
- Финальная полировка LLVM-пути и бенчмарки против C/Rust на новом бэкенде.
- Решение по судьбе `zig/`, `build.ps1`, `bpc.bat`, `.gitlab-ci.yml` и
  `tools/*` (сейчас относятся к legacy Zig-эпохе).
