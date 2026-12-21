# Зависимости и автономность

## 1. Замыкание зависимостей

```text
Dep(workspace) = { bpc-* }              (16 крейтов, path-зависимости)
Dep(bpc-sys)   = { std, core }
Dep(fuzz)      = { libfuzzer-sys }      (вне workspace, для fuzz-корпуса)
```

`Cargo.lock` содержит только 16 крейтов `bpc-*`; внешних крейтов в
workspace нет. `fuzz/` исключён из workspace и для обычной сборки не нужен.
`rust-toolchain.toml` отсутствует.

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
| Windows PE32+ (`.exe`/`.dll`) | `kernel32.dll` (18), `kernelbase.dll` (3), `ws2_32.dll` (19) через IAT; без CRT/MSVC |
| Linux ELF64 | нет; статический `ET_EXEC`, один `PT_LOAD`, raw syscall (`io_uring`, `clone`/`wait4`); без libc и `PT_INTERP` |
| `x86_64-none` | нет; без импортов и сисколлов |

Полная таблица импорта Windows (`crates/bpc-backend/src/imports.rs`):

```text
kernel32.dll (18): GetStdHandle, WriteFile, ReadFile, ExitProcess, CreateFileA,
  CloseHandle, GetFileSizeEx, DeleteFileA, VirtualAlloc, SetConsoleOutputCP,
  CreateThread, WaitForSingleObject, CreateIoCompletionPort,
  GetQueuedCompletionStatus, GetLastError,
  SetFileCompletionNotificationModes, LoadLibraryA, GetProcAddress
kernelbase.dll (3): WaitOnAddress, WakeByAddressSingle, WakeByAddressAll
ws2_32.dll (19): WSAStartup, socket, bind, listen, accept, connect, send, recv,
  sendto, recvfrom, closesocket, ioctlsocket, getsockname, setsockopt, WSARecv,
  WSASend, WSAGetLastError, select, getsockopt
```

```text
TOTAL = 40, DESCRIPTOR_SIZE = 80 (4 × 20), IAT_SIZE = 320 (40 × 8)
```

## 4. Системная граница `bpc-sys` и вспомогательные крейты

- `crates/bpc-sys` — обёртка над сокетами, таймаутами, событиями
  (IOCP/epoll/io_uring) и SIMD-контрольными суммами. Использует только
  `std` и платформенные API; внешних C-библиотек нет. Единственное место
  `unsafe`: Linux `io_uring`/`clone`, SIMD-интринсики AVX2/SSE2/SSE4.2 с
  `// SAFETY:`.
- `crates/bpc-proto` — протокольные типы и функции (IP/TCP/UDP-заголовки,
  HTTP, WebSocket, контрольные суммы) для тестов и инструментов.
- `bpc-vm` — байткод-машина для семантических и дифференциальных тестов;
  нативный путь `bpc run` её не использует.

## 5. Проверка автономности

1. `cargo tree --workspace --edges normal` показывает только `bpc-*`.
2. `bpc doctor` собирает встроенный пример в PE и ELF без внешних
   инструментов, проверяет размеры ≥ 64 байт и печатает `llvm:`.
3. E2E: Windows — 80 кейсов, Linux-цель — 77 (3 Windows-only пропущены),
   ELF на Windows-хосте проверяются структурно.
4. Временные файлы E2E находятся в `target/e2e-tmp` и удаляются после
   прогона.
