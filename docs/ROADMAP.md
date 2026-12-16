# Roadmap: B+ → production

Цель: эргономика Python + производительность C, два поддомена (METAL/PLAN), готовность к презентации.

## Definition of done

- [x] чистый `git clone` + `zig build` без ручных шагов;
- [x] `zig build test` и E2E зелёные, CI блокирует регрессии;
- [x] нет жёстко прописанных путей (линкер, SDK, тулчейн);
- [x] версия зафиксирована (`0.1.0`, Zig 0.14.1), есть CHANGELOG;
- [ ] каждая конструкция из README работает или помечена WIP;
- [x] спека языка, примеры, бенчмарки;
- [x] `bpc doctor` проходит на чистой машине.

## Вехи

| Веха | Содержание | Статус |
|------|------------|--------|
| P0. Воспроизводимая сборка | `minrt.obj` из `minrt.c`, встроенные рантаймы, CI, `.gitignore` | ✅ |
| P1. Реальные тесты | unit в сборке, E2E на примерах, `examples/`, доки тестов | ✅ |
| P2. METAL до уровня C | кодоген из типизированного AST, struct/указатели/массивы/касты | 🟡 |
| P3. PLAN-рантайм | event loop, guard'ы, тела переходов, `Self`, `exit`, `always`, stdin | ✅ |
| P4. Поставка | свой PE-writer, дистрибутив, semver, CHANGELOG, релизы | 🟡 |
| P5. Эргономика | `import`/модули, stdlib-lite, `bpc fmt`, диагностика | 🟡 |

## P1 — детали

- `examples/*.b+` и `tests/e2e/` добавлены;
- baseline подтверждён на локальном тулчейне; `continue-on-error` в CI убран;
- Windows-job гоняет `build.ps1 check`, Linux-job — сборку, unit, doctor,
  strict и E2E нативно.

## P2 — детали

- [x] переключить `.b+` на путь AST → HIR → THIR → BIR;
- [x] удалить `bir_bplus_frontend`: `.b+` компилируется только через verified
  pipeline, fallback и legacy-путь удалены;
- [x] реализовать приоритеты/ассоциативность из AST, struct + member access, указатели, касты, короткое замыкание;
- [x] массивы фиксированной длины `[N]T`: литерал, чтение/запись по индексу, zero-fill;
- [x] проверка границ `[N]T`: `0 <= i < N`, паника `134` при выходе за пределы;
- [x] `let`/`let mut`, варианты enum как константы, `match` по целым и enum;
- [x] поля структур с элементами `i64` (структура как массив слотов);
- [x] литералы структур: `Point { x: 1, y: 2 }`, порядок полей, zero-fill пропущенных;
- [x] поля структур не-`i64`, естественная раскладка, вложенные структуры и
  массивы в полях, авто-разыменование `&`/`&mut` при доступе к полям и индексам;
- [x] строгие проверки на этапе компиляции: константный выход за границы массива
  (`E0328`), деление на ноль константой (`E0329`), дубли полей (`E0330`), а также
  `bpc-strict` (`E0401`–`E0406`) включён в обычный pipeline;
- [x] срезы `[]T` и встроенная функция `len`;
- [x] диагностика с кодами и позициями.

## P3 — детали (закрыт)

- [x] убрать заглушку `__plan_event_dispatch` (`xor eax, eax; ret`):
  legacy-путь читает числовой id события через `read_i64`;
- [x] диспетчеризация переходов по `fire`: `plan_to_bir` резолвит переход и
  генерирует вызовы entry/exit-хуков;
- [x] `exit` и жизненный цикл состояния;
- [x] цель `-> Self` без повторного входа в состояние;
- [x] guard-функции и условия `[expr]` (`guard.b+`);
- [x] тело перехода `-> Target { ... }` и `Self { ... }` (`body.b+`);
- [x] переменные состояний между переходами: слоты `*T`, общие для
  `entry`/`exit`/guard/transition-хуков (`statevar.b+`);
- [x] `always` на рантайм-уровне: проверяется сразу после `entry` и после
  каждого перехода, цепочки с guard'ами (`always.b+`);
- [x] порядок обработчиков: несколько `on` с guard для одного события
  пробуются в порядке объявления (`guards_chain.b+`);
- [x] stdin → события (`fire stdin`), E2E `stdin_events.b+`;
- [x] базовый entry-dispatch и E2E `lock.b+` (переходы + exit).

## P4 — детали

- [x] свой PE-writer вместо `lld-link`;
- [x] `bpc` собирается под Windows и Linux;
- [x] дистрибутив `build.ps1 package`: `bpc` + `examples/` + `docs/` +
  `AGENTS/` + `README` + `LICENSE` + `CHANGELOG`;
