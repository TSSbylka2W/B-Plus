# Релизы B+

Готовые сборки компилятора, по одной папке на версию. Внутри — архив с `bpc`,
`examples/`, `docs/`, `AGENTS/`, `README.md`, `LICENSE` и `CHANGELOG.md`,
рядом — `SHA256SUMS.txt`.

| Версия | Windows x64 | Linux x64 |
|--------|-------------|-----------|
| `0.2.2` | `0.2.2/bpc-0.2.2-windows-x64.zip` | `0.2.2/bpc-0.2.2-linux-x64.zip` |

## Как собрано

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 check     # doctor, strict, E2E
powershell -ExecutionPolicy Bypass -File build.ps1 package   # windows
powershell -ExecutionPolicy Bypass -File tools\package.ps1 -Target linux
```

Обе сборки — `ReleaseSafe`, Zig 0.14.1, из коммита, на котором зелёный
`build.ps1 check`: `Strict 53/53`, E2E `17/17` (Windows PE) и `17/17`
(ELF-образы).

## Проверка архива

```powershell
Get-FileHash releases\0.2.2\bpc-0.2.2-windows-x64.zip -Algorithm SHA256
Expand-Archive releases\0.2.2\bpc-0.2.2-windows-x64.zip -DestinationPath C:\B-Plus-0.2.2
C:\B-Plus-0.2.2\bin\bpc.exe --version   # bpc 0.2.2
C:\B-Plus-0.2.2\bin\bpc.exe doctor      # Compiler stability: OK
```

Linux-архив собран кросс-компиляцией под `x86_64-linux-gnu`; проверяется
запуском `bin/bpc doctor` на Linux-машине.
