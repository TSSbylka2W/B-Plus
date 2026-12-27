pub const BOUNDARY_CONSTANTS: [&str; 21] = [
    "0",
    "1",
    "-1",
    "2",
    "-2",
    "3",
    "-3",
    "7",
    "-7",
    "13",
    "31",
    "63",
    "64",
    "127",
    "-128",
    "255",
    "256",
    "9223372036854775807",
    "-9223372036854775807",
    "4611686018427387904",
    "-4611686018427387904",
];

const ARITH_OPS: [&str; 6] = ["+", "-", "*", "&", "|", "^"];
const DIVISORS: [&str; 12] = [
    "1", "-1", "3", "-3", "5", "-5", "7", "-7", "255", "-255", "1000003", "-1000003",
];
const SHIFTS: [&str; 8] = ["0", "1", "3", "7", "13", "31", "62", "63"];
const CASTS: [&str; 5] = ["i8", "i32", "u8", "u32", "i64"];
const HELPERS: [&str; 8] = [
    "mix", "fold", "blend", "skew", "spread", "stir", "carve", "braid",
];

#[derive(Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }

    pub fn below(&mut self, limit: usize) -> usize {
        if limit == 0 {
            return 0;
        }
        let bound = u64::try_from(limit).unwrap_or(u64::MAX);
        usize::try_from(self.next_u64() % bound).unwrap_or(0)
    }

    pub fn pick(&mut self, items: &[&'static str]) -> &'static str {
        items.get(self.below(items.len())).copied().unwrap_or("0")
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeneratedProgram {
    pub seed: u64,
    pub source: String,
    pub lines: usize,
}

#[derive(Clone)]
struct ProgramSpec {
    helper: &'static str,
    op1: &'static str,
    op2: &'static str,
    op3: &'static str,
    shift1: &'static str,
    shift2: &'static str,
    shift3: &'static str,
    divisor: &'static str,
    args: [&'static str; 3],
    data: [&'static str; 4],
    init: &'static str,
    body: String,
    tail: String,
    cast: &'static str,
}

fn atom(rng: &mut Rng, vars: &[&'static str]) -> String {
    rng.pick(vars).to_owned()
}

fn expression(rng: &mut Rng, depth: usize, vars: &[&'static str]) -> String {
    if depth == 0 {
        return atom(rng, vars);
    }
    match rng.below(12) {
        0..=4 => {
            let left = expression(rng, depth - 1, vars);
            let right = expression(rng, depth - 1, vars);
            let op = rng.pick(&ARITH_OPS);
            format!("({left} {op} {right})")
        }
        5 => {
            let left = expression(rng, depth - 1, vars);
            let right = expression(rng, depth - 1, vars);
            let first = rng.pick(&SHIFTS);
            let second = rng.pick(&SHIFTS);
            format!("(({left} << {first}) ^ ({right} >> {second}))")
        }
        6 => {
            let value = expression(rng, depth - 1, vars);
            let divisor = rng.pick(&DIVISORS);
            format!("({value} / {divisor})")
        }
        7 => {
            let value = expression(rng, depth - 1, vars);
            let divisor = rng.pick(&DIVISORS);
            format!("({value} % {divisor})")
        }
        8 => {
            let value = expression(rng, depth - 1, vars);
            format!("(-({value}))")
        }
        9 => {
            let left = expression(rng, depth - 1, vars);
            let right = expression(rng, depth - 1, vars);
            format!("(({left} & {right}) | ({left} ^ {right}))")
        }
        10 => {
            let value = expression(rng, depth - 1, vars);
            format!("(({value} as i32) as i64)")
        }
        _ => {
            let condition = expression(rng, depth - 1, vars);
            let first = expression(rng, depth - 1, vars);
            let second = expression(rng, depth - 1, vars);
            format!("(when {{ {condition} < 0 => {first}, _ => {second} }})")
        }
    }
}

fn spec_from_rng(rng: &mut Rng) -> ProgramSpec {
    let mut spec = ProgramSpec {
        helper: rng.pick(&HELPERS),
        op1: rng.pick(&ARITH_OPS),
        op2: rng.pick(&ARITH_OPS),
        op3: rng.pick(&ARITH_OPS),
        shift1: rng.pick(&SHIFTS),
        shift2: rng.pick(&SHIFTS),
        shift3: rng.pick(&SHIFTS),
        divisor: rng.pick(&DIVISORS),
        args: [
            rng.pick(&BOUNDARY_CONSTANTS),
            rng.pick(&BOUNDARY_CONSTANTS),
            rng.pick(&BOUNDARY_CONSTANTS),
        ],
        data: [
            rng.pick(&BOUNDARY_CONSTANTS),
            rng.pick(&BOUNDARY_CONSTANTS),
            rng.pick(&BOUNDARY_CONSTANTS),
            rng.pick(&BOUNDARY_CONSTANTS),
        ],
        init: rng.pick(&BOUNDARY_CONSTANTS),
        body: String::new(),
        tail: String::new(),
        cast: rng.pick(&CASTS),
    };
    let inputs = ["a", "b", "c"];
    let locals = ["a", "b", "c", "d"];
    let depth = 2 + rng.below(2);
    let tail_depth = 1 + rng.below(2);
    spec.body = expression(rng, depth, &inputs);
    spec.tail = expression(rng, tail_depth, &locals);
    spec
}

fn mutate_spec(rng: &mut Rng, spec: &mut ProgramSpec) {
    let inputs = ["a", "b", "c"];
    let locals = ["a", "b", "c", "d"];
    match rng.below(6) {
        0 => spec.op1 = rng.pick(&ARITH_OPS),
        1 => spec.op2 = rng.pick(&ARITH_OPS),
        2 => spec.divisor = rng.pick(&DIVISORS),
        3 => spec.shift1 = rng.pick(&SHIFTS),
        4 => spec.args[rng.below(3)] = rng.pick(&BOUNDARY_CONSTANTS),
        _ => {
            spec.body = expression(rng, 2, &inputs);
            spec.tail = expression(rng, 1, &locals);
        }
    }
    if rng.below(2) == 0 {
        spec.cast = rng.pick(&CASTS);
    }
}

fn render(spec: &ProgramSpec) -> String {
    let ProgramSpec {
        helper,
        op1,
        op2,
        op3,
        shift1,
        shift2,
        shift3,
        divisor,
        args,
        data,
        init,
        body,
        tail,
        cast,
    } = spec;
    let a0 = args[0];
    let a1 = args[1];
    let a2 = args[2];
    let d0 = data[0];
    let d1 = data[1];
    let d2 = data[2];
    let d3 = data[3];
    format!(
        "fn {helper}(a: i64, b: i64, c: i64) -> i64 {{\n\
    let d: i64 = {body}\n\
    let e: i64 = {tail}\n\
    var r: i64 = d {op1} e\n\
    if (r < 0) || (a != b) {{\n\
        r = (r << {shift1}) ^ (r >> {shift2})\n\
    }} else {{\n\
        r = r {op2} e {op3} d\n\
    }}\n\
    let narrow: {cast} = r as {cast}\n\
    return r + (narrow as i64) / {divisor} + (r % {divisor})\n\
}}\n\
fn main() {{\n\
    print_i64({helper}({a0}, {a1}, {a2}))\n\
    var xs: [4]i64 = [{d0}, {d1}, {d2}, {d3}]\n\
    var acc: i64 = {init}\n\
    var i: i64 = 0\n\
    while i < 4 {{\n\
        acc = (acc {op1} xs[i]) ^ (i << {shift3}) {op3} ({a1})\n\
        i += 1\n\
    }}\n\
    print_i64(acc)\n\
    print_i64((acc as i32) as i64)\n\
    print_i64(acc / {divisor})\n\
    print_i64(acc % {divisor})\n\
}}\n"
    )
}

fn finish(seed: u64, source: String) -> GeneratedProgram {
    let lines = source.lines().count();
    GeneratedProgram {
        seed,
        source,
        lines,
    }
}

pub fn generate(seed: u64) -> GeneratedProgram {
    let mut rng = Rng::new(seed);
    let spec = spec_from_rng(&mut rng);
    finish(seed, render(&spec))
}

pub fn mutate(parent_seed: u64, seed: u64) -> GeneratedProgram {
    let mut parent_rng = Rng::new(parent_seed);
    let mut spec = spec_from_rng(&mut parent_rng);
    let mut rng = Rng::new(seed);
    let mutations = 1 + rng.below(3);
    for _ in 0..mutations {
        mutate_spec(&mut rng, &mut spec);
    }
    finish(seed, render(&spec))
}
