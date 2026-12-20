# Тесты

## Unit-тесты компилятора

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
```

Включает unit-тесты всех крейтов и интеграционные уроки `tests/lessons/`
(`crates/bpc-cli/tests/lessons.rs`): 14 исходников `.bplus`, каждый должен быть
отклонён с ожидаемым кодом диагностики. `crates/bpc-cli/tests/differential.rs`
сравнивает stdout VM и native (а при наличии `clang` — и LLVM) на арифметике,
стековых аргументах ABI, массивах/указателях и PLAN-машинах.

## E2E-тесты примеров

Собирают examples через `bpc run` и сравнивают stdout с эталоном и код возврата.

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

По умолчанию раннер ищет `target/debug/bpc.exe` (Windows) или
`target/debug/bpc` (Linux), поэтому `-Bpc` нужен только для нестандартного
пути. В `cases.txt` 79 кейсов: на Windows-цели
выполняются все 79; на Linux-цели 3 Windows-only кейса (`threads`,
`atomics`, `thread_pool`) пропускаются, остальные 76 выполняются. Кейс `ffi_forbidden`
(`tests/e2e/sources/ffi_forbidden.bplus`) проверяет отказ strict-проверки
`E0450` на обоих хостах. На Windows-хосте
Linux-образы не запускаются, а проверяются структурно (`Test-ElfImage`: ELF64,
little-endian, `ET_EXEC`, `EM_X86_64`, program headers, `e_entry` внутри
загружаемого сегмента; `bpc run --target linux -o …` при этом возвращает код 1
и сообщение `cannot run`). Если ожидаемый код возврата кейса ненулевой
(`bounds_fail`), раннер принимает и compile-time отказ: команда вернула
ожидаемый код с диагностикой `error[E....]` и не создала образ (ошибка `E0411`
ловится компилятором, а не в рантайме). 2 LLVM-кейса (`stage6_llvm_hybrid`,
`stage9_unified_llvm`) при наличии `clang` исполняются через
`bpc run --backend llvm`, без `clang` — проверяются через `bpc emit-llvm` по
маркерам IR (`target triple =`, `define i32 @main`, `@bpc_rt_`,
`nounwind willreturn`, `!range`, `noalias`, `alias.scope`). Кейс в режиме
`freestanding` (`freestanding_kernel`) собирает ELF с `--base 0x200000`
(проверяются `Test-ElfImage` и `e_entry == 0x200100` из файла эталона) и
плоский бинарник с `--flat --base 0x100000` (без ELF-магии, размер равен
`size(elf) - 0x100`).

Добавить кейс:

1. положить исходник в `examples/` (или `tests/e2e/sources/`);
2. положить ожидаемый stdout в `tests/e2e/expected/<name>.txt`;
3. добавить строку в `tests/e2e/cases.txt` в формате
   `name|source|expected[|stdin[|expected-exit[|targets[|mode]]]]`.
   Необязательные 4-е и 5-е поля — файл stdin и ожидаемый код выхода
   (по умолчанию `0`), например `bounds_fail|...||1`; 6-е поле — список целей
   через запятую (`windows` — только Windows), 7-е — режим `llvm` или
   `freestanding`. Пустые поля сохраняют разделители:
   `name|src|exp||0||llvm`.
