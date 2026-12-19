use crate::check_strict;
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Vec<String> {
    let program = match load_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("load failed: {error:?}"),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    match check_strict(&program, &resolution, &checked, "test.bplus") {
        Ok(()) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.id(), diagnostic.message()))
            .collect(),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn pure_trait_accepts_pure_implementation() {
    accepts(
        "pure trait Codec { fn encode(x: i64) -> i64; } \
         impl Codec for i64 { fn encode(x: i64) -> i64 { return x + 1 } } \
         fn main() { print_i64(Codec.encode(41)) }",
    );
}

#[test]
fn pure_trait_rejects_effectful_implementation() {
    rejects(
        "pure trait Codec { fn fetch(cap: Net, x: i64) -> i64; } \
         impl Codec for i64 { fn fetch(cap: Net, x: i64) -> i64 { \
             let fd: i64 = net_tcp_connect(x); if fd < 0 { return fd } \
             let r: i64 = net_close(fd); return r \
         } } \
         fn main() { }",
        "E0438",
    );
}

#[test]
fn pure_and_total_traits_reject_recursion() {
    rejects(
        "total trait Walk { fn walk(x: i64) -> i64; } \
         impl Walk for i64 { fn walk(x: i64) -> i64 { \
             if x <= 0 { return 0 } \
             return Walk.walk(x - 1) \
         } } \
         fn main() { }",
        "E0439",
    );
    accepts(
        "total trait Walk { fn walk(x: i64) -> i64; } \
         impl Walk for i64 { fn walk(x: i64) -> i64 { \
             if x <= 0 { return 0 } \
             return x \
         } } \
         fn main() { print_i64(Walk.walk(3)) }",
    );
}

#[test]
fn pure_trait_rejects_abort_and_global_effects() {
    rejects(
        "var G: i64 = 0 \
         pure trait Read { fn read(cap: Global, x: i64) -> i64; } \
         impl Read for i64 { fn read(cap: Global, x: i64) -> i64 { return G + x } } \
         fn main() { }",
        "E0438",
    );
    rejects(
        "pure trait Codec { fn parse(x: i64) -> i64; } \
         impl Codec for i64 { fn parse(x: i64) -> i64 { return Option::<i64>.Some(x).unwrap() } } \
         fn main() { }",
        "E0439",
    );
}

#[test]
fn capability_contract_limits_trait_effects() {
    accepts(
        "capability(Fs) trait Store { fn remove(cap: Fs, name: string) -> i64; } \
         impl Store for i64 { fn remove(cap: Fs, name: string) -> i64 { \
             return file_remove(name) \
         } } \
         fn main() { print_i64(Store.remove(cap_fs(), \"x\")) }",
    );
    rejects(
        "capability(Fs) trait Store { fn touch(cap: Net, name: string) -> i64; } \
         impl Store for i64 { fn touch(cap: Net, name: string) -> i64 { \
             let fd: i64 = net_tcp_connect(80); if fd < 0 { return fd } \
             let r: i64 = net_close(fd); return r \
         } } \
         fn main() { }",
        "E0438",
    );
}

#[test]
fn trait_impl_requires_matching_methods() {
    let result = load_program(
        "trait Codec { fn encode(x: i64) -> i64; } \
         impl Codec for i64 { fn encode(x: i64) -> i64 { return 0 } \
             fn extra(x: i64) -> i64 { return 0 } } \
         fn main() { }",
        "test.bplus",
    );
    assert!(result.is_ok());
    let missing = load_program(
        "trait Codec { fn encode(x: i64) -> i64; fn decode(x: i64) -> i64; } \
         impl Codec for i64 { fn encode(x: i64) -> i64 { return 0 } } \
         fn main() { }",
        "test.bplus",
    );
    assert!(missing.is_err());
}

#[test]
fn trait_bounds_accept_multiple_traits_and_self() {
    accepts(
        "pure trait Add { fn add(x: Self) -> i64; } \
         trait Scale { fn scale(x: Self) -> i64; } \
         impl Add for i64 { fn add(x: i64) -> i64 { return x + 1 } } \
         impl Scale for i64 { fn scale(x: i64) -> i64 { return x * 2 } } \
         fn combine<T: Add + Scale>(x: T) -> i64 { \
             return Add.add(x) + Scale.scale(x) \
         } \
         fn main() { print_i64(combine::<i64>(3)) }",
    );
}

#[test]
fn trait_bound_self_works_inside_generic_type() {
    accepts(
        "trait Wrap { fn wrap(x: Self) -> Option<Self>; } \
         impl Wrap for i64 { fn wrap(x: i64) -> Option<i64> { \
             return Option::<i64>.Some(x) \
         } } \
         fn apply<T: Wrap>(x: T) -> i64 { \
             match Wrap.wrap(x) { \
                 Option::<T>.Some(v) => return 1, \
                 Option::<T>.None => return 0, \
             } \
         } \
         fn main() { print_i64(apply::<i64>(2)) }",
    );
}

#[test]
fn trait_bounds_reject_missing_impl_with_e0443() {
    let result = load_program(
        "trait Codec { fn encode(x: Self) -> i64; } \
         impl Codec for i64 { fn encode(x: i64) -> i64 { return x + 1 } } \
         struct Pair { a: i64, b: i64 } \
         fn apply<T: Codec>(x: T) -> i64 { return Codec.encode(x) } \
         fn main() { print_i64(apply::<Pair>(Pair { a: 1, b: 2 })) }",
        "test.bplus",
    );
    let Err(diagnostics) = result else {
        panic!("bound must fail");
    };
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id() == "E0443"
                && diagnostic.message().contains("Pair")
                && diagnostic.message().contains("Codec"))
    );
}
