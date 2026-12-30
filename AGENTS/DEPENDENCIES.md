# Зависимости и автономность

## 1. Замыкание зависимостей

```text
Dep(workspace) = { bpc-*, wgpu, pollster }   (24 path-крейта; внешние —
                                              только в bpc-neuro для WebGPU)
Dep(bpc-core)  = { std, core }                (остальные 23 крейта)
Dep(bpc-sys)   = { std, core }                (платформенные API, без C-библиотек)
Dep(fuzz)      = { libfuzzer-sys }            (вне workspace, для fuzz-корпуса)
```

`Cargo.lock` содержит 24 крейта `bpc-*` и транзитивное замыкание
`wgpu = "30.0.2"` / `pollster = "1.0"` (149 пакетов), нужное только
`bpc-neuro`/`bpc-cli` для WebGPU/WGSL (`gpu_snn`, `gpu_brain`). Ядро
компилятора и `bpc-sys` внешних крейтов не используют. `fuzz/` исключён из
workspace и для обычной сборки не нужен. `rust-toolchain.toml` отсутствует.

| Инструмент | Назначение | Обязателен |
|------------|------------|------------|
| Rust stable (edition 2024) + Cargo | сборка `crates/` | да |
| `clang` (`BPC_CLANG`, `PATH`, стандартные каталоги) | `--release` на host-цели, `--backend llvm`, компиляция `.ll` | нет |

На Windows используется `+stable-x86_64-pc-windows-gnu`; на Linux — обычный
`stable`.

## 2. Что нужно для программ B-Plus

Нативный путь (`bpc run`, `build`, `check`, `strict`, `dll`, `hlsl`,
`emit-llvm` без компиляции) не вызывает внешних инструментов:

- нет LLVM, Clang, lld/lld-link, MSVC, Windows SDK, libc, CRT, CMake, Make;
- нет объектных файлов и импорт-библиотек: PE32+ и ELF64 пишутся байтами
  в `bpc-backend` (`pe.rs`, `elf.rs`, `codegen*.rs`);
- рантайм (печать, файлы, память, строки, сеть, потоки, атомики, stdin)
  встроен в образ.

Исключение — LLVM-путь:

```text
bpc emit-llvm              : MIR → LLVM IR, без clang
bpc run/build --release    : host ∧ clang ⇔ clang -O3 -march=native
bpc run/build --backend llvm : требует clang ∧ host ∧ ¬freestanding
```

Поиск `clang`: `BPC_CLANG` → `PATH` → стандартные места
(`C:\tools\llvm-mingw\bin`, `C:\Program Files\LLVM\bin`,
`C:\Program Files (x86)\LLVM\bin`, `/usr/bin` и др.), с проверкой
`clang --version`. Если `clang` не найден, `--release` откатывается на
`bpc-backend`; явный `--backend llvm` завершается ошибкой. Debug-режим всегда
нативный. `bpc doctor` печатает `llvm: available (<path>)` или
`llvm: unavailable (release falls back to native)`.

## 3. Зависимости генерируемых образов

| Платформа | Внешние зависимости |
|-----------|---------------------|
| Windows PE32+ (`.exe`/`.dll`) | `kernel32.dll` (38), `kernelbase.dll` (3), `ws2_32.dll` (19) через IAT; без CRT/MSVC |
| Linux ELF64 | нет; статический `ET_EXEC`, один `PT_LOAD`, raw syscall (`io_uring`, `clone`/`wait4`); без libc и `PT_INTERP` |
| `x86_64-none` | нет; без импортов и сисколлов |

Полная таблица импорта Windows (`crates/bpc-backend/src/imports.rs`):

```text
kernel32.dll (38): GetStdHandle, WriteFile, ReadFile, ExitProcess, CreateFileA,
  CloseHandle, GetFileSizeEx, CreateFileMappingA, MapViewOfFile,
  UnmapViewOfFile, DeleteFileA, VirtualAlloc, SetConsoleOutputCP,
  CreateThread, WaitForSingleObject, CreateIoCompletionPort,
  GetQueuedCompletionStatus, GetLastError,
  SetFileCompletionNotificationModes, LoadLibraryA, GetProcAddress,
  VirtualAllocExNuma, SetThreadGroupAffinity, CreateDirectoryA,
  GetFileAttributesA, FindFirstFileA, FindNextFileA, FindClose,
  CreateProcessW, CreatePipe, MultiByteToWideChar, TerminateProcess,
  GetExitCodeProcess, PeekNamedPipe, GetTickCount64, CreateJobObjectW,
  SetInformationJobObject, AssignProcessToJobObject
kernelbase.dll (3): WaitOnAddress, WakeByAddressSingle, WakeByAddressAll
ws2_32.dll (19): WSAStartup, socket, bind, listen, accept, connect, send, recv,
  sendto, recvfrom, closesocket, ioctlsocket, getsockname, setsockopt, WSARecv,
  WSASend, WSAGetLastError, select, getsockopt
```

```text
TOTAL = 60, DESCRIPTOR_SIZE = 80, IAT_SIZE = 480 (60 × 8)
```

## 4. Системная граница `bpc-sys` и вспомогательные крейты

- `crates/bpc-sys` — обёртка над сокетами, таймаутами, событиями
  (IOCP/epoll/io_uring), SIMD-контрольными суммами (`simd.rs`) и
  динамической загрузкой CUDA Driver API (`nvcuda.rs`: `LoadLibraryA` /
  `dlopen`, без линковки с CUDA). Использует только `std` и платформенные
  API; внешних C-библиотек нет. `unsafe` локализован в Linux
  `io_uring`/`clone`, SIMD-интринсиках AVX2/SSE2/SSE4.2 и динамической
  загрузке `nvcuda`, везде с `// SAFETY:`.
- `crates/bpc-proto` — протокольные типы и функции (IP/TCP/UDP-заголовки,
  HTTP, WebSocket, контрольные суммы) для тестов и инструментов.
- `bpc-vm` — байткод-машина для семантических и дифференциальных тестов;
  нативный путь `bpc run` её не использует.
- `bpc-neuro` — единственный крейт с внешними Rust-зависимостями:
  `wgpu`/`pollster` для WebGPU/WGSL (`gpu_snn`, `gpu_brain`); при
  отсутствии GPU/адаптера используются CPU-эталоны. `bpc-cli` линкует
  `bpc-neuro`, поэтому `cargo tree -p bpc-cli` показывает это замыкание;
  нативный рантайм сгенерированных программ от него не зависит.

## 5. Проверка автономности

1. `cargo tree --workspace --edges normal` показывает `bpc-*` и внешние
   `wgpu`/`pollster` только в поддереве `bpc-neuro`/`bpc-cli`; остальные
   крейты зависят только от `bpc-*` и `std`.
2. `bpc doctor` собирает встроенный пример в PE и ELF без внешних
   инструментов, проверяет размеры ≥ 64 байт и печатает `llvm:`.
3. E2E: Windows — 82 кейса, Linux-цель — 79 (3 Windows-only пропущены),
   ELF на Windows-хосте проверяются структурно.
4. Временные файлы E2E находятся в `target/e2e-tmp` и удаляются после
   прогона.
