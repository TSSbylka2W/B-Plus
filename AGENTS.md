ОБЯЗАТЕЛЬНО: не более 1 вызова bpc-memory-7d на шаг. Повторять mem7d_recall запрещено — если нужного кода нет в ответе, сразу делай точечный read файла (с offset и limit ≤ 60 строк). До ответа `bpc-memory-7d` запрещены `rg`, `Get-Content`, `Get-ChildItem` и любой иной поиск файлов, кроме точечного `read`.

# B+ — жёсткие правила

## Память 7D (MCP `bpc-memory-7d`)
1. Перед задачей и каждым шагом вызывай `mem7d_briefing(task)` или `mem7d_context(target)` не более одного раза на шаг; повторный вызов с тем же запросом запрещён.
2. `mem7d_recall`: `layers: 8` (L4, карта `.rs`/pipeline), `layers: 4` (L3, контракты/E-коды), не `layers: 127` без нужды. По умолчанию поиск идёт по L1–L5; `examples/` и `tests/` — только при явном `example`/`pattern` или L6/L7. Если нужного кода нет в ответе — точечный `read` с offset и limit ≤ 60 строк.
3. `mem7d_briefing` (лимит 1500 символов) — перед чтением/разведкой, показывает CHANGED-файлы и RECENT (2 свежих факта по timestamp); `mem7d_context(target)` — для файла/символа/правила; `mem7d_file(path, focus, lines, mode)` — импорты, сигнатуры, диапазоны строк, полный исходник или outline и WARN о файлах ≥290/300 строк, fn >100 строк или комментариях; `mem7d_search(query, path, ignore_case)` — литеральный поиск с контекстом; `mem7d_files(path, pattern)` — список файлов с числом строк; `mem7d_refs(symbol)` — определения и места вызова из графа vault; `mem7d_check(crate?, test?)` — один вызов clippy (`--all-targets -- -D warnings`) или тестов с тулчейном `+stable-x86_64-pc-windows-gnu`, авто-`mem7d_ingest` при падении и готовый диагноз с кодом.
4. Если `mem7d_briefing` уже содержит сигнатуры и строки — правь сразу, без предварительного чтения и поиска. `read` — только нужный диапазон, если тела функции нет в сводке.
5. Следуй `AGENTS/README.md`, `AGENTS/ARCHITECTURE.md`, `CODE_RULES.md`. Инварианты: файл ≤ 300 строк, функция ≤ 100 строк, `addr == 0`, ноль комментариев.
6. При любой ошибке компиляции/линтера/тестов (`cargo`, `bpc`, тесты) до исправления вызови `mem7d_recall` с текстом или E-кодом ошибки (L3).
7. После исправления ошибки или нового кода — `mem7d_store(fact, domain)` (до 600 символов); ошибки компилятора, падения `cargo test` и clippy/rustc-диагностики без E0xxx (по `--> path:line:col`) — `mem7d_ingest(output, fix, domain)` (парсит E0xxx, test panic/assertion и file:line, сохраняет факт и возвращает контекст).
8. После изменения архитектуры (крейты, модули, проходы, форматы, зависимости, протоколы, инварианты) — `mem7d_store`.
9. После падения тестов, бага ABI Windows (`x86_64-pc-windows-gnu`), ошибки LLVM или ревью — `mem7d_store` (domain: `postmortem`) в формате `Симптом -> Причина -> Как проверять`.
10. FFI/интринсики: `cargo build -p bpc-sys --release` обновляет `libbpc_rt.a`; C-функции — `#[unsafe(no_mangle)] pub extern "C" fn ...`; `cargo build -p bpc-cli` не пересобирает staticlib. Для релизной пересборки MCP-бинарников без os error 5 используй `scripts/rebuild-mcp.ps1` (переименовывает занятые `.exe` в `.old-<timestamp>`).
11. `domain`: `syntax` (L1), `types`/`memory` (L2), `contracts`/`errors`/`postmortem` (L3), `deps` (L4), `hardware` (L5), `testing` (L6), `patterns` (L7); допустимы `1`–`7`.
12. На обзорные вопросы о проекте (архитектура, крейты, пайплайн, статус, правила) отвечай сразу по `mem7d_briefing` и `mem7d_recall`, не открывая `README.md` и `AGENTS/ARCHITECTURE.md` через `Read`.

## Пуш и идентичность (обязательно)

