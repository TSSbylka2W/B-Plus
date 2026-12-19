# Живое демо: E0418–E0428

## Подготовка (один раз, до защиты)

```powershell
cd C:\B-Plus
cargo "+stable-x86_64-pc-windows-gnu" build -p bpc-cli --bin bpc
```

Проверка, что всё собрано и тесты зелёные:

```powershell
cargo "+stable-x86_64-pc-windows-gnu" test -p bpc-strict
```

## Запуск демо одной командой

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File demo\run-demo.ps1
```

Скрипт по очереди запускает `bpc strict` на файлах из `demo/errors/`
(ожидаемы ошибки), затем на исправленных версиях из `demo/fixed/`
(ожидаем `ok`), и в конце запускает `demo/fixed/fixed_total.bplus`
(вывод `55` и `3`).

## Что происходит на экране

| Файл | Код | Суть |
|------|-----|------|
| `demo/errors/e0418_lock_wait.bplus` | `E0418` | `net_tcp_accept` вызывается между `mutex_lock` и `mutex_unlock` |
| `demo/errors/e0419_send_incomplete.bplus` | `E0419` | результат `net_send` проверен только на `< 0`, а не на полные 4 байта |
| `demo/errors/e0420_unjoined_task.bplus` | `E0420` | `thread_spawn` без `thread_join` |
| `demo/errors/e0421_allocation_limit.bplus` | `E0421` | `mem_alloc(20000000)` выше лимита 16 MiB |
| `demo/errors/e0422_missing_timeout.bplus` | `E0422` | `net_tcp_connect(80)` без явного таймаута |
| `demo/errors/e0423_free_in_flight.bplus` | `E0423` | `mem_free(buf)` до завершения `net_iocp_recv` |
| `demo/errors/e0424_discarded_bool.bplus` | `E0424` | выражение `1 == 2` отброшено |
| `demo/errors/e0425_infinite_loop.bplus` | `E0425` | `loop` без `break` |
| `demo/errors/e0425_recursion.bplus` | `E0425` | рекурсивный `fib` без бюджета глубины |
| `demo/errors/e0426_stack_frame.bplus` | `E0426` | локальный массив `[9000]i64` требует 72000 байт > 65536 |
| `demo/errors/e0427_assert.bplus` | `E0427` | `assert(ok)` в total-функции |
| `demo/errors/e0428_reuse_in_flight.bplus` | `E0428` | `mem_write_u8(buf, 0, 1)` пока `net_iocp_recv` в полёте |

Исправленные версии в `demo/fixed/`:

- `fixed_e0418_lock_wait.bplus` — `mutex_unlock` до сетевого ожидания.
- `fixed_e0419_send_complete.bplus` — проверка `sent == 4`.
- `fixed_e0420_joined_task.bplus` — `thread_join(t)`.
- `fixed_e0423_e0428_iocp.bplus` — `net_iocp_wait`, затем чтение буфера и `mem_free`.
- `fixed_io_uring.bplus` — та же дисциплина для `io_uring_*`: `io_uring_wait`, затем освобождение.
- `fixed_total.bplus` — итеративный `fib`, ограниченный `loop` с `break`, использованный `bool`; выводит `55` и `3`.

## Сценарий выступления (5–7 минут)

1. **0:00–0:30.** «Показываю не презентацию, а компилятор. Все ошибки ниже
   ловятся до запуска программы, у каждой есть стабильный код.»
2. **0:30–1:30.** Запустить `demo\run-demo.ps1` (или первые файлы вручную):
   `E0418`, `E0419`, `E0422` — сеть, блокировки, таймауты и обязательства
   отправки.
3. **1:30–2:30.** `E0420`, `E0421` — задачи и жёсткие лимиты памяти.
4. **2:30–3:30.** `E0423`, `E0428` — асинхронные буферы ядра: IOCP и
   `io_uring`; показать `fixed_e0423_e0428_iocp.bplus` и `fixed_io_uring.bplus`.
5. **3:30–5:00.** `E0424`–`E0427` — total functions: must-use `bool`,
   завершение циклов и рекурсии, бюджет стека, запрет `assert`.
6. **5:00–6:00.** Финальный `fixed_total.bplus` печатает `55` и `3`; напомнить,
   что те же правила применяются ко всем примерам (`checks_every_example_file`).

## Отдельные команды для показа вручную

```powershell
.\target\debug\bpc.exe strict demo\errors\e0423_free_in_flight.bplus
.\target\debug\bpc.exe strict demo\errors\e0428_reuse_in_flight.bplus
.\target\debug\bpc.exe strict demo\fixed\fixed_e0423_e0428_iocp.bplus
.\target\debug\bpc.exe strict demo\fixed\fixed_io_uring.bplus
.\target\debug\bpc.exe run demo\fixed\fixed_total.bplus
```

Ожидаемый результат: первые две команды печатают `error[E0423]` и
`error[E0428]` и завершаются с ненулевым кодом; следующие две печатают `ok`;
последняя — `55` и `3`.

## Если что-то пошло не так

- Убедиться, что используется свежий `target\debug\bpc.exe` (пересобрать
  командой из раздела «Подготовка»).
- `E0422` у `e0419` не будет: сокет получает таймаут через
  `net_set_timeout`, а `E0419` остаётся главной диагностикой.
- В `demo/errors/e0419_send_incomplete.bplus` дополнительно печатается `E0413`
  (ранний `return` без закрытия сокета) — это нормально и показывает, что
  анализатор видит несколько нарушений сразу.
