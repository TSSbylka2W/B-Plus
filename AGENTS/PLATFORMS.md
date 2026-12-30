# Платформы: PE32+ и ELF64 из одного `.bplus`

Один исходник компилируется в Windows PE32+ и Linux ELF64. Условной
компиляции в языке нет: различие платформ задаётся целевой функцией
`target ∈ {windows, linux, x86_64-none}` и инкапсулировано в бэкенде,
рантайме и ABI. Формальная модель образа — [../docs/FORMAL.md](../docs/FORMAL.md),
§8.9.

## 1. Выбор цели

```powershell
.\target\debug\bpc.exe run examples\hello.bplus                  # цель хоста
.\target\debug\bpc.exe run examples\hello.bplus --target windows # PE32+
.\target\debug\bpc.exe run examples\hello.bplus --target linux   # ELF64
.\target\debug\bpc.exe run examples\hello.bplus --target linux -o hello-linux
.\target\debug\bpc.exe run examples\freestanding_kernel.bplus --freestanding --flat --base 0x100000 -o kernel.bin
```

```text
target(flags) =
  x86_64-none, если --freestanding ∨ --target x86_64-none | none | freestanding
  windows,     если --target windows | win
  linux,       если --target linux
  host,        иначе (cfg!(windows) → windows, cfg!(unix) → linux)
```

- `bpc run` исполняет образ тогда и только тогда, когда `target = host` и
  `target ≠ x86_64-none`.
- Не-host цель: образ компилируется; при `-o`/`--output` записывается, затем
  возвращается ошибка `cannot run <Target> image on this host` (код 1).
  Без `-o` файл не пишется. Это контракт CLI, а не сбой компиляции.
- `--backend llvm` требует `target = host`: иначе
  `LLVM backend supports only the host target, not <Target>`.
- Freestanding-образ не запускается: после записи `-o` — код 1 и
  `cannot run a freestanding image on this host`.

## 2. Сравнение целей

| Свойство | Windows | Linux | `x86_64-none` |
|----------|---------|-------|----------------|
| Формат | PE32+ (`.exe`, `.dll`) | ELF64 `ET_EXEC` | ELF64 или flat |
| Бэкенд | `codegen_pe.rs`, `codegen_dll.rs`, `pe.rs` | `codegen.rs`, `elf.rs` | `codegen_free.rs`, `elf.rs::image_at` |
| Вызовы | Win64: `rcx, rdx, r8, r9` + shadow space | SysV: `rdi, rsi, rdx, rcx, r8, r9` | SysV |
| Импорты | `kernel32.dll` (38), `kernelbase.dll` (3), `ws2_32.dll` (19) | нет; raw syscall | нет |
| База | `0x140000000` | `0x400000` | `--base` (по умолчанию `0x100000`) |
| Вход | стартер в `.text` | стартер, `exit(60)` | `--entry` или первая из `_start`, `__bpc_main`, `main` |
| ASLR/reloc | выключены | нет (`ET_EXEC`) | нет |

## 3. PE32+

### 3.1. Заголовки и секция

- PE32+ x64, консольная подсистема (3), машина `0x8664`.
- Один раздел `.text`: `VirtualAddress = 0x1000`, `file_alignment = 0x200`,
  `section_alignment = 0x1000`, `SizeOfHeaders = 0x200`.
- База `0x140000000`; `DYNAMIC_BASE` выключен; таблицы релокаций нет:
  `image_base` фиксирован, ASLR не применяется.
- Адрес входа: `entry = base + 0x1000 + entry_offset`.

### 3.2. Импорт

Все Windows-образы (exe и dll) импортируют три библиотеки; источник
истины — `crates/bpc-backend/src/imports.rs`:

