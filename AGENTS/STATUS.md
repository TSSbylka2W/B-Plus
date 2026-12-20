# Текущее состояние проекта

Обновлено: 2026-12-20.

## Коротко

- Рабочая копия: `C:\B-Plus`, ветка `main`; последний коммит — `git log -1`.
- Изменения итерации (векторы `u8x16`/`u8x32`/…, AVX2/SSE2 dispatch, CMOV,
  copy-коалесинг, slot-copy forwarding, nonnegative division, фикс AVX2
  `copy_block`) готовятся к коммиту после полного прогона проверок.
- Предыдущие изменения (PLAN timeouts, ABI stack args, дифференциальные тесты)
  закоммичены и отправлены в `origin` и `github` (`e95a731`).
- Текущий компилятор: `bpc 1.0.0-dev` на Rust, workspace из 16 крейтов
  (`crates/`), edition 2024. Исходники языка — `.bplus`.
- Старая Zig-реализация (`zig/`, `build.ps1`, `bpc.bat`, `.gitlab-ci.yml`,
  часть `tools/*`) сохранена как legacy и в сборке `bpc` не участвует.
- Внешних крейтов в workspace нет; нативный путь не требует LLVM, libc, CRT
  или внешнего линкера. `unsafe` разрешён только в `bpc-sys`, остальные
  крейты — `#![forbid(unsafe_code)]`.

## Что проверено (2026-12-20)

| Проверка | Результат |
|----------|-----------|
| `cargo test --workspace` | все тесты зелёные |
| `cargo fmt --all -- --check` | без расхождений |
| `cargo clippy --workspace --all-targets -- -D warnings` | без предупреждений |
| E2E Windows (`run.ps1 -Bpc .\target\debug\bpc.exe`) | 79 passed, 0 failed |
| E2E Linux-цель (`run.ps1 -Target linux -Bpc ...`) | 76 passed, 0 failed (3 Windows-only пропущены) |
| `bpc doctor` | self-test: ok (PE 14336 байт, ELF 13472 байта) |
| `bpc strict std/*.bplus` (`net`, `raw_net`, `packet`, `http`, `auth`, `tls`, `json`) | ok |
| Fuzz-корпус парсера/strict | детерминированный тест без panic, 300 мутаций + 10 семян |
| Каталог диагностик | 119 активных кодов, совпадает с `bpc explain` |
| Лимиты кода | все `.rs` ≤ 300 строк, функции ≤ 100 строк, без BOM |

Число тестов workspace по крейтам: `bpc-backend` 36, `bpc-bir` 6,
`bpc-cli` 45 + уроки 1 + tooling 5 + differential 2 + vector_copy 1 + field_diff 1,
`bpc-diagnostics` 13, `bpc-hir` 8, `bpc-lexer` 9, `bpc-llvm` 11, `bpc-mir` 21,
`bpc-parser` 63, `bpc-proto` 15 (0 + 1 + 2 + 4 + 8), `bpc-resolver` 10,
`bpc-source` 3, `bpc-strict` 177, `bpc-sys` 12, `bpc-typecheck` 45,
`bpc-vm` 38; всего 522 теста, doc-tests — 0.

## Компилятор

Пайплайн `bpc` (`crates/bpc-cli/src/pipeline.rs`):

```text
.bplus + импорты (bpc-parser::load_program)
  → bpc-resolver
  → bpc-typecheck
  → bpc-strict::check_strict_with_analysis
  → bpc-hir::lower_program_with_proven_indices
  → bpc-bir::lower_program
  → bpc-mir::lower_program
  → bpc-mir::optimize_program
  → bpc-mir::verify_program
  → bpc-backend (PE32+ / ELF64 / freestanding / DLL) или bpc-llvm (clang, если есть)
```

Команды: `run`, `emit-llvm`, `check`, `strict`, `test`, `ir`, `hir`, `bir`/
`bpl`, `cfg`, `dom`, `loops`, `graph`, `fmt`, `fix`, `explain`, `dll`, `hlsl`,
`doctor`, `llms`, `init`, `mcp`, `--version`, `--help`. Подробности —
[COMMANDS.md](COMMANDS.md).

