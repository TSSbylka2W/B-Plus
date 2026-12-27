mod support;

use support::{bpc, check_case, temp_dir};
const HENSEL_SOURCE: &str = "fn divmod(x: u64, y: u64) -> u64 {\n\
    let a: u64 = x / 3\n\
    let b: u64 = x % 3\n\
    let c: u64 = y / 7\n\
    let d: u64 = y % 7\n\
    let e: u64 = (x + y) / 5\n\
    let f: u64 = (x + y) % 5\n\
    return (a ^ b ^ c ^ d ^ e ^ f) + (x / 9) * 0 + (x % 11)\n\
    }\n\
    fn main() {\n\
    let one: u64 = 1 as u64\n\
    let a: u64 = (one << 63) + 1234567890123456789 as u64\n\
    let b: u64 = (one << 62) + 987654321098765432 as u64\n\
    print_i64(divmod(a, b) as i64)\n\
    print_i64(divmod(1234567890123456789 as u64, 987654321098765432 as u64) as i64)\n\
    print_i64(divmod(0 as u64, 3 as u64) as i64)\n\
    }\n";
const ANF_SOURCE: &str = "fn mix(a: i64, b: i64) -> i64 {\n\
    let diff: i64 = (a | b) & ~(a & b)\n\
    let zero: i64 = a & ~a\n\
    let left: i64 = (a | b) & ~b\n\
    return diff ^ zero ^ left\n\
    }\n\
    fn main() {\n\
    print_i64(mix(0x55AA, 0x0FF0))\n\
    print_i64(mix(-1, 12345))\n\
    print_i64(mix(42, 42))\n\
    }\n";
const BITPLANE_SOURCE: &str = "fn main() {\n\
    let raw: [32]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]\n\
    var p: BitPlane<256> = raw as BitPlane<256>\n\
    let ones: BitPlane<256> = p ^ ~p\n\
    let zero: BitPlane<256> = p & ~p\n\
    let flip: BitPlane<256> = p ^ ones\n\
    let back: BitPlane<256> = ~flip\n\
    let same: bool = back == p\n\
    let q: BitPlane<64> = 5 as BitPlane<64>\n\
    let r: BitPlane<64> = q ^ ~q\n\
    let out: [32]u8 = back as [32]u8\n\
    print_i64(out[0] as i64)\n\
    print_bool(same)\n\
    print_i64(r as i64)\n\
    let z: [32]u8 = zero as [32]u8\n\
    print_i64(z[0] as i64)\n\
    }\n";
const MORTON_2D: &str = "fn main() {\n\
    var g: [64]i64 = [0; 64]\n\
    var y: i64 = 0\n\
    while y < 8 {\n\
        var x: i64 = 0\n\
        while x < 8 {\n\
            g[y * 8 + x] = y * 10 + x\n\
            x += 1\n\
        }\n\
        y += 1\n\
    }\n\
    var total: i64 = 0\n\
    y = 0\n\
    while y < 8 {\n\
        var x: i64 = 0\n\
        while x < 8 {\n\
            total += g[y * 8 + x]\n\
            x += 1\n\
        }\n\
        y += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";
const MORTON_3D: &str = "fn main() {\n\
    var g: [512]i64 = [0; 512]\n\
    var z: i64 = 0\n\
    while z < 8 {\n\
        var y: i64 = 0\n\
        while y < 8 {\n\
            var x: i64 = 0\n\
            while x < 8 {\n\
                g[z * 64 + y * 8 + x] = z * 100 + y * 10 + x\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        z += 1\n\
    }\n\
    var total: i64 = 0\n\
    z = 0\n\
    while z < 8 {\n\
        var y: i64 = 0\n\
        while y < 8 {\n\
            var x: i64 = 0\n\
            while x < 8 {\n\
                total += g[z * 64 + y * 8 + x]\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        z += 1\n\
    }\n\
    print_i64(total)\n\
    print_i64(g[5 * 64 + 3 * 8 + 7])\n\
    }\n";
