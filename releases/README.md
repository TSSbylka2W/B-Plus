# Релизы B+

Готовые сборки компилятора и заметки по версиям. Одна папка на версию.

| Версия | Что внутри |
|--------|------------|
| [`0.2.2/`](0.2.2/NOTES.md) | `NOTES.md`, `TEST-REPORT.md`, `bpc-0.2.2-windows-x64.zip`, `bpc-0.2.2-linux-x64.zip`, `SHA256SUMS.txt` |
| [`0.2.1/`](0.2.1/NOTES.md) | `NOTES.md`, `TEST-REPORT.md` (архив не сохранён) |
| [`0.2.0/`](0.2.0/NOTES.md) | `NOTES.md`, `TEST-REPORT.md` (архив не сохранён) |
| [`0.1.0/`](0.1.0/NOTES.md) | `NOTES.md`, `TEST-REPORT.md` (архив не сохранён) |

Вся история версий одним файлом — [HISTORY.md](HISTORY.md). Канонический
changelog на английском — [../CHANGELOG.md](../CHANGELOG.md).

## Что лежит в архиве

`bpc-<version>-<platform>-x64.zip`: `bin/bpc(.exe)`, `examples/`, `docs/`,
`AGENTS/`, `releases/` (заметки и отчёты, без самих архивов), `README.md`,
`LICENSE`, `CHANGELOG.md`.

## Как собран 0.2.2

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 check     # doctor, strict, E2E
powershell -ExecutionPolicy Bypass -File build.ps1 package   # windows
powershell -ExecutionPolicy Bypass -File tools\package.ps1 -Target linux
```

Обе сборки — `ReleaseSafe`, Zig 0.14.1, с коммита, на котором зелёный
`build.ps1 check`: `Strict 53/53`, E2E `17/17` (Windows PE) и `17/17`
(ELF-образы). Подробности — [0.2.2/TEST-REPORT.md](0.2.2/TEST-REPORT.md).

## Проверка архива

```powershell
Get-FileHash releases\0.2.2\bpc-0.2.2-windows-x64.zip -Algorithm SHA256
Expand-Archive releases\0.2.2\bpc-0.2.2-windows-x64.zip -DestinationPath C:\B-Plus-0.2.2
C:\B-Plus-0.2.2\bin\bpc.exe --version   # bpc 0.2.2
C:\B-Plus-0.2.2\bin\bpc.exe doctor      # Compiler stability: OK
```

Linux-архив собран кросс-компиляцией под `x86_64-linux-gnu`; проверяется
запуском `bin/bpc doctor` на Linux-машине.

## Новая версия

1. Поднять версию в `zig/src/compiler/version.zig`, дописать `CHANGELOG.md`.
2. `build.ps1 check` → `build.ps1 package` (+ `tools/package.ps1 -Target linux`).
3. Скопировать архивы в `releases/<version>/`, посчитать `SHA256SUMS.txt`,
   положить `NOTES.md` и `TEST-REPORT.md`, обновить таблицы здесь и в
   [HISTORY.md](HISTORY.md).
