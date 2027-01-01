use std::fmt::Write as _;

mod arch;

pub const ARCHETYPES: usize = 4;
pub const ARCHETYPE_NAMES: [&str; ARCHETYPES] = [
    "reduce_loop",
    "range_checks",
    "bit_fields",
    "matrix_pass",
];
const TARGET_OPS: i64 = 20_000_000;

#[derive(Clone, Debug)]
pub struct SynthTask {
    pub name: String,
    pub source: String,
    pub duel_source: String,
    pub rust_source: String,
    pub archetype: usize,
    pub difficulty: usize,
    pub repeat: i64,
}

fn build_body(archetype: usize, difficulty: usize, bits: u64) -> arch::ArchBody {
    match archetype % ARCHETYPES {
        0 => arch::reduce(difficulty, bits),
        1 => arch::check(difficulty, bits),
        2 => arch::field(difficulty, bits),
        _ => arch::matrix(difficulty, bits),
    }
}

fn repeat_count(est_ops: i64) -> i64 {
    (TARGET_OPS / est_ops.max(1)).clamp(16, 200_000)
}

fn training_source(decls: &str, work: &str) -> String {
    format!("{decls}\n{work}\nfn main() {{\n    print_i64(synth_work(5, 9))\n}}\n")
}

fn duel_source(decls: &str, work: &str, repeat: i64) -> String {
    format!(
        "{decls}const SYNTH_REPEAT: i64 = {repeat}\n\n{work}\nfn main() {{\n    let a: i64 = read_i64()\n    let b: i64 = read_i64()\n    var total: i64 = 0\n    for r in 0..SYNTH_REPEAT {{\n        total = total + synth_work(a + r, b)\n    }}\n    print_i64(total)\n}}\n"
    )
}

fn rust_source(decls: &str, work: &str, repeat: i64) -> String {
    let mut out = String::new();
    out.push_str(decls);
    let _ = writeln!(out, "const SYNTH_REPEAT: i64 = {repeat};");
    out.push('\n');
    out.push_str(work);
    out.push_str(
        "fn main() {\n    let mut input = String::new();\n    let mut stdin = std::io::stdin();\n    let _ = std::io::Read::read_to_string(&mut stdin, &mut input);\n    let mut parts = input.split_whitespace();\n    let a: i64 = parts.next().and_then(|text| text.parse().ok()).unwrap_or(0);\n    let b: i64 = parts.next().and_then(|text| text.parse().ok()).unwrap_or(0);\n    let mut total: i64 = 0;\n    let mut r: i64 = 0;\n    while r < SYNTH_REPEAT {\n        total = total.wrapping_add(synth_work(a.wrapping_add(r), b));\n        r += 1;\n    }\n    println!(\"{}\", total);\n}\n",
    );
    out
}

pub fn build_task(
    name: &str,
    archetype: usize,
    difficulty: usize,
    bits: u64,
) -> SynthTask {
    let archetype = archetype % ARCHETYPES;
    let body = build_body(archetype, difficulty, bits);
    let repeat = repeat_count(body.est_ops);
    SynthTask {
        name: name.to_owned(),
        source: training_source(&body.bplus_decls, &body.bplus_work),
        duel_source: duel_source(&body.bplus_decls, &body.bplus_work, repeat),
        rust_source: rust_source(&body.rust_decls, &body.rust_work, repeat),
        archetype,
        difficulty,
        repeat,
    }
}
