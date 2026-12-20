# Платформы: Windows PE и Linux ELF из одного `.bplus`

Один и тот же файл `.bplus` компилируется в Windows PE32+ и Linux ELF64. В
исходнике нет `#ifdef` и условной компиляции; различия платформ заключены в
бэкенде, рантайме и ABI.

## Как выбрать цель

```powershell
.\target\debug\bpc.exe run examples\hello.bplus                     # цель хоста
.\target\debug\bpc.exe run examples\hello.bplus --target windows    # PE32+
.\target\debug\bpc.exe run examples\hello.bplus --target linux      # ELF64
.\target\debug\bpc.exe run examples\hello.bplus --target linux -o hello-linux
.\target\debug\bpc.exe run examples\freestanding_kernel.bplus --freestanding --flat --base 0x100000 -o kernel.bin
```

- По умолчанию цель — платформа, на которой собран `bpc` (`cfg!(windows)` /
  `cfg!(unix)`).
- `--target windows` также принимает `win`; `--target linux` — `linux`;
  `--target x86_64-none` (синонимы `none`, `freestanding`) включает
  freestanding-режим, как и флаг `--freestanding`.
- `bpc run` **исполняет** образ только если цель совпадает с хостом.
- Для не-host цели `bpc run` компилирует образ; при наличии `-o`/`--output`
  записывает его и всё равно возвращает ошибку
  `cannot run <Target> image on this host` (код 1). Без `-o` файл не пишется,
  ошибка та же. Это ожидаемое поведение, а не сбой компиляции.
- `--backend llvm` поддерживает только host-цель; для другой цели возвращается
  `LLVM backend supports only the host target, not <Target>`.

## Сравнение целей

| Свойство | Windows | Linux |
|----------|---------|-------|
| Формат | PE32+ (`.exe`, `.dll`) | ELF64 `ET_EXEC`, статический |
| Бэкенд | `bpc-backend/src/codegen_pe.rs`, `codegen_dll.rs`, `pe.rs` | `codegen.rs`, `elf.rs` |
| Соглашение вызовов | Win64 (`rcx`, `rdx`, `r8`, `r9`, shadow space) | SysV (`rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9`) |
| Внешние зависимости | `kernel32.dll` (16 функций), `ws2_32.dll` (19 функций) через IAT | нет; raw syscall'ы, без libc и `PT_INTERP` |
| Адрес базы | `0x140000000` | `0x400000` |
| Точка входа | код-стартер в `.text`: CP 65001, `WSAStartup(0x0202)`, `__bpc_main`/`main`, `ExitProcess(0)` | код-стартер: `__bpc_main`/`main`, `exit(60)` |
| Импорт/экспорт | IAT + (для DLL) таблица экспорта | нет таблиц импорта/экспорта |
| Запуск `bpc run` на хосте | временный `.exe` через `Command` | временный файл с правами `0755` |

## PE32+

- Один раздел `.text`, RVA `0x1000`, file alignment `0x200`, section
  alignment `0x1000`, headers `0x200`; база `0x140000000`; PE32+ x64; подсистема
  консольная (3). `DYNAMIC_BASE` выключен, таблицы релокаций нет (ASLR нет).
- `bpc dll` собирает PE32+ DLL: characteristics `0x2022` (у exe `0x0022`),
  stub `DllMain` возвращает 1, экспорты — все `export fn` плюс имена из
  `-exports`/`--exports`; имя модуля берётся из имени выходного файла. По
  умолчанию выход — `<input>.dll`. Собрать DLL можно на любом хосте, но
  использовать её можно только на Windows.
- Все Windows-образы (exe и dll) импортируют **обе** библиотеки: `kernel32.dll`
  (16 функций: `GetStdHandle`, `WriteFile`, `ReadFile`, `ExitProcess`,
  `CreateFileA`, `CloseHandle`, `GetFileSizeEx`, `DeleteFileA`, `VirtualAlloc`,
  `SetConsoleOutputCP`, `CreateThread`,
  `WaitForSingleObject`, `CreateIoCompletionPort`, `GetQueuedCompletionStatus`,
  `GetLastError`, `SetFileCompletionNotificationModes`) и `ws2_32.dll`
  (19 функций: `WSAStartup`, `socket`, `bind`, `listen`, `accept`, `connect`,
  `send`, `recv`, `sendto`, `recvfrom`, `closesocket`, `ioctlsocket`,
  `getsockname`, `setsockopt`, `WSARecv`, `WSASend`, `WSAGetLastError`,
  `select`, `getsockopt`). Размер import descriptor — 60 байт, IAT — 280.
- Стартер выставляет кодовую страницу консоли 65001 (UTF-8), вызывает
  `WSAStartup(0x0202)`, затем `__bpc_main` или `main`, затем `ExitProcess(0)`.
- Потоки/синхронизация/сеть на Windows используют `CreateThread`,
  `WaitForSingleObject`, `CreateIoCompletionPort`, `GetQueuedCompletionStatus`,
  сокеты Winsock; native FFI запрещён (`E0450`).

## ELF64

- `ET_EXEC`, little-endian, machine `EM_X86_64` (62), entry =
  `0x400000 + 0x100 + entry_offset`.
- Ровно один `PT_LOAD` с флагами `R|W|X` (`p_flags=7`), `p_offset=0x100`,
  `p_vaddr=p_paddr=0x400000`, `p_align=0x1000`; заголовок ELF — 64 байта,
  program header — 56 байт, общий заголовок 120 байт.
- Нет `PT_INTERP`, libc, CRT и динамического линкера: рантайм (печать, stdin,
  файлы, память, строки, сеть, потоки/события) общается с ядром raw syscall'ами.
