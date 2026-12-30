# Раскладка данных и zero-copy граница B-Plus

Раскладка определяется один раз в `LayoutEngine`
(`crates/bpc-typecheck/src/layout.rs`, `layout/`); typecheck, HIR, BIR,
MIR, нативный бэкенд, VM и HLSL-генератор используют только его результат.

## 1. Скалярные размеры и выравнивания

`|τ|` — размер в байтах, `a(τ)` — естественное выравнивание.

| Тип | `|τ|` | `a(τ)` |
|-----|------|--------|
| `i8`, `u8`, `bool` | 1 | 1 |
| `i16`, `u16`, `be_u16` | 2 | 2 |
| `i32`, `u32`, `f32`, `be_u32` | 4 | 4 |
| `i64`, `u64`, `f64`, `be_u64` | 8 | 8 |
| `*T`, `&T`, `&mut T`, `[]T` | 8 | 8 |

`be_uN` имеет тот же размер и выравнивание, что `uN`, но big-endian
представление в памяти. Неявные преобразования `be_uN ↔ uN` запрещены;
нужен явный метод/каст.

## 2. Структуры

Пусть поля `f₁ : τ₁, …, fₙ : τₙ` объявлены в порядке `1..n`, а
`round_up(x, a) = ⌈x/a⌉·a`.

### `#[repr(C)]`

```text
off₁ = 0
off_{i+1} = round_up(off_i + |τ_i|, a(τ_{i+1}))
a(S) = max_{1≤i≤n} a(τ_i)
|S|  = round_up(off_n + |τ_n|, a(S))
```

### `#[packed]`

```text
a(τ_i) = 1,  off_{i+1} = off_i + |τ_i|,  a(S) = 1,  |S| = Σ |τ_i|
```

`#[packed]` подразумевает порядок объявления; сочетание с `#[repr(C)]`
эквивалентно `#[packed]`.

### `#[align(N)]`

Для структуры:

```text
a′(S) = max(a(S), N),   |S|′ = round_up(|S|, a′(S))
```

Для поля `f_i`:

```text
a′(τ_i) = max(a(τ_i), N),   off_{i+1} = round_up(off_i + |τ_i|, a′(τ_{i+1}))
```

Ограничения: `N = 2^k`, `1 ≤ N ≤ 4096`, `N ≥ a(τ)` (понижать выравнивание
нельзя); в `packed`-структуре `#[align]` запрещён. Неизвестный/дублирующий
атрибут, `N = 0`, не-степень двойки, переполнение размера или смещения —
диагностика.

### Лемма о выравнивании

Для `repr(C)`-структуры `off_i ≡ 0 (mod a(τ_i))`; для `packed` —
`off_i = Σ_{j<i} |τ_j|`. Доказательство: индукция по `i`, так как
`round_up(x, a)` кратно `a`. Следствие: адрес поля выровнен тогда и только
тогда, когда адрес структуры выровнен по `a(S)`.

Без атрибутов структура сохраняет native-раскладку B-Plus (слоты `i64`);
не-`i64` поля в такой структуре диагностируются до перехода на явные
атрибуты. Доступ к полю — load/store по `off_i`, без копирования
структуры; для `packed` MIR несёт флаг `unaligned`, и бэкенд обязан
использовать невыровненные load/store.

## 3. Big-endian

`load_be : 𝔹^N → u_N`:

```text
load_be(b₀…b_{N−1}) = Σ_{i=0}^{N−1} b_i · 256^{N−1−i}
```

`store_be` — обратная функция. Тогда
`load_be(store_be(x)) = x mod 2^N` и `store_be(load_be(bs)) = bs` для
любого `N`-байтного `bs` (единственность разложения по основанию 256).

В MIR чтение/запись `be_uN` — инструкции `LoadBe`/`StoreBe`. В x64:
обычный load/store плюс `rol ax, 8` для 16 бит и `bswap r32/r64` для
32/64; для packed/unaligned адресов те же инструкции допустимы на x86-64.
VM использует `from_be_bytes`/`to_be_bytes`. Порядок байт в памяти
фиксирован и не зависит от хоста.

## 4. GPU-раскладка

Для GPU-структур (`layout/gpu.rs`, `pipeline`-ресурсы и `#[gpu]`-буферы)
проверяется:

