# Примеры B+

Исходники примеров — `.bplus`. Большинство из них входит в E2E
(`tests/e2e/cases.txt`) и проверяется на Windows и Linux-цели (4 Windows-only
кейса — `ffi`, `threads`, `callbacks`, `atomics` — только на Windows-цели).

## METAL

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
| `closures.bplus`, `stage7_closures.bplus` | замыкания без кучи |
| `stage7_derive.bplus`, `stage7_contracts.bplus`, `stage7_iter.bplus` | derive, контракты, итераторы |
| `static_ranges.bplus`, `stage3_ranges.bplus`, `stage4_const_arith.bplus` | статические диапазоны и арифметика границ |
| `stage5_optimizer.bplus`, `stage6_llvm_hybrid.bplus` | оптимизатор и LLVM IR |
| `stage9_unified.bplus` | `pipeline` + `state` + `#[total]`/`decreases` (native и LLVM) |
| `comptime.bplus`, `try_operator.bplus` | `comptime`, `?` |
| `ffi.bplus`, `callbacks.bplus`, `atomics.bplus`, `threads.bplus` | внешние вызовы, колбэки, атомики, потоки |
| `file_io.bplus`, `memory_strings.bplus`, `async_io.bplus` | файлы, память/строки, сетевой I/O |
| `loop_invariants.bplus`, `backend_*.bplus` | оптимизации и проверки бэкенда |

## PLAN

| Файл | Что показывает |
|------|----------------|
| `plan/lock.bplus` | переходы, `exit` |
| `plan/counter.bplus` | `-> Self` |
| `plan/guard.bplus`, `plan/guards_chain.bplus` | guard'ы `[expr]` и порядок обработчиков |
| `plan/body.bplus` | тело перехода и `Self { ... }` |
| `plan/statevar.bplus` | переменные состояния между переходами |
| `plan/stdin_events.bplus` | `fire stdin` |
| `plan/always.bplus` | `always` после `entry` и переходов |
| `plan/prelude.bplus` | код до объявления состояний |

## Сеть и GPU

| Файл | Что показывает |
|------|----------------|
| `net/echo_tcp.bplus`, `net/echo_udp.bplus` | TCP/UDP echo |
| `gpu/blur.bplus` | `pipeline`: `bpc hlsl`, `bpc ir/cfg/dom/loops` |

## Запуск

```powershell
.\target\debug\bpc.exe run examples\hello.bplus
.\target\debug\bpc.exe check examples\stage9_unified.bplus
.\target\debug\bpc.exe emit-llvm examples\stage9_unified.bplus -o stage9.ll
.\target\debug\bpc.exe hlsl examples\gpu\blur.bplus
```

Сборка компилятора и тесты описаны в корневом [README.md](../README.md).