Возможности языка и проверок: два домена PLAN/METAL, `state`-машины,
`pipeline`/HLSL, статические диапазоны и `#[total]`/`decreases`, контракты,
эффекты, трейты/обобщения/const generics, `#[derive]`, замыкания без кучи,
`defer`, `comptime`, `async`/`await` для файловых операций, арены, секреты,
линейные ресурсы, сеть (TCP/UDP, IOCP/epoll/io_uring, raw_net/af_xdp/rio),
потоки, `extern fn`, `#[stack_limit(N)]`, `#[heap_budget(N)]`, `#[hot_path]`,
`#[pin_core(N)]`, taint сети/секреты/нонсы (`E0460`–`E0466`), SIMD-поиск и
контрольные суммы (`mem_find_pattern`/`mem_checksum32`, `monotonic_ms`),
векторные типы `u8x16`/`u8x32`/`i8x32`/`u16x8`/`u32x4`/`u64x2` с
`+ - ^ & | ~ == !=`, кастами того же размера и runtime AVX2/SSE2 dispatch
(CPUID+XGETBV), CMOV для
простых select, `asm!`/привилегированные интринсики x86-64, типизированный MMIO
(`std/mmio.bplus`), freestanding-цель `x86_64-none` (`--flat`/`--base`/
`--entry`), `view struct`/`*View`, `field Name : Bytes<N>` с явными смещениями,
`view Name`, `Bytes<N>`, `BitPlane<8..256>` с `+ - ^ & | ~ ==`, std-модули `arena`/`sync`/`crypto`/`json`/
`http`/`redis`/`pg`/`auth`/`tls`/`net`/`raw_net`/`packet`, команды
`bpc llms`/`bpc init`/`bpc mcp`; `dll_open`/`dll_sym`/`c_call` запрещены
(`E0450`).

## Диагностика и документация

- Каталог `bpc explain` содержит 119 кодов (`E0001`…`E0702`); коды Zig-эпохи
  (`E0003`, `E0004`, `E0103`, `E0105`, `E0106`, `E0108`, `E0142`,
  `E0203`–`E0209`, `E0211`, `E0901`–`E0904`) выведены из активного набора.
- `AGENTS/ERROR_CODES.md` и таблицы `docs/language[/en]/diagnostics.md`
  сгенерированы из каталога `bpc explain`; `explain_tests.rs` проверяет
  точное равенство `ACTIVE_CODES` и каталога.
- Форматы `Diagnostic` JSON и `BPC_DIAG_LOG` описаны в
  [AI_ERRORS.md](AI_ERRORS.md) и [schemas/README.md](schemas/README.md).
- Встроенный гайд `llms.txt` доступен через `bpc llms`, `bpc init` и MCP-сервер
  `bpc mcp` (`bpc_check`, `bpc_explain`, `bpc_guide`).
- Языковой справочник — `docs/language/README.md` (RU) и
  `docs/language/en/README.md` (EN); обзор — `docs/LANGUAGE.md`.

## Известные ограничения

- LLVM-путь не тестировался с реальным `clang`/`llc`: на хосте их нет. При
  отсутствии `clang` E2E-кейсы режима `llvm` проверяют сгенерированный IR по
  маркерам (`target triple`, `define i32 @main`, `@bpc_rt_`, `!range`,
  `noalias`, `alias.scope` и др.). `bpc run --backend llvm` без `clang` даёт
  ошибку `LLVM backend requires \`clang\`, but it was not found on PATH`.
- `bpc run` с не-host целью (`--target linux` на Windows и наоборот) не
  запускает образ: с `-o` он записывает файл и возвращает ошибку
  `cannot run <Target> image on this host` (код 1); без `-o` файл не пишется,
  ошибка та же. Linux-цель на Windows-хосте проверяется E2E структурно (ELF
  заголовок, `ET_EXEC`, `EM_X86_64`, program headers, entry в сегменте).
- Windows-образы импортируют `kernel32.dll` (16 функций) и `ws2_32.dll`
  (19 функций); Linux-образы — статический `ET_EXEC` без libc/`PT_INTERP`,
  `io_uring` и потоки работают через raw syscall'ы (`mmap`/`clone`/`wait4`).