```text
S обязана иметь #[repr(C)]                 иначе E0327
#[packed] запрещён                          E0325
#[align] на GPU-структуре/поле запрещён     E0327 (смещение ≠ HLSL)
|S| ≠ 0 и |S| ≡ 0 (mod 16)                  E0327 (top-level element)
off_i = align_up(off_{i-1} + |τ_{i-1}|, a_nat(τ_i))
a(τ_i) = natural_align(τ_i)                 (HLSL natural layout)
size(S) = align_up(cursor, max a_nat)       (совпадает с LayoutEngine)
off_i + |τ_i| ≤ off_{i+1}                   (поля не пересекаются)
stride(массив) = round_up(|T|, a(T))
```

Big-endian поля (`be_uN`) в GPU-ресурсах запрещены до явной конвертации
на границе. HLSL-генератор берёт смещения и размеры из `LayoutEngine`:
печатает структуры с комментариями `// offset N, size M` и
`// size, align`, ресурсы — как `Texture2D<float4> register(tN)`,
`RWTexture2D<float4> register(uN)`, `StructuredBuffer<T>` /
`RWStructuredBuffer<T>`; запись в read-only ресурс (`tN`) и рекурсивные
GPU-структуры отклоняются. PTX/SPIR-V-ядра работают с явными буферами
`*T` и используют те же правила natural-раскладки для структур-ресурсов.

## 5. Сетевой слой и zero-copy

- `std::net` (Windows: `ws2_32`, Linux: raw syscalls) даёт
  `Socket`/`TcpStream`/`UdpSocket` с неблокирующим режимом; события —
  IOCP на Windows, epoll/io_uring на Linux. Ошибки возвращаются через
  `Result`, без паник.
- HTTP/1.1 и WebSocket-парсеры работают по `&[u8]`-срезам буфера без
  промежуточных `String`/`Vec`; `std/http.bplus`, `std/json.bplus`,
  `std/redis.bplus`, `std/pg.bplus`, `std/auth.bplus`, `std/tls.bplus`.
  `std/tls.bplus` реализует TLS 1.3 record/ClientHello и HKDF/expand-label;
  полный handshake с проверкой сертификатов не входит в текущий срез.
- Raw sockets и kernel bypass (`std/raw_net.bplus`, `std/packet.bplus`,
  `af_xdp_*`, `rio_*`) требуют capability `NetRaw` и положительных
  таймаутов; на неподдерживаемой платформе возвращают `-1`. Реальные
  NIC/AF_XDP/RIO-тесты требуют соответствующего хоста.
- SIMD-функции используют runtime-диспетчеризацию по CPUID/XGETBV с
  scalar-fallback: `mem_find_pattern` (`perf_find.rs`), `mem_find_byte`
  (`perf_find_byte.rs`), `mem_checksum32` (`perf_checksum.rs`),
  `find_header_end` (`simd_runtime.rs`, SSE2 `movdqu/pcmpeqb/pmovmskb/bsf`
  по 16 байт). В `bpc-sys::simd`: `internet_checksum` (16-битная
  ones-complement сумма, AVX2→SSE2→scalar) и `crc32c` (SSE4.2→scalar,
  полином `0x82F6_3B78`). Векторные операции 16 байт — SSE2, 32 байта —
  AVX2 или 2×SSE2, прочие размеры — поэлементный скалярный путь.

## 6. Диагностики раскладки

| Условие | Код/стадия |
|---------|------------|
| неизвестный/дублирующий/неверный атрибут | typecheck/parser |
| `#[align(N)]` не степень двойки, вне `1..=4096`, меньше естественного | typecheck |
| `#[align]` в `packed`-структуре | typecheck |
| переполнение размера/смещения | typecheck |
| non-`i64` поле в native-структуре без `#[repr(C)]`/`#[packed]` | typecheck |
| GPU: `#[packed]` в GPU-ресурсе | `E0325` |
| GPU: нет `#[repr(C)]`, `#[align]`, несовпадение natural/HLSL, размер 0 или не кратен 16 | `E0327` |
| GPU: big-endian поле | ошибка `bpc hlsl` (`big-endian fields are not supported in GPU structs`) |
| неявное преобразование `be_uN ↔ uN` | typecheck |

## 7. Проверка

Unit-тесты: `layout_tests.rs`, `gpu_layout_tests.rs` (typecheck),
`backend_tests.rs` (PE/ELF), `memory_const_eq`/`memory_secret`/
`memory_strings` (E2E). Дифференциальные тесты VM/native/LLVM проверяют
совпадение вычислений с явной раскладкой.