1. `github` = `https://github.com/TSSbylka2W/B-Plus.git`: ветка `main`, **все**
   коммиты автор/коммиттер `TSSbylka2W <TSSbylka2W@users.noreply.github.com>`.
   `origin` = `https://gitlab.com/bylka2W/B-Plus.git`: ветка `main`, **все**
   коммиты автор/коммиттер `bylka2W <30765759-bylka2W@users.noreply.gitlab.com>`; локальное зеркало
   — ветка `gitlab-main`. Деревья `main` и `gitlab-main` всегда совпадают.
2. Пуш выполняется только через
   `powershell -ExecutionPolicy Bypass -File scripts\push.ps1 -Message "<текст>"`
   (флаги: `-Paths`, `-DryRun`, `-ForceGitHub`, `-ForceGitLab`, `-SkipGitHub`, `-SkipGitLab`).
   Скрипт коммитит изменения в `main` от `TSSbylka2W`, пушит `github`, затем
   переносит дерево одним коммитом в `gitlab-main` от `bylka2W` и пушит
   `origin`.
3. Запрещено: `git merge`/`-s ours` GitHub-истории в GitLab; коммиты от
   `TSSbylka2W` в GitLab; коммиты от `bylka2W` в GitHub; прямой `git push` в
   обход `scripts\push.ps1`. Прямой `git push` блокируется хуком
   `scripts/git-hooks/pre-push` (`core.hooksPath=scripts/git-hooks`), который
   пропускает пуш только с флагом окружения `BPC_PUSH_SCRIPT=1` от
   `scripts\push.ps1`.
4. GitLab `main` защищена: для переписывания истории включи
   Settings → Repository → Protected branches → `main` → Allowed to force push
   и используй `-ForceGitLab`; обычные пуши идут fast-forward.
5. После пуша — `mem7d_store` (факт об этапе/пуше, domain `contracts` или
   `memory`) и запись этапа в `docs/ANASTASIA.md`.

## Нейро-исполнитель (MCP `bpc-coder`, инструмент `neuro_agent`)
0. MCP-серверы OpenCode: `bpc-coder` (`C:\B-Plus\target\release\bpc.exe mcp`) и `bpc-memory-7d` (`C:\B-Plus\target\release\bpc-mem-mcp.exe`).
1. Большая модель-архитектор не пишет код сама: она формирует минималистичный чертёж задачи и передаёт его в MCP-инструмент `neuro_agent` (`language`, `target_file`, `signature`, `task`, `root`).
2. Локальный GPU-пайплайн `bpc-neuro` сам выполняет поиск контекста в 7D Vault, генерацию на GPU, проверку `bpc strict` / `cargo check`, STDP-обновление весов и запись файла.
3. Архитектор анализирует результат/диагностику `neuro_agent` и при необходимости уточняет чертёж, не подменяя исполнителя ручным написанием кода.

## Честность синтеза
1. Запрещено хранить в генераторе (`typed_synth*`, шаблоны, паттерны, корпус) готовые решения задач бенчмарков `hard_v2`, `hard_bplus`, `hard_benchmark` или копии их эталонов с заменой имён.
2. В `7D Vault` (L6) и обучающий корпус можно загружать только атомарные примитивы и математические законы (синтаксис Rust/B+, `AtomicU64`, `SWAR`-маски, сдвиги в `&mut [u8]`, модульная инверсия, общие примеры из `std`/`crates`), но не готовые решения целевых задач.
3. Генератор (`neuro_agent_snn` + `compiler_repair`) собирает код с нуля из токенов и примитивов через спайки GPU SNN, срез `7D Vault` и итеративный ремонт по ошибкам `rustc` / `bpc strict` / `QualityPolicy`.
4. Метрики `hard_v2`/`hard_bplus` измеряются без шаблонов; рост допускается только за счёт декодера SNN, обучения на GPU и `compiler_repair`.

## Абсолютный запрет на костыли и подмены (без исключений)
1. Запрещены текстовые шаблоны, хардкод ответов, подмены вывода нейросети
   (compose-заглушки), фиктивные возвраты констант (`a + b` вместо ветвления,
   `return 0`) и обходные фолбэки, маскирующие неработающий узел.
2. Проблема решается фундаментально в корне: если нейросеть, оптимизатор или
   кодогенератор не выдаёт нужный результат, запрещено закрывать это
   match-шаблоном поверх вывода — чинятся `context_tokens`, веса модели,
   SFT-обучение, правила IR, AST/MIR-проходы.
3. Честный отказ вместо имитации: если механизм не доучен или не готов,
   система возвращает ошибку/статус или отказывает через
   `AdmissibilitySpace::refuse`, но никогда не имитирует работу зашитым
   текстом или фейковым результатом.
