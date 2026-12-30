use crate::model::{Node, Vault};

const CARDS: [(&str, &str, &str, &str); 25] = [
    (
        "E0559",
        "checked and saturating arithmetic use native CPU intrinsics",
        "canonical_fix checked intrinsic imul add of flag i64_min",
        "Checked and saturating arithmetic must map directly to native CPU intrinsics (`add`/`imul` plus the `OF` status flag). Do not build `checked_*` or `saturating_*` from `/`, `%`, `if`, or `while` guards. Define the minimum with `const I64_MIN: i64 = -9223372036854775807 - 1`.\n```bplus\nconst I64_MIN: i64 = -9223372036854775807 - 1\npure fn checked_add_i64(a: i64, b: i64) -> i64 {\n    return __builtin_checked_add_i64(a: a, b: b)\n}\n```",
    ),
    (
        "E0560",
        "step-limited while loop tail check",
        "canonical_fix tail guard while steps max residual",
        "A step-limited `while index < length && steps < MAX_STEPS` loop must be followed immediately by the residual tail check `if index < length { return err }` (or an explicit error/truncation exit on the step limit):\n```bplus\nwhile index < length && steps < MAX_STEPS {\n    index += 1\n    steps += 1\n}\nif index < length { return err }\n```",
    ),
    (
        "E0561",
        "hoist sign or multiplier selection before the loop",
        "canonical_fix hoist loop invariant sign multiplier while digit",
        "Hoist invariant branches and flag-selecting calls through a multiplier before `while`: compute `let sign: i64 = if negative { -1 } else { 1 }` once before the loop, then use `digit * sign` in the body:\n```bplus\nlet sign: i64 = if negative { -1 } else { 1 }\nwhile index < length {\n    accumulated += digit * sign\n    index += 1\n}\n```",
    ),
    (
        "E0562",
        "excessive blank lines",
        "canonical_fix whitespace blank lines hygiene e0562",
        "Keep at most one consecutive blank line and never leave a blank line immediately before a closing `}`:\n```bplus\nfn main() {\n    print(\"ok\")\n}\n```",
    ),
    (
        "E0563",
        "socket configuration or fixed chunking inside network loop",
        "canonical_fix network io timeout loop cursor e0563",
        "Set the socket timeout once before the loop and advance the cursor by the actual `net_send`/`net_recv` byte count:\n```bplus\nlet set: i64 = net_set_timeout(io.fd, NET_TIMEOUT_UNIT_MS)\nif set < 0 { return NET_ERROR }\nwhile total < length && idle_steps < NET_MAX_IDLE_STEPS {\n    let sent: i64 = net_send(socket: io.fd, buffer: buffer_ptr, length: remaining)\n    if sent <= 0 { return NET_IO_ERROR }\n    offset += sent\n}\n```\nNever call `net_set_timeout` inside the loop and never use `offset += 64` or `offset += 1` as a fake progress step.",
    ),
    (
        "E0564",
        "unconditional idle counter in network loop",
        "canonical_fix network io idle steps progress e0564",
        "Reset the idle counter when real bytes arrive and increment it only in the would-block branch:\n```bplus\nif got > 0 {\n    offset += got\n    idle_steps = 0\n} else if got == NET_WOULD_BLOCK {\n    idle_steps += 1\n} else {\n    return NET_IO_ERROR\n}\n```\nNever increment `idle_steps` or `steps` unconditionally on every loop iteration.",
    ),
    (
        "E0565",
        "hand-written IPv4 mask or missing upper bound",
        "canonical_fix network ipv4 ssrf addr mask reserve e0565",
        "Reuse the canonical `std/net.bplus` IPv4 helpers instead of hand-written octet masks, and always check both bounds `0 <= addr <= 4294967295` (0xFFFFFFFF):\n```bplus\nif !net_addr_port_valid(addr: addr, port: port) { return NET_ERROR }\nlet first_octet: i64 = net_octet_masked(address: addr, shift: NET_OCTET_SHIFT_THREE)\nif !net_addr_is_reserved(first_octet: first_octet, second_octet: second_octet, third_octet: third_octet) {\n    return NET_ERROR\n}\n```\nReserved ranges: 0.0.0.0/8, 10.0.0.0/8, 100.64.0.0/10, 127.0.0.0/8, 169.254.0.0/16, 172.16.0.0/12, 192.0.0.0/24, 192.0.2.0/24, 192.168.0.0/16, 198.18.0.0/15, 198.51.100.0/24, 203.0.113.0/24, 224.0.0.0/4, 240.0.0.0/4. Loopback is strictly 127.0.0.0/8; 0.0.0.0/8 stays reserved only.",
    ),
    (
        "E0566",
        "missing buffer address validation before I/O",
        "canonical_fix network io buffer buf_addr pointer e0566",
        "Validate the buffer descriptor before passing its address to any network I/O call:\n```bplus\nif io.len < 0 || (io.len > 0 && io.buf_addr == 0) {\n    return false\n}\n```\nNever pass a raw pointer or address from untrusted input straight into `net_send`, `net_recv`, `raw_net_*`, `io_uring_*`, or `rio_*`.",
    ),
    (
        "E0567",
        "ambiguous socket EOF handling",
        "canonical_fix network io recv eof would_block timeout e0567",
        "Separate EOF from timeout: `got > 0` is progress, `got == 0` is strict EOF and must return or break immediately, `got == NET_WOULD_BLOCK` (-2) retries until the deadline, and any other negative value is fatal:\n```bplus\nlet got: i64 = net_recv(socket: sock, buffer: buf + total, length: remaining)\nif got > 0 {\n    total += got\n    idle_steps = 0\n} else if got == NET_WOULD_BLOCK {\n    idle_steps += 1\n} else {\n    return NET_IO_ERROR\n}\n```\nNever continue the loop or increment the idle counter in the `got == 0` branch.",
    ),
    (
        "E0568",
        "signed address comparison with zero",
        "canonical_fix address addr pointer zero signed e0568",
        "Compare addresses only against zero (`addr == 0` / `addr != 0`), never with `<= 0` or `> 0`: higher-half kernel and MMIO addresses are negative i64 values.\n```bplus\nif io.buf_addr == 0 {\n    return NET_ERROR\n}\n```",
    ),
    (
        "E0569",
        "unmasked right shift on signed i64",
        "canonical_fix shift right i64 mask signed e0569",
        "Mask every right shift that unpacks fields from a signed i64 unless interval analysis proves the value non-negative:\n```bplus\nlet octet: i64 = (address >> shift) & 255\n```\nUnmasked `value >> shift` sign-extends and corrupts bit fields when `value` is negative.",
    ),
    (
        "E0570",
        "unproven left shift of a variable",
        "canonical_fix shift left range proof overflow e0570",
        "Prove the shifted value fits the target width before `val << N`:\n```bplus\nif value < 0 || value > 255 { return false }\nlet packed: i64 = value << 8\n```\nOr declare the value as a ranged type such as `i64[0..255]`; never shift untrusted integers directly.",
    ),
    (
        "E0571",
        "repeated struct literal",
        "canonical_fix struct literal repeat constructor e0571",
        "Extract repeated struct literals into one pure constructor:\n```bplus\npure fn packet_error() -> PacketResult {\n    return PacketResult { code: -1, offset: 0, ok: false }\n}\n```\nThen `return packet_error()` on every error path instead of repeating the literal three or more times.",
    ),
    (
        "E0572",
        "duplicated validator predicate",
        "canonical_fix validator predicate duplicate is_valid e0572",
        "Call the existing validator instead of duplicating its predicate checks:\n```bplus\nif !mmio_u16_valid(reg: reg) { return false }\n```\nWhen a module already defines `*_is_valid(...) -> bool`, every duplicate condition must use that predicate.",
    ),
    (
        "E0573",
        "non-ASCII character in code or identifier",
        "canonical_fix ascii unicode homoglyph identifier e0573",
        "Use only ASCII in code and identifiers; strings, char literals and comments may contain Unicode. Replace homoglyphs like Cyrillic `а` or Greek `ο` with ASCII `a`/`o` before compiling.",
    ),
    (
        "E0574",
        "unsafe numeric parser accumulation",
        "canonical_fix parse numeric checked_mul checked_add digit e0574",
        "Accumulate digits with checked intrinsics and reject non-digit characters:\n```bplus\nif digit < 0 { return option_err::<i64>(0) }\nlet scaled: CheckedI64 = checked_mul_i64(accumulated, 10)\nif !scaled.ok { return option_err::<i64>(0) }\n```\nNever use raw `value = value * 10 + digit`, never `break` on a non-digit to accept `123abc`.",
    ),
    (
        "E0575",
        "CSPRNG failure fallback",
        "canonical_fix csprng nonce random entropy fallback e0575",
        "Return an empty/error value immediately when CSPRNG generation fails:\n```bplus\nif csprng_fill(addr as *u8, 16) != 0 {\n    mem_free(addr)\n    return \"\"\n}\n```\nNever issue tokens, keys or nonces with fallback or zero entropy.",
    ),
    (
        "E0576",
        "leaked local allocation",
        "canonical_fix mem_alloc mem_free ownership leak e0576",
        "Free every local `mem_alloc(...)` buffer on every return path, including early returns, or transfer ownership:\n```bplus\nlet raw = mem_alloc(16)\nif raw == 0 { return \"\" }\nmem_free(raw)\nreturn \"ok\"\n```\nOnly `#[init_alloc]` functions are exempt.",
    ),
    (
        "E0577",
        "unvalidated delimiter concatenation",
        "canonical_fix str_concat delimiter str_find_byte injection e0577",
        "Validate inputs before joining them with a delimiter literal:\n```bplus\nif str_find_byte(text: subject, byte_val: 124, start: 0) < 0 {\n    return str_concat(subject, \"|\")\n}\n```\nReject delimiters (`|`, `:`, `,`, `\\n`, ...) inside attacker-controlled fields before `str_concat(input, DELIM)`.",
    ),
    (
        "E0578",
        "duplicated concrete trait impls",
        "canonical_fix trait impl generic wrapper specialization e0578",
        "Replace duplicated `impl Trait for Wrapper<Concrete>` blocks with one generic impl:\n```bplus\nimpl<I: Iterator> Iterator for MapIter<I> {\n    type Item = i64;\n    fn next(it: &mut MapIter<I>) -> Option<i64> {\n        var inner: I = it.inner\n        let current: Option<i64> = Iterator.next(&mut inner)\n        it.inner = inner\n        match current {\n            Option::<i64>.Some(value) => { let mapper: fn(i64) -> i64 = it.mapper; return Option::<i64>.Some(mapper(value)) }\n            Option::<i64>.None => { return Option::<i64>.None }\n        }\n    }\n}\n```\nTwo or more identical concrete impls require a single blanket generic impl.",
    ),
    (
        "E0579",
        "pointer/length constructor without guard",
        "canonical_fix pointer len length null constructor view iter e0579",
        "Validate `len <= 0 || ptr == null` before storing pointer and length in a constructor:\n```bplus\nfn slice_iter<T>(elements: *T, length: i64) -> SliceIter<T> {\n    if length <= 0 || elements == null {\n        return SliceIter::<T> { elements: elements, index: 0, length: 0 }\n    }\n    return SliceIter::<T> { elements: elements, index: 0, length: length }\n}\n```\nApply this to every `*_new`, `*_iter` and `*_view` constructor.",
    ),
    (
        "E0580",
        "trailing semicolon on statement",
        "canonical_fix semicolon trailing statement syntax e0580",
        "Remove trailing semicolons from statements:\n```bplus\nlet value: i64 = 1\n```\nOnly trait declarations (`type Item;`, `fn next(...);`) and C-style `for (init; cond; step)` headers keep semicolons. `bpc fix --write` removes them automatically.",
    ),
    (
        "E0581",
        "MMIO access without validator call",
        "canonical_fix mmio mem_read mem_write valid hardware register e0581",
        "Validate the register wrapper inside every MMIO read/write operation itself:\n```bplus\nfn mmio_u16_read(reg: &MmioU16) -> Option<i64> {\n    if !mmio_u16_valid(reg: reg) { return Option::<i64>.None }\n    return Option::<i64>.Some(mmio_read_u16(reg.addr))\n}\n```\nChecking only in `*_new` is insufficient because wrappers can be constructed or copied without validation.",
    ),
    (
        "E0582",
        "tautological absolute-limit bounds check",
        "canonical_fix bounds check i64_min i64_max tautological e0582",
        "Remove checks against absolute type limits:\n```bplus\nif value < 0 || value > MAX_VALUE { return false }\n```\nComparisons like `x < I64_MIN`, `x > I64_MAX`, `x >= I64_MIN` or `x <= I64_MAX` are always true/false and give a false sense of validation; compare against meaningful range bounds.",
    ),
    (
        "E0583",
        "bare zero return on read validation failure",
        "canonical_fix read zero error option none valid hardware e0583",
        "Return `Option<T>` from read functions when 0 is a valid value:\n```bplus\nfn mmio_u16_read(reg: &MmioU16) -> Option<i64> {\n    if !mmio_u16_valid(reg: reg) { return Option::<i64>.None }\n    return Option::<i64>.Some(mmio_read_u16(reg.addr))\n}\n```\n`Option.None` signals an invalid register, while `Option.Some(0)` is a real hardware zero; never return `0` on validation failure.",
    ),
];

pub fn add_canonical_fixes(vault: &mut Vault) {
    for (code, title, tags, body) in CARDS {
        let id = format!("canonical-fix-{}", code.to_ascii_lowercase());
        let tag_list: Vec<&str> = tags.split(' ').collect();
        let _ = vault.insert(Node::new(&id, 3, title, &tag_list, body));
    }
}

pub fn canonical_fix(code: &str) -> Option<&'static str> {
    let normalized = code.trim();
    let normalized = normalized
        .strip_prefix('E')
        .or_else(|| normalized.strip_prefix('e'))
        .unwrap_or(normalized);
    CARDS
        .iter()
        .find(|(card_code, ..)| {
            card_code
                .strip_prefix('E')
                .is_some_and(|digits| digits == normalized)
        })
        .map(|(_, _, _, body)| *body)
}