```text
kernel32.dll   : 38 функций
  GetStdHandle, WriteFile, ReadFile, ExitProcess, CreateFileA, CloseHandle,
  GetFileSizeEx, CreateFileMappingA, MapViewOfFile, UnmapViewOfFile,
  DeleteFileA, VirtualAlloc, SetConsoleOutputCP, CreateThread,
  WaitForSingleObject, CreateIoCompletionPort, GetQueuedCompletionStatus,
  GetLastError, SetFileCompletionNotificationModes, LoadLibraryA,
  GetProcAddress, VirtualAllocExNuma, SetThreadGroupAffinity,
  CreateDirectoryA, GetFileAttributesA, FindFirstFileA, FindNextFileA,
  FindClose, CreateProcessW, CreatePipe, MultiByteToWideChar,
  TerminateProcess, GetExitCodeProcess, PeekNamedPipe, GetTickCount64,
  CreateJobObjectW, SetInformationJobObject, AssignProcessToJobObject
kernelbase.dll : 3 функции
  WaitOnAddress, WakeByAddressSingle, WakeByAddressAll
ws2_32.dll     : 19 функций
  WSAStartup, socket, bind, listen, accept, connect, send, recv, sendto,
  recvfrom, closesocket, ioctlsocket, getsockname, setsockopt, WSARecv,
  WSASend, WSAGetLastError, select, getsockopt
```

```text
TOTAL           = 38 + 3 + 19 = 60 слотов IAT
DESCRIPTOR_SIZE = 80   = 4 записи IMAGE_IMPORT_DESCRIPTOR × 20 байт
                        (3 библиотеки + нулевой терминатор)
IAT_SIZE        = 480  = 60 × 8 байт
```

Утверждения «только `kernel32`», «18 + 3 + 19 = 40», «16 + 19 = 35»,
«descriptor 60», «IAT 320/336» — устаревшие и не соответствуют коду.

### 3.3. Точка входа и DLL

- Стартер: выравнивание стека, `SetConsoleOutputCP(65001)`,
  `WSAStartup(0x0202)`, вызов `__bpc_main` или `main`, `ExitProcess(0)`.
- `bpc dll`: PE32+ DLL, characteristics `0x2022` (у exe `0x0022`), stub
  `DllMain` возвращает 1, экспорты — `export fn` плюс `-exports`/`--exports`;
  имя модуля — из имени выходного файла, по умолчанию `<input>.dll`.
  Сборка возможна на любом хосте, исполнение — только на Windows.
- Потоки, синхронизация и сеть идут через импортированные WinAPI/Winsock;
  динамический FFI (`dll_open`, `dll_sym`, `c_call`) запрещён (`E0450`).

## 4. ELF64

- `ET_EXEC`, little-endian, `EM_X86_64` (62), base `0x400000`.
- Заголовок: ELF64 header 64 байта + один program header 56 байт = 120
  байт; код начинается с offset `0x100`.
- Один `PT_LOAD`: `p_flags = R|W|X = 7`, `p_offset = 0x100`,
  `p_vaddr = p_paddr = 0x400000`, `p_align = 0x1000`.
- `entry = base + 0x100 + entry_offset`; стартер вызывает
  `__bpc_main`/`main` и выполняет `exit(60)`.
- Нет `PT_INTERP`, libc, CRT, динамического линкера. Рантайм общается с
  ядром raw syscall'ами:
  - `io_uring_setup` (425), `io_uring_enter` (426), `io_uring_register` (427),
    `mmap` (9), `munmap` (11);
  - `thread_spawn`/`thread_join` — `clone` (56), `wait4` (61).
- На Linux-хосте `bpc run` создаёт временный файл, выставляет `0o755`,
  запускает и удаляет; код возврата процесса становится кодом `bpc`.

## 5. Freestanding (`x86_64-none`)

```text
bpc run <file> --freestanding [-o <image>] [--flat] [--base <addr>] [--entry <name>]
```

- Без `--flat` пишется ELF64 (`image_at`) с `base` (по умолчанию `0x100000`,
  требуется `base ≡ 0 (mod 0x1000)`) и
  `e_entry = base + 0x100 + entry_offset`.