const MORTON_COPY: &str = "fn main() {\n\
    var a: [16]i64 = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16]\n\
    var b: [16]i64 = [0; 16]\n\
    b = a\n\
    var total: i64 = 0\n\
    var y: i64 = 0\n\
    while y < 4 {\n\
        var x: i64 = 0\n\
        while x < 4 {\n\
            total += b[y * 4 + x]\n\
            x += 1\n\
        }\n\
        y += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";
const MORTON_SMALL: &str = "fn main() {\n\
    var g: [8]i64 = [1,2,3,4,5,6,7,8]\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < 8 {\n\
        total += g[i]\n\
        i += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";
const LUT_SOURCE: &str = "fn classify(d: i64) -> i64 {\n\
    let x: i64 = d & 15\n\
    return when {\n\
        x == 0 => 7\n\
        x == 1 => 19\n\
        x == 2 => 43\n\
        x == 3 => 61\n\
        x == 4 => 89\n\
        x == 5 => 101\n\
        x == 6 => 127\n\
        x == 7 => 149\n\
        x == 8 => 173\n\
        x == 9 => 191\n\
        x == 10 => 211\n\
        x == 11 => 229\n\
        x == 12 => 251\n\
        x == 13 => 13\n\
        x == 14 => 29\n\
        _ => 31\n\
    }\n\
    }\n\
    fn main() {\n\
    var i: i64 = 0\n\
    var acc: i64 = 0\n\
    while i < 64 {\n\
        acc += classify(i)\n\
        i += 1\n\
    }\n\
    print_i64(acc)\n\
    print_i64(classify(7))\n\
    print_i64(classify(-1))\n\
    }\n";
const SLOTS_SOURCE: &str = "fn testbuf(a: i64, b: i64) -> i64 {\n\
    var x: [4][4]i64 = [[0; 4]; 4]\n\
    var y: [4][4]i64 = [[0; 4]; 4]\n\
    x[0][0] = a\n\
    y[0][0] = b\n\
    x[1][2] = y[0][0] + 3\n\
    var s: [16]u8 = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16]\n\
    s[3] = 42\n\
    return x[0][0] + x[1][2] + s[3] as i64\n\
    }\n\
    fn main() { print_i64(testbuf(2, 5)) }\n";
const ALLOC_SOURCE: &str = "fn main() {\n\
    let p: i64 = mem_alloc_zeroed(16)\n\
    if p == 0 { mem_free(p); return }\n\
    let ws: i64 = mem_write_i64(p, 0, 42)\n\
    if ws < 0 { mem_free(p); return }\n\
    let x: i64 = mem_read_i64(p, 0)\n\
    print_i64(x)\n\
    mem_free(p)\n\
    }\n";
const FIVE_D_SOURCE: &str = "fn work(n: i64[0..3]) -> i64 {\n\
    var a: [2][2][2][2][2]i64 = [[[[[1; 2]; 2]; 2]; 2]; 2]\n\
    var b: [2][2][2][2][2]i64 = [[[[[0; 2]; 2]; 2]; 2]; 2]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            for k in 0..n {\n\
                for l in 0..n {\n\
                    for m in 0..n {\n\
                        b[i][j][k][l][m] = a[i][j][k][l][m] * 3 + 1\n\
                    }\n\
                }\n\
            }\n\
        }\n\
    }\n\
    return b[1][1][1][1][1] + b[0][0][0][0][0]\n\
    }\n\
    fn main() { print_i64(work(2)) }\n";
