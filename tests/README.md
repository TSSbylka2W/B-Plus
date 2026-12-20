# Тесты

## 1. Unit- и интеграционные тесты

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
```

Прогоняет unit-тесты 16 крейтов и интеграционные наборы:

- `crates/bpc-cli/tests/lessons.rs` — 14 исходников `tests/lessons/`, каждый
  обязан завершиться ожидаемым кодом диагностики;
- `crates/bpc-cli/tests/differential.rs` — совпадение stdout VM и native
  (и LLVM при наличии `clang`) на арифметике, стековых аргументах ABI,
  массивах/указателях и PLAN-машинах;
- `build_command`, `tooling`, `vector_copy`, `field_diff`, `stream_fusion`,
  `select_inline` — проверки отдельных проходов и CLI.

На ревизии `bc03699` + текущие правки раннера: 550 тестов, все зелёные.

## 2. E2E

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

Раннер по умолчанию берёт `target/debug/bpc.exe` (Windows) или
`target/debug/bpc` (Linux). Временные файлы (образы, stdout/stderr, `.ll`)
создаются в `target/e2e-tmp`; туда же через `TMP`/`TEMP` перенаправляются
временные исполняемые файлы самого `bpc run`. Каталог
`target/e2e-tmp` и корень `C:\B-Plus` добавлены в исключения Защитника
Windows, иначе Defender блокирует запуск свежесгенерированных `.exe`
(`os error 225`).

### 2.1. Формат `cases.txt`

```text
name|source|expected[|stdin[|expected-exit[|targets[|mode]]]]
```

- `source`, `expected`, `stdin` — пути относительно корня репозитория;
- `expected-exit` по умолчанию `0`;
- `targets` — список целей через запятую (`windows`); если цель не входит
  в список, строка пропускается;
- `mode` — `llvm` или `freestanding`; пустые поля сохраняют разделители:
  `name|src|exp||0||llvm`.

### 2.2. Счётчики и режимы

В `cases.txt` 79 кейсов:

- Windows-цель — все 79;
- Linux-цель — 76: три Windows-only (`threads`, `atomics`, `thread_pool`)
  пропускаются; ELF-образы на Windows-хосте не исполняются, а проверяются
  структурно (`Test-ElfImage`: ELF64 little-endian, `ET_EXEC`, `EM_X86_64`,
  наличие program headers, `e_entry` внутри загружаемого сегмента);
- `ffi_forbidden` (`tests/e2e/sources/ffi_forbidden.bplus`) проверяет отказ
  `E0450` на обеих целях;
- `bounds_fail` при ненулевом ожидаемом коде принимает compile-time отказ:
  команда вернула ожидаемый код с `error[E....]` и не создала образ;
- два LLVM-кейса (`stage6_llvm_hybrid`, `stage9_unified_llvm`): если
  `clang` есть в `PATH`, раннер запускает `bpc run --backend llvm` и
  сравнивает вывод; иначе вызывает `bpc emit-llvm` и проверяет маркеры IR
  (`target triple =`, `define i32 @main`, `@bpc_rt_`, `nounwind willreturn`,
  `!range`, `noalias`, `alias.scope`);
- `freestanding_kernel`: ELF с `--base 0x200000` (`e_entry == 0x200100` из
  эталона) и flat-образ с `--flat --base 0x100000` (без ELF-магии, размер
  равен `size(elf) - 0x100`).

### 2.3. Добавление кейса

1. Исходник — в `examples/` или `tests/e2e/sources/`.
2. Эталон stdout — в `tests/e2e/expected/<name>.txt`.
3. Строка в `tests/e2e/cases.txt` в формате выше.

## 3. Инварианты тестового контура

1. Один и тот же кейс не может иметь разные эталоны для native и LLVM без
   явной причины, зафиксированной в `cases.txt`.
2. Ошибка компилятора проверяется по коду `E....`, а не по тексту
   сообщения.
3. E2E-раннер не оставляет файлов в `target/e2e-tmp` после успешного
   прогона (проверено: 0 остатков).
4. На Windows-хосте Linux-цель проверяется только структурно; отсутствие
   запуска ELF не считается дефектом.
