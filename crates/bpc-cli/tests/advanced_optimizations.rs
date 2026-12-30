mod support;

use support::{bpc, check_case, temp_dir};

const CONV_SOURCE: &str = r"
const PACK_CEILING: i64 = 65535
fn conv4(a_first: i64[-100..100], a_second: i64[-100..100], a_third: i64[-100..100], a_fourth: i64[-100..100], b_first: i64[-100..100]) -> i64 {
    let b_second: i64 = b_first + 1
    let b_third: i64 = 14 - a_first - a_first - a_first - a_first - a_first - a_first - a_first
    let b_fourth: i64 = 14 - a_first - a_first - a_first - a_first - a_first - a_first
    let c0: i64 = (a_first * b_first + a_second * b_fourth) + (a_third * b_third + a_fourth * b_second)
    let c1: i64 = (a_first * b_second + a_second * b_first) + (a_third * b_fourth + a_fourth * b_third)
    let c2: i64 = (a_first * b_third + a_second * b_second) + (a_third * b_first + a_fourth * b_fourth)
    let c3: i64 = (a_first * b_fourth + a_second * b_third) + (a_third * b_second + a_fourth * b_first)
    if c0 >= 0 && c0 <= 64 && c0 > PACK_CEILING { return 0 }
    if c1 >= 0 && c1 <= 64 && c1 > PACK_CEILING { return 0 }
    if c2 >= 0 && c2 <= 64 && c2 > PACK_CEILING { return 0 }
    if c3 >= 0 && c3 <= 64 && c3 > PACK_CEILING { return 0 }
    return (c0 << 48) + (c1 << 32) + (c2 << 16) + c3
}
fn main() {
    print_i64(conv4(a_first: 1, a_second: 2, a_third: 3, a_fourth: 4, b_first: 5))
    print_i64(conv4(a_first: 2, a_second: 0, a_third: 1, a_fourth: 3, b_first: 4))
}
";

const TROPICAL_SOURCE: &str = r"
const FOLD_LEFT: i64 = 17
const FOLD_RIGHT: i64 = 9
fn pick(left: i64, right: i64) -> i64 {
    let lo: i64 = min_i64(left, left)
    let hi: i64 = max_i64(left, max_i64(left, right))
    let folded: i64 = min_i64(FOLD_LEFT, FOLD_RIGHT)
    return lo + hi + folded + max_i64(left, left)
}
fn main() {
    print_i64(pick(4, -7))
    print_i64(pick(-9, 12))
}
";

const EGGRAPH_AND_DUAL_SOURCE: &str = r"
fn tidy(left: i64, middle: i64, right: i64) -> i64 {
    let trimmed: i64 = left + 1
    let reduced: i64 = trimmed - 1
    let first_product: i64 = middle * right
    let second_product: i64 = middle * right
    let product_sum: i64 = first_product + second_product
    return reduced + product_sum
}
fn main() {
    print_i64(tidy(left: 3, middle: 5, right: 7))
    print_i64(tidy(left: -2, middle: 9, right: 11))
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