fn ir_text(name: &str, source: &str) -> String {
    let dir = temp_dir(&format!("{name}-ir"));
    let path = dir.join("case.bplus");
    std::fs::write(&path, support::legacy_source(source)).expect("write source");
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
#[test]
fn hensel_anf_and_bitplane_rewrites_match_all_backends() {
    let hensel = check_case("hensel", HENSEL_SOURCE);
    assert_eq!(hensel, "2975933642505799389\n173878689246430172\n0\n");
    let hensel_ir = ir_text("hensel", HENSEL_SOURCE);
    assert!(hensel_ir.contains("2863311530"), "hensel magic missing");
    assert!(hensel_ir.contains("Select"), "hensel correction missing");
    assert!(!hensel_ir.contains("Divide"), "hensel left divide");
    assert!(!hensel_ir.contains("Remainder"), "hensel left remainder");
    let anf = check_case("anf", ANF_SOURCE);
    assert_eq!(anf, "2640\n0\n0\n");
    let anf_ir = ir_text("anf", ANF_SOURCE);
    assert!(anf_ir.contains("BitAnd"), "anf lost bitand");
    assert!(anf_ir.contains("BitXor"), "anf lost bitxor");
    assert!(!anf_ir.contains("BitOr"), "anf left bitor");
    assert!(!anf_ir.contains("BitNot"), "anf left bitnot");
    let bitplane = check_case("bitplane", BITPLANE_SOURCE);
    assert_eq!(bitplane, "1\ntrue\n-1\n0\n");
    let bitplane_ir = ir_text("bitplane", BITPLANE_SOURCE);
    assert!(bitplane_ir.contains("ty: Int(U64)"), "bitplane not swar");
    assert!(
        bitplane_ir.contains("Int(18446744073709551615)"),
        "bitplane complement constant missing"
    );
}
#[test]
fn morton_layouts_match_all_backends_and_emit_expected_masks() {
    let two = check_case("morton-2d", MORTON_2D);
    assert_eq!(two, "2464\n");
    let two_ir = ir_text("morton-2d", MORTON_2D);
    assert!(
        two_ir.contains("6148914691236517205"),
        "morton 2d spread mask missing"
    );
    let three = check_case("morton-3d", MORTON_3D);
    assert_eq!(three, "198912\n537\n");
    let three_ir = ir_text("morton-3d", MORTON_3D);
    assert!(
        three_ir.contains("1317624576693539401"),
        "morton 3d spread mask missing"
    );
    let copy = check_case("morton-copy", MORTON_COPY);
    assert_eq!(copy, "136\n");
    let copy_ir = ir_text("morton-copy", MORTON_COPY);
    assert!(
        copy_ir.contains("6148914691236517205"),
        "morton copy did not transform linked slots"
    );
    let small = check_case("morton-small", MORTON_SMALL);
    assert_eq!(small, "36\n");
    let small_ir = ir_text("morton-small", MORTON_SMALL);
    assert!(
        !small_ir.contains("6148914691236517205") && !small_ir.contains("1317624576693539401"),
        "morton transformed a two-element-side array"
    );
}
#[test]
fn lut_memory_pack_and_five_d_pipeline_match_all_backends() {
    let lut = check_case("lut-classify", LUT_SOURCE);
    assert_eq!(lut, "6896\n149\n31\n");
    let lut_ir = ir_text("lut-classify", LUT_SOURCE);
    assert!(lut_ir.contains("ShuffleLut"), "lut shuffle missing");
    assert!(!lut_ir.contains("Select"), "lut left select chain");

    let slots = check_case("slots-pack", SLOTS_SOURCE);
    assert_eq!(slots, "52\n");
    let slots_ir = ir_text("slots-pack", SLOTS_SOURCE);
    assert!(slots_ir.contains("slots: 3"), "slot coloring did not pack");

    let alloc = check_case("heap-promote", ALLOC_SOURCE);
    assert_eq!(alloc, "42\n");
    let alloc_ir = ir_text("heap-promote", ALLOC_SOURCE);
    assert!(
        alloc_ir.contains("slots: 1"),
        "heap allocation was not promoted"
    );

    let five = check_case("five-d", FIVE_D_SOURCE);
    assert_eq!(five, "8\n");
}
