use crate::check::position_to_offset;

const ENTRIES: &[(&str, &str)] = &[
    (
        "fn",
        "`fn name(arg: Type) -> Ret { ... }`; blocks end with `}`, no trailing `;`.",
    ),
    (
        "pure",
        "`pure fn` promises no side effects; `needs(Effect)` declares effects.",
    ),
    (
        "let",
        "`let name: Type = value` immutable binding; `var` only for mutated counters.",
    ),
    (
        "struct",
        "`struct Name { field: Type }` repr(C) layout; `#[align(64)]` for hot/SIMD.",
    ),
    (
        "enum",
        "`enum Name { A, B(Type), C }` exhaustive; match arms cover every variant.",
    ),
    (
        "view",
        "`view struct Name { field Name : Bytes<N> }` zero-copy fixed-size view.",
    ),
    (
        "import",
        "`import \"relative/path.bplus\"` pulls module declarations at compile time.",
    ),
    (
        "Bytes",
        "`Bytes<N>` fixed N-byte field inside a view struct; zero copy.",
    ),
    (
        "Aligned",
        "`Aligned<64, T>` proof-carrying aligned buffer type; required by SIMD.",
    ),
    (
        "BitPlane",
        "`BitPlane<256>` dense bit mask; powers 7D vault operations.",
    ),
    (
        "when",
        "`when cond { ... } otherwise { ... }` canonical conditional; no bare `else`.",
    ),
    (
        "then",
        "`then expr` pipeline/sequencing form used in canonical B+.",
    ),
    (
        "i64",
        "Default signed integer; use `i64[0..N]` for provable loop indices.",
    ),
    ("f32", "IEEE float; `%` forbidden (E0302)."),
    (
        "bool",
        "Logical value in {0,1}; boolean results must be consumed.",
    ),
    (
        "E0411",
        "Index not provably in bounds: prove with `i64[0..N]` or guard the access.",
    ),
    (
        "E0412",
        "Unsafe integer arithmetic: use checked/wrapping intrinsic or prove range.",
    ),
    (
        "E0418",
        "Network wait while a mutex is held: release lock or restructure I/O.",
    ),
    (
        "E0419",
        "Incomplete network send: compare bytes sent with full length.",
    ),
    (
        "E0420",
        "Unjoined child task: call `thread_join` on every spawned task.",
    ),
    (
        "E0421",
        "Unbounded allocation/buffer: allocation limit 16 MiB heap, 1 MiB net.",
    ),
    (
        "E0422",
        "Missing network timeout: set bounded timeout before blocking I/O.",
    ),
    (
        "E0423",
        "Kernel buffer still in flight: wait for I/O completion before free/close.",
    ),
    (
        "E0424",
        "Discarded boolean result: inspect the status value.",
    ),
    (
        "E0425",
        "Unproven termination: add a `break` path, depth bound, or avoid recursion.",
    ),
    (
        "E0426",
        "Stack frame over 64 KiB: shrink locals or move data to heap.",
    ),
    (
        "E0427",
        "Abort mechanism in `#[total]` function: no `assert`/panic there.",
    ),
    (
        "E0428",
        "In-flight handle/buffer reused: wait for completion before reuse.",
    ),
    (
        "E0511",
        "Unproven decreases clause: supply a decreasing measure.",
    ),
    (
        "E0512",
        "Contract `requires`/`ensures` not satisfied: strengthen proof or guard.",
    ),
    (
        "E0513",
        "Effect promise violated: declare `needs(...)` or remove effect.",
    ),
    (
        "E0515",
        "Unsafe construct forbidden: raw pointer escape in safe context.",
    ),
    (
        "E0520",
        "Heap allocation outside `#[init_alloc]` or repeated in loop.",
    ),
    (
        "E0521",
        "Runtime bounds check in loop: use ranged type `i64[0..N]`.",
    ),
    (
        "E0522",
        "Unaligned buffer in hot/GPU/SIMD code: add `#[align(64)]` or `Aligned<64,T>`.",
    ),
    (
        "E0523",
        "Unclear call/parameter style: use named args `param: value`.",
    ),
    (
        "E0524",
        "Hot-path function not vectorized: add SIMD/BitPlane operation.",
    ),
    (
        "E0533",
        "Cast hack or unproven narrowing cast: prove range or use ranged type.",
    ),
    (
        "E0536",
        "Empty branch body: handle case explicitly instead of `{ }`.",
    ),
    (
        "E0537",
        "Large aggregate copied by value: pass by reference, slice, or view.",
    ),
    (
        "E0538",
        "Hot struct ragged cache-line layout: order fields, pad to 64 bytes.",
    ),
    ("E0539", "`var` without real mutation: use `let`."),
    (
        "E0544",
        "Function body exceeds length limit: split into focused helpers.",
    ),
    (
        "E0562",
        "Excessive blank lines: at most one, never before `}`.",
    ),
];

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn word_at(source: &str, offset: usize) -> Option<&str> {
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 && is_word(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = offset.min(bytes.len());
    while end < bytes.len() && is_word(bytes[end]) {
        end += 1;
    }
    (start < end).then(|| source.get(start..end)).flatten()
}

pub fn hover_text(source: &str, line: u32, character: u32) -> Option<String> {
    let offset = position_to_offset(source, line, character)?;
    let word = word_at(source, offset)?;
    let exact = ENTRIES.iter().find(|(key, _)| *key == word);
    let matched = exact.or_else(|| ENTRIES.iter().find(|(key, _)| word.contains(*key)));
    matched.map(|(key, text)| format!("**{key}** — {text}"))
}
