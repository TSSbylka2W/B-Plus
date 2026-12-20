# Примеры B-Plus

Исходники — `.bplus`. Большинство входит в E2E (`tests/e2e/cases.txt`) и
проверяется на Windows и Linux-цели. Исключения: 3 Windows-only кейса
(`threads`, `atomics`, `thread_pool`) идут только на Windows-цели;
`freestanding_kernel` проверяется как ELF/flat-образ без запуска;
2 LLVM-кейса без `clang` в `PATH` — по маркерам IR.

## 1. METAL

| Файл | Что показывает |
|------|----------------|
| `hello.bplus` | минимальная программа и `print` |
| `fib.bplus`, `fizzbuzz.bplus` | функции, рекурсия, циклы |
| `basics.bplus` | `+=`, `for in`, escape-последовательности |
| `arrays.bplus`, `slices.bplus` | `[N]T`, `[]T`, `len`, срезы |
| `bounds.bplus`, `bounds_fail.bplus` | проверка границ и паника `134` |
| `types_lite.bplus`, `struct_literals.bplus`, `mixed_structs.bplus` | `struct`, `enum`, `match`, литералы |
| `references.bplus`, `borrow.bplus`, `pointers.bplus` | `&`/`&mut`, borrow checker, `*T` |
| `floats.bplus`, `endian.bplus`, `sizeof.bplus` | `f64`/`f32`, big-endian, `sizeof`/`alignof` |
| `imports.bplus` | `import "imports/lib/math.bplus"` |
| `defer.bplus`, `inline_tests.bplus` | `defer`, `test`-блоки и `bpc test` |
| `generics.bplus`, `trait_bounds.bplus`, `const_generics.bplus` | обобщения, трейты, const generics |
| `closures.bplus`, `stage7_closures.bplus` | замыкания без кучи, `move`-снимки |
| `stage7_derive.bplus`, `stage7_contracts.bplus`, `stage7_iter.bplus` | derive, контракты, итераторы |
| `static_ranges.bplus`, `stage3_ranges.bplus`, `stage4_const_arith.bplus` | статические диапазоны и арифметика границ |
| `stage5_optimizer.bplus`, `stage6_llvm_hybrid.bplus` | оптимизатор и LLVM IR |
| `stage9_unified.bplus` | `pipeline` + `state` + `#[total]`/`decreases` (native и LLVM) |
| `stage10_safety.bplus`, `arena_handles.bplus` | `#[depth(N)]`, битовые маски/guard, `Arena<T>` (`std/arena.bplus`) |
| `freestanding_kernel.bplus` | `--freestanding`/`--flat`, `asm!`, `cr0`, `inb`/`outb`, `std/mmio.bplus`, `#[stack_limit(N)]` |
| `comptime.bplus`, `try_operator.bplus` | `comptime`, `?` |
| `atomics.bplus`, `threads.bplus` | атомики, потоки |
| `file_io.bplus`, `memory_strings.bplus`, `async_io.bplus` | файлы, память/строки, `async fn`/`await` |
| `view_structs.bplus` | `view struct`, `*View`, заморозка источника |
| `crypto.bplus` | SHA/HMAC/base64, ChaCha20-Poly1305, X25519 |
| `json.bplus`, `http.bplus`, `redis.bplus`, `pg.bplus`, `auth.bplus`, `tls.bplus` | `std/json`, `std/http`, `std/redis`, `std/pg`, `std/auth`, `std/tls` |
| `net_helpers.bplus` | `std/net.bplus`, `std/raw_net.bplus`, `std/packet.bplus`: адреса, дедлайны, zero-copy разбор пакетов |
| `sync.bplus`, `thread_pool.bplus` | `std/sync.bplus`: мьютекс, атомики, пул потоков |
| `loop_invariants.bplus`, `backend_*.bplus`, `div_edges.bplus`, `plan_timeout.bplus`, `stdlib.bplus`, `vectors.bplus` | оптимизации, граничные случаи деления, таймауты PLAN, stdlib, векторы `u8x16`/`u8x32`/… |

## 2. PLAN

| Файл | Что показывает |
|------|----------------|
| `plan/lock.bplus` | переходы, `exit` |
| `plan/counter.bplus` | `-> Self` |
| `plan/guard.bplus`, `plan/guards_chain.bplus` | guard'ы `[expr]` и порядок обработчиков |
| `plan/body.bplus` | тело перехода и `Self { ... }` |
| `plan/statevar.bplus` | переменные состояния между переходами |
| `plan/stdin_events.bplus` | `fire stdin` |
| `plan/always.bplus` | `always` после `entry` и переходов |
| `plan_timeout.bplus` | `timeout(ms) -> State` с дедлайном `monotonic_ms` |
| `plan/prelude.bplus` | код до объявления состояний |

## 3. Сеть и GPU

| Файл | Что показывает |
|------|----------------|
| `net/echo_tcp.bplus`, `net/echo_udp.bplus` | TCP/UDP echo |
| `gpu/blur.bplus` | `pipeline`: `bpc hlsl`, `bpc ir/cfg/dom/loops` |

## 4. Запуск

```powershell
.\target\debug\bpc.exe run examples\hello.bplus
.\target\debug\bpc.exe check examples\stage9_unified.bplus
.\target\debug\bpc.exe strict examples\stage9_unified.bplus
.\target\debug\bpc.exe emit-llvm examples\stage9_unified.bplus -o stage9.ll
.\target\debug\bpc.exe hlsl examples\gpu\blur.bplus
.\target\debug\bpc.exe run examples\freestanding_kernel.bplus --freestanding --flat --base 0x100000 -o kernel.bin
```

Сборка компилятора и тесты — в корневом [README.md](../README.md).