- В `std/` есть `iter.bplus`, `string.bplus`, `vec.bplus`, `arena.bplus`,
  `sync.bplus`, `mmio.bplus`, `crypto.bplus` (SHA-256, HMAC, base64,
  ChaCha20-Poly1305, X25519), `json.bplus`, `http.bplus`, `redis.bplus`,
  `pg.bplus`, `auth.bplus`, `tls.bplus`, `net.bplus`, `raw_net.bplus`,
  `packet.bplus`. `std/tls.bplus` реализует TLS 1.3 record/ClientHello и
  HKDF/expand-label helpers; полный handshake с проверкой сертификатов пока не
  входит в срез.
- `af_xdp_*`/`rio_*` в рантайме пока возвращают `-1` на неподдерживаемых
  платформах/хостах (graceful fallback); strict-правила, capability-гейтинг и
  in-flight защита (`E0423`/`E0428`) реализованы и покрыты тестами. Реальные
  NIC/RIO-тесты требуют Linux BPF/AF_XDP или Windows RIO-хоста. `std/tls.bplus`
  и сетевые хелперы покрыты детерминированными и loopback-тестами.
- `mem_find_pattern`/`mem_checksum32` используют SSE2-путь в нативном x64
  рантайме; AVX2/SSE4.2 runtime CPUID-dispatch, декларативный `bitstruct`/
  `net_header`, `#[total]`+`deadline_ms` для PLAN-машин и опциональный Linux
  seccomp остаются в roadmap.
- Freestanding-образы и привилегированные инструкции (`asm!`, `cr*`, `lgdt`/
  `lidt`, `inb`/`outb`) нельзя запустить в этом окружении: нет Linux/WSL и ring
  0; проверяются байты инструкций, структура ELF/flat-образа и отказы VM/LLVM.
  VM явно отклоняет asm и MMIO.
- Фиберы, единый сетевой поллер поверх IOCP/epoll/io_uring,
  расширенные доказательства границ срезов, SoA/стабильный ABI/DLL-инструменты,
  захватывающие замыкания в `thread_spawn`, многоаргументные итераторы
  замыканий и self-host bootstrap остаются в roadmap.
- Бенчмарки `benchmarks/RESULTS.md` обновлены (2026-12-20): честные замеры
  B+ против Rust (`rustc -O`, одинаковые алгоритмы) на `collatz`, `fib`,
  `loop_sum`, `matmul`, `sieve`, `sort` и векторном ядре `vkern`. B+ быстрее
  Rust на `sieve` (0.95x), близок на `fib`, отстаёт на `collatz` (4.19x) и
  `sort` (1.74x). Скрипт `benchmarks/run.ps1` собирает B+ через
  `bpc run --release` и Rust через `rustc -O`.
- Из большой дорожной карты пока НЕ реализованы: `~>`/Stream Fusion (YMM
  tiling, masked tails), BDD-синтез ветвей, SoA по умолчанию,
  `VPSHUFB`-lut, `VPTEST` zero-skip, `VPGATHERDD`, новые LLVM-аннотации
  (`fastcc`, `@llvm.assume`, `align 64`, `-mcpu=native`), `POPCNT`/`PDEP` и
  `std/succinct.bplus`, `Bijection`, SIMD DFA, polyhedral scheduler. Никаких
  фиктивных бенчмарков для них нет. `BitPlane<N>` пока поддержан для размеров
  8/16/32/64/128/256 бит, а `field` bounds использует свободный код `E0323`
  (код `E0467` уже занят PLAN timeouts).

## Ближайшие шаги

1. Держать fmt/clippy/tests/E2E зелёными после каждой правки.
2. При изменении диагностики синхронно обновлять `explain_*.rs`,
   `ACTIVE_CODES`, `AGENTS/ERROR_CODES.md` и таблицы диагностик.
3. Развивать недостающие возможности из roadmap и покрывать их тестами.
4. Решение по судьбе legacy `zig/` и скриптов принять отдельно с
   пользователем; до этого не удалять их.