- [x] semver `0.1.0` и `bpc --version`;
- [x] zip-архивы релиза в репозитории (`releases/<version>/`) и проверка на чистой машине;
- [x] GitLab CI (`.gitlab-ci.yml`): verify-linux, verify-windows, package;
- [ ] включить пайплайны в аккаунте (GitLab требует identity verification);
- [ ] веса `@hot` для раскладки ветвлений в PLAN-диспетчере (подсказка
  производительности, не семантика);
- [ ] бенчмарки и сравнение с C.

## P5 — детали

- [x] `import "path"` и модули: относительные пути, вложенные импорты,
  дедупликация/циклы по каноническому пути, `E0104` для ненайденного файла;
- [x] compile-time checks: constant arithmetic overflow (`E0331`) and
  out-of-range constant shift amounts (`E0332`) for all integer widths;
- [x] stdlib-lite: `print_bool`, `strlen`, `strcmp`, `abs_i64`, `min_i64`,
  `max_i64` на всех бэкендах и в VM, с проверкой типов на этапе компиляции;
- [x] `bpc fmt` (`-w`/`--write`): token-based formatter with four-space
  indentation, operator spacing, `{}`/`else`/`for` layout, preserved comments
  and syntax validation; idempotent on all examples;
- [x] `bpc explain <code> [--format=human|json|agent]` и `bpc bpl` (алиас
  `bpc bir`): каталог актуальных кодов ошибок Rust-компилятора
  (`E0001`, `E0101`–`E0702`) с человекочитаемым и JSON-выводом;
- [x] `bpc dll <file> [-o <output.dll>] [-exports a,b]`: PE32+ DLL с
  `DllMain`, импортами и отсортированной таблицей экспорта (`export fn` и
  `-exports`);
- [x] `bpc hlsl <file> [-o <output.hlsl>]`: генерация HLSL из pipeline
  (`Texture2D`/`RWTexture2D`/`StructuredBuffer`/`RWStructuredBuffer`,
  регистры `tN`/`uN`, `#include`, `[numthreads]`, `SV_DispatchThreadID`,
  проверка ресурсов и аргументов `dispatch`);
- [x] файловый ввод-вывод (`file_open`/`file_read`/`file_write`/`file_close`,
  `file_size`, `file_exists`, `file_remove`, `read_file`, `write_file`,
  `append_file`) и bump-аллокатор рантайма на Linux и Windows, в VM и
  нативных бэкендах, с примером `examples/file_io.b+`;
- [x] память и строки рантайма: `mem_alloc`/`mem_free`/`mem_copy`/`mem_set`/
  `mem_read_u8`/`mem_write_u8`/`mem_read_i64`/`mem_write_i64`, `str_concat`,
  `i64_to_string` в VM и нативных бэкендах (Linux и Windows), с примером
  `examples/memory_strings.b+`;
- [x] stdin-встроенная функция `read_i64()` (чтение строки и разбор целого) в VM
  и нативном x64-рантайме (Linux и Windows);
- [x] compile-time `sizeof`/`alignof` для типов и выражений (структуры,
  перечисления, массивы, скаляры, ссылки, `#[packed]`/`#[align]`), с примером
  `examples/sizeof.b+`;
- [x] сырые указатели `*T`: разыменование `*p`, `null` только для указателей,
  приведения `*T`/`&T`/`i64`, авто-разыменование `p.field`, `sizeof(*T)=8`,
  индексация `p[i]` без проверки границ, пример `examples/pointers.b+`;
- [x] borrow checker безопасных ссылок: конфликт `&T`/`&mut T` и запись под
  заимствованием (E0333), запрет возврата ссылки на локальную переменную и
  переживания владельца (E0334), elision для ссылок-параметров, заимствование
  до последнего использования, пример `examples/borrow.b+`;
- [x] расширенная диагностика (подсказки, исправления): `bpc fix <file> [-w]`
  применяет safe-фиксы из диагностик (пропущенные закрывающие `)`, `]`, `}`,
  недостижимые операторы и ветви `match`, `let mut` для изменяемой
  привязки), повторяет проверку до 8 проходов, показывает `fix [safe]` в
  выводе ошибок и использует единый валидатор `Edit`/`Fix`.

## Zero-copy фундамент (M1–M5)

Дизайн и критерии готовности: [ZERO_COPY.md](ZERO_COPY.md).

- [x] M1. `LayoutEngine`, `#[repr(C)]`/`#[packed]`/`#[align(N)]`, не-`i64`
  поля структур, `be_u16/32/64`, MIR `LoadBe`/`StoreBe`, x64 `bswap`, VM;
- [x] M2. GPU-layout валидатор и offsets/size в HLSL;
- [x] M3. `std::net`: FFI-сокеты, неблокирующие TCP/UDP, IOCP/epoll/io_uring;
- [x] M4. zero-copy HTTP/1.1 и WebSocket, builders с автодлиной, checksum;
- [x] M5. raw sockets/checksum, SIMD, io_uring, бенчмарки, фаззинг.