- Linux `io_uring_*` работает через `io_uring_setup` (425), `io_uring_enter`
  (426), `io_uring_register` (427), `mmap` (9) и `munmap` (11); `thread_spawn`/
  `thread_join` — через `clone` (56) и `wait4` (61).
- На Linux-хосте `bpc run` создаёт временный файл, выставляет `0o755`,
  запускает и удаляет его; код возврата процесса передаётся как код `bpc`.

## Freestanding (`x86_64-none`)

- `bpc run <file> --freestanding -o <image>` (или `--target x86_64-none`, а
  также `--flat`, `--base <addr>`, `--entry <name>`) собирает автономный образ
  без импортов, libc, рантайма и сисколлов. Без `--flat` пишется ELF64
  (`codegen_free.rs`, `elf.rs::image_at`) с `e_entry = base + 0x100 + entry_offset`
  и `PT_LOAD` по `base` (по умолчанию `0x100000`, требуется выравнивание на
  `0x1000`); с `--flat` — только код по адресу `base`.
- Точка входа — `--entry <name>` или первая из `_start`, `__bpc_main`, `main`;
  стартер вызывает её и уходит в `cli; hlt`-цикл. Доступны только
  не-сисколл builtin'ы (`len`, строковые без аллокаций, память/арены, атомики,
  мьютексы, `asm!`/привилегированные инструкции, `mmio_*`); `print*`, файлы,
  сеть, `read_i64`, `mem_alloc`, `str_concat` и события отклоняются ошибкой
  `... is not available in freestanding mode`.
- `bpc run` не запускает freestanding-образ, а завершается кодом 1 с
  `cannot run a freestanding image on this host` после записи `-o`.
- `asm!("...")` и интринсики `cli`/`sti`/`hlt`/`iretq`/`inb`/`outb`/`lgdt`/
  `lidt`/`read_cr0..4`/`write_cr0..4`, а также `mmio_read_u8..u64`/
  `mmio_write_u8..u64` и `std/mmio.bplus` доступны и в обычных native-целях
  (SYSV: `rdi/rsi`; Win64: `rcx/rdx`); VM отклоняет их.

## Проверка кросс-цели в E2E

`tests/e2e/run.ps1`:

```powershell
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

- Windows-цель: 79 кейсов `cases.txt`, включая 2 LLVM-кейса, freestanding-кейс
  и 3 Windows-only (`threads`, `atomics`, `thread_pool`).
- Linux-цель: 3 Windows-only кейса имеют в 6-м поле `windows` и пропускаются,
  остальные 76 выполняются. Кейс `ffi_forbidden` (`tests/e2e/sources/ffi_forbidden.bplus`)
  проверяет отказ `E0450` на обоих хостах. На Windows-хосте они не запускаются, а проверяются
  структурно: `bpc run ... --target linux -o <tmp>` должен вернуть код 1 с
  сообщением `cannot run`, а файл — пройти `Test-ElfImage`: ELF magic, ELF64
  little-endian, `ET_EXEC`, `EM_X86_64`, наличие program headers и попадание
  `e_entry` в загружаемый сегмент. Если у кейса ожидаемый код возврата
  ненулевой (например, `bounds_fail`, где ошибка ловится на этапе `E0411`),
  допустим и вариант без образа: `bpc run ... --target linux` завершается с
  ожидаемым кодом и диагностикой `error[E....]`; раннер принимает такой
  compile-time отказ, не ослабляя проверки компилятора. Аналогично для
  `-Target windows` на Linux проверяется PE-заголовок (`MZ`, `PE\0\0`,
  x86_64, PE32+, консольная подсистема, entry внутри секции).
- LLVM-кейсы (`stage6_llvm_hybrid`, `stage9_unified_llvm` в режиме `llvm`):
  при наличии `clang` раннер запускает `bpc run --backend llvm` и сравнивает
  вывод; без `clang` — `bpc emit-llvm -o <tmp.ll>` и проверяет маркеры IR
  (`target triple =`, `define i32 @main`, `@bpc_rt_`, `nounwind willreturn`,
  `!range`, `noalias`, `alias.scope`). На хосте без `clang` это структурная
  проверка, а не исполнение LLVM-кода.

- Режим `freestanding` (`freestanding_kernel`): раннер собирает ELF с
  `--base 0x200000` и проверяет `Test-ElfImage`, `e_entry == 0x200100`
  (`expected/freestanding_kernel.txt`), затем собирает `--flat --base 0x100000`
  и сверяет отсутствие ELF-магии и совпадение размера с payload ELF
  (`size(elf) - 0x100`).

## Ограничения и различия

- Windows-only E2E-кейсы: `examples/threads.bplus`, `atomics.bplus`,
  `thread_pool.bplus` (6-е поле `windows`). На Linux-цели они не входят в прогон.
- `bpc dll` — только формат Windows; на Linux-хосте он не запускается.
- `bpc run --release` и `bpc build --release` выбирают LLVM-бэкенд
  (`clang -O3 -march=native`), если `--backend` не задан, цель host и `clang`
  доступен (`BPC_CLANG`, `PATH` или стандартные пути); иначе используется
  native. Debug-режим всегда native, `--backend native` — ручной выбор.
  Явный `--backend llvm` требует `clang` всегда (иначе ошибка
  `LLVM backend requires \`clang\`...`).
- `/dev/null`, пути с обратными слэшами и кодировка консоли зависят от ОС;
  примеры используют временные файлы в текущем каталоге/`%TEMP%`.
- `bpc doctor` проверяет сборку PE и ELF на любом хосте и печатает строку
  `llvm:` (доступность `clang`), но не запускает не-host образ.
