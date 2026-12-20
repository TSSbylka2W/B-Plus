# Зависимости и автономность B+

## Что нужно для сборки компилятора

| Инструмент | Зачем | Обязателен |
|------------|-------|------------|
| Rust stable (edition 2024) + Cargo | сборка workspace `crates/` | да |
| `clang` (`BPC_CLANG`, `PATH` или стандартные каталоги) | `bpc run/build --release` (LLVM-ветка по умолчанию), `--backend llvm`, компиляция `.ll` | нет |

На Windows в этой среде используется тулчейн
`stable-x86_64-pc-windows-gnu`; отдельных `rust-toolchain.toml` и внешних
зависимостей нет. На Linux достаточно обычного `stable` Cargo.

В workspace нет внешних крейтов: `Cargo.lock` содержит только 16 крейтов
`bpc-*`. Каталог `fuzz/` исключён из workspace, использует `libfuzzer-sys`
и не нужен для обычной сборки. Старая Zig-реализация в `zig/` и скрипты
`build.ps1`/`bpc.bat` не требуются для сборки текущего `bpc`.

## Что нужно для компиляции и запуска программ B+

Для нативного пути (`bpc run`, `bpc check`, `bpc strict`, `bpc dll` и т. д.)
внешние инструменты не нужны:

- нет LLVM, Clang, lld/lld-link, MSVC, Windows SDK, libc, CRT, CMake, Make;
- нет импорт-библиотек и объектных файлов: PE32+ и ELF64 пишутся байтами в
  `bpc-backend` (`pe.rs`, `elf.rs`, `codegen*.rs`);
- рантайм (печать, файлы, память, строки, сеть, потоки, атомики, stdin)
  встроен в генерируемый образ.

Исключение — опциональный LLVM-путь: `bpc emit-llvm` генерирует IR без
`clang`, а `bpc run/build --release` и явный `--backend llvm` вызывают
`clang -O3 -march=native`. `clang` ищется в `BPC_CLANG`, затем в `PATH`, затем
в стандартных местах (`C:\tools\llvm-mingw\bin\clang.exe`,
`C:\Program Files\LLVM\bin\clang.exe`, `/usr/bin/clang` и др.). Если `clang`
не найден, `--release` автоматически откатывается на нативный `bpc-backend`;
явный `--backend llvm` без `clang` завершается ошибкой. Debug-режим всегда
нативный. `bpc doctor` печатает строку `llvm: available (<path>)` или
`llvm: unavailable (release falls back to native)`.

## Зависимости сгенерированных образов

| Платформа | Что использует образ |
|-----------|----------------------|
| Windows PE32+ (`.exe`/`.dll`) | только системные `kernel32.dll` (16 функций) и `ws2_32.dll` (19 функций), импорт через IAT; без CRT/MSVC |
| Linux ELF64 | статический `ET_EXEC`, один загружаемый сегмент, raw syscall'ы (`io_uring`, `clone`/`wait4`); без libc и `PT_INTERP` |

Windows-импорт: `GetStdHandle`, `WriteFile`, `ReadFile`, `ExitProcess`,
`CreateFileA`, `CloseHandle`, `GetFileSizeEx`, `DeleteFileA`, `VirtualAlloc`,
`SetConsoleOutputCP`, `CreateThread`,
`WaitForSingleObject`, `CreateIoCompletionPort`, `GetQueuedCompletionStatus`,
`GetLastError`, `SetFileCompletionNotificationModes` (kernel32) и
`WSAStartup`, `socket`, `bind`, `listen`, `accept`, `connect`, `send`, `recv`,
`sendto`, `recvfrom`, `closesocket`, `ioctlsocket`, `getsockname`, `setsockopt`,
`WSARecv`, `WSASend`, `WSAGetLastError`, `select`, `getsockopt` (ws2_32).

## Системная граница `bpc-sys`

`crates/bpc-sys` — Rust-обёртка над сокетами, таймаутами, событиями
(IOCP/epoll/io_uring) и SIMD-контрольными суммами. Она использует `std` и
платформенные API; в ней же единственное разрешённое место для `unsafe` —
raw syscall'ы Linux `io_uring`/`clone`, SIMD-интринсики AVX2/SSE2/SSE4.2
с `// SAFETY:`. Внешних C-библиотек нет.

`crates/bpc-proto` содержит протокольные типы и функции (IP/TCP/UDP заголовки,
HTTP, WebSocket, контрольные суммы) и используется тестами/инструментами.
`bpc-vm` — отдельная байткод-машина для проверки семантики; нативный путь
`bpc run` её не использует.

## Проверка автономности

1. `cargo tree --workspace --edges normal` должен показывать только `bpc-*`.
2. `bpc doctor` собирает самопроверочную программу в PE и ELF без внешних
   инструментов, проверяет непустые образы и печатает доступность `clang`
   строкой `llvm:`.
3. `tests/e2e/run.ps1 -Bpc .\target\debug\bpc.exe` прогоняет 79 кейсов на
   Windows; `-Target linux` — 76 (3 Windows-only пропускаются),
   проверяя ELF-образы структурно.
4. `tools/check_dependencies.ps1` — вспомогательный legacy-скрипт проверки
   импортов PE/ELF; на него нельзя опираться как на часть текущего CI.

Legacy-скрипты `tools/bootstrap.ps1`, `tools/build_runtime.ps1`,
`tools/release.ps1`, `tools/sync.ps1`, `tools/clone.ps1`, `tools/git-setup.ps1`
относятся к Zig-эпохе и текущей сборке не нужны.