- С `--flat` — только код по адресу `base`, без ELF-заголовка.
- Доступны только не-сисколл builtin'ы: `len`, строковые без аллокаций,
  память/арены, атомики, мьютексы, `asm!`/привилегированные инструкции,
  `mmio_*`. `print*`, файлы, сеть, `read_i64`, `mem_alloc`, `str_concat`,
  события отклоняются: `... is not available in freestanding mode`.
- `asm!` и интринсики `cli`/`sti`/`hlt`/`iretq`/`inb`/`outb`/`lgdt`/`lidt`/
  `read_cr0..4`/`write_cr0..4`, `mmio_read_u8..u64`/`mmio_write_u8..u64`,
  `std/mmio.bplus` доступны и в обычных native-целях (SysV: `rdi/rsi`;
  Win64: `rcx/rdx`); VM их отклоняет.

## 6. Инварианты платформенного слоя

1. `image(target)` — чистая функция от MIR и `target`: один MIR даёт
   детерминированные байты для каждой цели.
2. Ни один native-образ (кроме `x86_64-none`) не вызывает внешних
   процессов при компиляции; линкер и ассемблер не используются.
3. Размеры таблиц импорта фиксированы константами
   `TOTAL=60`, `DESCRIPTOR_SIZE=80`, `IAT_SIZE=480` и проверяются тестами
   `pe.rs`/`backend_tests.rs`.
4. На Windows-хосте ELF-образ не исполняется: корректность проверяется
   структурно (`Test-ElfImage`: magic, class, data, type, machine, program
   headers, `e_entry` внутри `PT_LOAD`).
5. `bpc run` не запускает образ при `target ≠ host`; файл остаётся только
   при явном `-o`.

## 7. Проверка кросс-цели в E2E

```powershell
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

- Windows-цель: 82 кейса `cases.txt` (включая 2 LLVM, 1 freestanding,
  3 Windows-only: `threads`, `atomics`, `thread_pool`).
- Linux-цель: 79 кейсов; 3 Windows-only пропускаются по 6-му полю `windows`.
  `ffi_forbidden` проверяет `E0450` на обеих целях.
- На Windows-хосте Linux-кейсы проверяются структурно: `bpc run --target
  linux -o <tmp>` возвращает код 1 `cannot run`, файл проходит
  `Test-ElfImage`. Для кейсов с ненулевым ожидаемым кодом (`bounds_fail`)
  допустим compile-time отказ с `error[E....]` без образа.
- LLVM-кейсы (`stage6_llvm_hybrid`, `stage9_unified_llvm`): при `clang` в
  `PATH` — `bpc run --backend llvm` и сверка вывода; иначе
  `bpc emit-llvm` и проверка маркеров IR (`target triple =`,
  `define i32 @main`, `@bpc_rt_`, `nounwind willreturn`, `!range`, `noalias`,
  `alias.scope`, `fastcc`, `@llvm.assume`, `align 16`).
- `freestanding_kernel`: ELF с `--base 0x200000`, `e_entry = 0x200100`;
  flat с `--flat --base 0x100000`: нет ELF-магии, размер равен
  `size(elf) - 0x100`.

## 8. Выбор бэкенда

```text
release_llvm ⇔ --release ∧ backend = none ∧ target = host ∧ clang_available
native       ⇔ ¬release_llvm
backend = llvm ⇒ clang_available ∧ target = host ∧ ¬freestanding
```

Debug всегда native; `--release` с не-host целью или freestanding
автоматически native; `--backend llvm` без `clang` завершается ошибкой
`LLVM backend requires \`clang\`...`. `clang_available` определяется
поиском `BPC_CLANG` → `PATH` → стандартные каталоги с проверкой
`clang --version`.

`bpc doctor` собирает PE и ELF из встроенного примера на любом хосте и
печатает `llvm:` (доступность `clang`), но не исполняет не-host образ.
