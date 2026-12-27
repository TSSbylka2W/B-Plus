use crate::model::{Node, Vault};

const ERRORS: [(&str, &str, &str, &str); 20] = [
    (
        "E0520",
        "heap allocation outside init_alloc or repeated",
        "alloc arena",
        "Call mem_alloc once inside a single #[init_alloc] function before any loop; pass a view or slice afterwards.",
    ),
    (
        "E0521",
        "runtime bounds check in loop",
        "bounds index range",
        "Prove every loop index with a ranged type i64[0..N] or a guarding condition so no runtime BoundsCheck remains.",
    ),
    (
        "E0522",
        "unaligned buffer in hot, GPU, or SIMD code",
        "align gpu simd",
        "Add #[align(64)] to the struct or wrap buffers as Aligned<64, T>.",
    ),
    (
        "E0523",
        "unclear call or parameter style",
        "call named arguments",
        "Use descriptive parameter names and named arguments param: value; declare public functions pure or needs.",
    ),
    (
        "E0524",
        "hot-path function is not vectorized",
        "hot_path vector simd",
        "Use u8x16/u8x32/BitPlane<256> SIMD over static ranges or remove #[hot_path] from scalar code.",
    ),
    (
        "E0525",
        "test without a real assertion",
        "test assert",
        "Add assert(actual == expected) over real function calls; no empty or tautological tests.",
    ),
    (
        "E0526",
        "stub function ignores parameters",
        "stub parameter",
        "Compute the result from the parameters or remove the stub function.",
    ),
    (
        "E0527",
        "ignored return value or masked error",
        "return error ignored",
        "Bind and check the result, return it, or propagate with ?; never mask an error branch with a success code.",
    ),
    (
        "E0528",
        "hardcoded test constant",
        "test hardcode constant",
        "Derive expected values from the input and the algorithm instead of hardcoding outputs.",
    ),
    (
        "E0529",
        "test survives degenerate mutation",
        "mutation audit test",
        "Strengthen assertions and boundary coverage until every degenerate mutant is killed.",
    ),
    (
        "E0530",
        "bloated magic allocation without a size formula",
        "alloc bloat magic mem_alloc",
        "Derive the byte count from element count and type size, such as COUNT * sizeof(i64) or a named const dimension. Never allocate 65536/100000/1048576 bytes on spec.",
    ),
    (
        "E0531",
        "copy-paste or duplicated function body",
        "copy-paste duplicate clone",
        "Replace three repeated statement blocks with a loop over a static range, or merge identical function bodies into one helper.",
    ),
    (
        "E0532",
        "parameter has no real dataflow use",
        "taint dataflow parameter fake-use",
        "Feed each parameter into the returned value or written memory state; let _ = param, param + 0, and param * 1 do not count.",
    ),
    (
        "E0533",
        "cast hack or unproven narrowing cast",
        "cast hack narrow pointer any",
        "Cast once through a range-proven conversion or explicit byte helper. Pointer or any casts are forbidden outside FFI boundaries, and narrowing needs proven i64[0..MAX] ranges.",
    ),
    (
        "E0534",
        "magic number in logic or indexing",
        "magic number constant literal",
        "Declare an UPPER_SNAKE_CASE const and reference it in conditions, loop bounds, and indices. Only 0, 1, 2, 4, 8, 16, 32, 64 literals are allowed.",
    ),
    (
        "E0535",
        "spaghetti control flow exceeds depth or complexity limit",
        "spaghetti depth complexity branches",
        "Keep nesting at most 3 and cyclomatic complexity at most 12; split logic into pure fn helpers composed with then or when ... otherwise.",
    ),
    (
        "E0536",
        "empty branch body",
        "empty branch otherwise",
        "Handle the case explicitly, return an error/status value, or delete the dead branch; { } and otherwise => { } are forbidden.",
    ),
    (
        "E0537",
        "hidden copy of a large aggregate",
        "copy-bloat aggregate by-value zero-copy",
        "Values larger than 32 bytes must be passed by reference, slice, or view instead of by value.",
    ),
    (
        "E0538",
        "hot struct cache-line layout is ragged",
        "cache-line layout padding fields hot struct",
        "Order fields from largest alignment to smallest and pad hot structs to a multiple of 64 bytes.",
    ),
    (
        "E0539",
        "var is mutable without a real mutation",
        "immutability var let mutation",
        "Declare immutable locals with let; reserve var for local counters and accumulators actually mutated in a loop.",
    ),
];

pub fn add_errors(vault: &mut Vault) {
    for (code, title, tags, recipe) in ERRORS {
        let id = code.to_ascii_lowercase();
        let tag_list: Vec<&str> = tags.split(' ').collect();
        let body = format!(
            "Fatal compiler error `{code}`: {title}. Recipe: {recipe}\nRelated: [[error-catalog]], [[canonical-syntax]], [[contracts]]."
        );
        let _ = vault.insert(Node::new(
            &id,
            3,
            &format!("{code} - {title}"),
            &tag_list,
            &body,
        ));
    }
}
