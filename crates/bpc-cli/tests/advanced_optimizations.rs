mod support;

use support::{bpc, check_case, temp_dir};

const CONV_SOURCE: &str = r"
#![allow_legacy_style]
fn conv4(a0: i64[-100..100], a1: i64[-100..100], a2: i64[-100..100], a3: i64[-100..100], b0: i64[-100..100], b1: i64[-100..100], b2: i64[-100..100], b3: i64[-100..100]) -> i64 {
    let c0: i64 = (a0 * b0 + a1 * b3) + (a2 * b2 + a3 * b1)
    let c1: i64 = (a0 * b1 + a1 * b0) + (a2 * b3 + a3 * b2)
    let c2: i64 = (a0 * b2 + a1 * b1) + (a2 * b0 + a3 * b3)
    let c3: i64 = (a0 * b3 + a1 * b2) + (a2 * b1 + a3 * b0)
    return (c0 << 48) + (c1 << 32) + (c2 << 16) + c3
}
fn main() {
    print_i64(conv4(1, 2, 3, 4, 5, 6, 7, 8))
    print_i64(conv4(2, 0, 1, 3, 4, 5, 0, 2))
}
";

const TROPICAL_SOURCE: &str = r"
#![allow_legacy_style]
fn pick(a: i64, b: i64) -> i64 {
    let lo: i64 = min_i64(a, a)
    let hi: i64 = max_i64(a, max_i64(a, b))
    let folded: i64 = min_i64(17, 9)
    return lo + hi + folded + max_i64(a, a)
}
fn main() {
    print_i64(pick(4, -7))
    print_i64(pick(-9, 12))
}
";

const EGGRAPH_AND_DUAL_SOURCE: &str = r"
#![allow_legacy_style]
fn tidy(a: i64, b: i64, c: i64) -> i64 {
    let z: i64 = a + 0
    let w: i64 = z - 0
    let p: i64 = a * 0
    let q: i64 = b * c
    let r: i64 = b * c
    let s: i64 = q + r
    return w + p + s
}
fn main() {
    print_i64(tidy(3, 5, 7))
    print_i64(tidy(-2, 9, 11))
}
";

fn ir_text(name: &str, source: &str) -> String {
    let dir = temp_dir(&format!("{name}-ir"));
    let path = dir.join("case.bplus");
    std::fs::write(&path, source).expect("write source");
    let output = bpc().arg("ir").arg(&path).output().expect("run bpc ir");
    assert!(
        output.status.success(),
        "bpc ir failed for {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    text
}

fn function_text<'a>(ir: &'a str, name: &str) -> &'a str {
    ir.split("\nfn ")
        .find(|part| {
            part.lines()
                .next()
                .is_some_and(|line| line.contains(&format!(" {name} ")))
        })
        .unwrap_or("")
}

#[test]
fn conv_fft_rewrites_source_and_matches_backends() {
    let first = (66_i64 << 48) + (68_i64 << 32) + (66_i64 << 16) + 60;
    let second = (23_i64 << 48) + (12_i64 << 32) + (10_i64 << 16) + 21;
    let output = check_case("conv-fft", CONV_SOURCE);
    assert_eq!(output, format!("{first}\n{second}\n"));
    let ir = ir_text("conv-fft", CONV_SOURCE);
    let conv_fn = function_text(&ir, "conv4");
    assert_eq!(
        conv_fn.matches("op: Multiply").count(),
        5,
        "conv4 spectral rewrite missing"
    );
}

#[test]
fn tropical_tidy_and_dual_sources_match_backends() {
    let tropical = check_case("tropical", TROPICAL_SOURCE);
    assert_eq!(tropical, "21\n3\n");
    let tropical_ir = ir_text("tropical", TROPICAL_SOURCE);
    let pick_fn = function_text(&tropical_ir, "pick");
    assert!(
        pick_fn.matches("Call {").count() <= 4,
        "tropical identities did not reduce calls"
    );
    let tidy = check_case("egraph-dual", EGGRAPH_AND_DUAL_SOURCE);
    assert_eq!(tidy, "73\n196\n");
    let ir = ir_text("egraph-dual", EGGRAPH_AND_DUAL_SOURCE);
    let tidy_fn = function_text(&ir, "tidy");
    assert!(
        tidy_fn.matches("op: Multiply").count() <= 1,
        "dual duplicate product rewrite missing"
    );
    assert!(
        !tidy_fn.contains("Call {") || !tidy_fn.contains("min_i64"),
        "unexpected tropical call"
    );
}