4. Проверка перед завершением: перед отчётом о готовности убедиться, что
   результат порождён реальным целевым движком (7D-мозг, оптимизатор MIR,
   кодогенератор x86/GPU), а не обходной веткой кода.

## Инструменты
- При `codemode: false` вызывай `mem7d_briefing`/`mem7d_recall` напрямую; в Code Mode — только через квадратные скобки: `tools["bpc-memory-7d"].mem7d_briefing(...)`, `tools["bpc-memory-7d"].mem7d_recall(...)`, `tools["bpc-memory-7d"].mem7d_search(...)` и аналогично для всех `mem7d_*` (MCP-сервер `bpc-memory-7d`). Никаких `tools.bpc_memory_7d.*` через подчёркивания — это ошибка.
- Нарушение этих правил — блокирующая ошибка процесса.

## RAM-диск R: (жёсткое правило сборки и прогонов)
1. ВСЕ сборки cargo, тесты, бенчмарки, песочницы (`bpc-sandbox-*`), логи прогонов и
   `BPC_BLOCKWISE_DIR` выполняются ТОЛЬКО на RAM-диске R: (`CARGO_TARGET_DIR=R:\bpc-target`,
   `TEMP=TMP=R:\tmp`, `BPC_BLOCKWISE_DIR=R:\bpc-blockwise`). Сборка и temp на HDD C: запрещены.
2. Каталог `C:\B-Plus\target` на HDD C: удалён и не должен создаваться.
3. Перед каждым запуском тестов или сборки проверять, что диск R: смонтирован; если его нет
   после перезагрузки ПК — автоматически вызывать `scripts\ramdisk.ps1`.
4. Тяжёлые бенчмарки (`hard_*`) гонять ТОЛЬКО с флагом `--release`; не запускать больше одного
   тяжёлого теста параллельно.
5. Быстрый контрольный замер: `BPC_NN_ONLY=1 BPC_BENCH_SEEDS=1` в `--release` на RAM-диске R:.

## Скорость бенчмарков (жёсткое правило, закреплено в 7D Vault)
1. Параллельный запуск задач/сэмплов в `hard_v2`, `hard_v3`, `hard_benchmark` — через `rayon::par_iter()`
   (44 CPU потока), одновременных процессов `rustc` не более 16–24 (`BPC_ORACLE_JOBS`, default 16).
2. Единый прогретый оракул-пул (`R:\tmp\bpc-oracle-pool`, env `BPC_ORACLE_POOL`): перезапись только файла
   модуля кандидата, без пересоздания Cargo/rustc проекта и перелинковки зависимостей; `--emit=metadata` для проверки типов.
3. `BlockwiseSynth` только если ожидаемое тело > 12 строк; при двух одинаковых ошибках компилятора
   (`E0308`/`E0532`) подряд — немедленный fail-fast ветки.
4. `pass@8` в `hard_benchmark` — один батчевый инференс `batch=8` в шейдере `BPCSNN02` (`snn_logits_batch.wgsl`),
   а не 8 одиночных запросов к GPU.
5. Факты в 7D Vault: `mem-9e75cc8fafcb8c9c`, `mem-816d775b79a68da7`, `mem-a4f76a970ed6efe4`, `mem-0a4e758f1c61575e`, `mem-0a6287a2e6c875cd`.

## Правило: Debug -> PE, Release -> LLVM-полировщик (обязательно)
1. Debug / Fast-Dev / opt-twist fast-loop: B+ -> MIR (OptHemisphere) -> нативный PE-бэкенд
   (compile_pe_bench, сборка за миллисекунды).
2. Release (--release) / финальная верификация наград: B+ -> MIR (OptHemisphere) -> LLVM
   (-O3 + target-cpu=native) как обязательный финальный полировщик. Профиль bpc build: debug = PE,
   --release = OptHemisphere + LLVM. В opt-twist предусмотрен режим --target-llvm (замер после LLVM).
3. Защита решений OptHemisphere в LLVM IR: если MIR-пасс развернул цикл (force_unroll) или
   векторизовал блок (lanes > 1), на этот цикл вешаются метаданные llvm.loop.vectorize.disable и
   llvm.loop.unroll.disable; LLVM только раскладывает физические регистры и чистит мелкий мусор.
4. opt_unroll (Multi-Accumulator Unroll, K=4 для Add/Xor/Or/And/Mul) включается ручкой
   OptimizeOptions::FORCE_UNROLL (8-я ручка OptHemisphere); веса: MAGIC OPT2, FLAT_LEN=489 f32.