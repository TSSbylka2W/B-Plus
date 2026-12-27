mod support;
use support::{bpc, check_case, temp_dir};

#[test]
fn vm_native_and_llvm_agree_on_arithmetic_calls_and_state() {
    let cases = [
        (
            "stack_args",
            "fn sum10(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64, i: i64, j: i64) -> i64 {\n\
             return a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8 + i * 9 + j * 10\n\
             }\n\
             fn main() {\n\
             print_i64(sum10(1, 2, 3, 4, 5, 6, 7, 8, 9, 10))\n\
             let x: i64 = 11\n\
             print_i64(sum10(x, x + 1, x + 2, x + 3, x + 4, x + 5, x + 6, x + 7, x + 8, x + 9))\n\
             }\n",
        ),
        (
            "spills_and_divisions",
            "fn mix(a: i64, b: i64) -> i64 {\n\
             let p: i64 = (a + b) * (a - b) + (a * b) / 3\n\
             let q: i64 = (-a) / 7 + (-b) % 5\n\
             let r: i64 = a * 13 + b * 17 + p * 3 + q * 11\n\
             let s: i64 = (r + a * 2 + b * 4) * (p - q) + r / 9\n\
             return s\n\
             }\n\
             fn main() {\n\
             var total: i64 = 0\n\
             var i: i64 = -5\n\
             while i <= 5 {\n\
             total += mix(i * 7, i * 11 + 3)\n\
             i += 1\n\
             }\n\
             print_i64(total)\n\
             print_i64((-7) / 2)\n\
             print_i64((-7) % 2)\n\
             }\n",
        ),
        (
            "arrays_and_pointers",
            "fn bump(p: *i64, v: i64) {\n\
             *p = *p + v\n\
             }\n\
             fn main() {\n\
             var xs: [6]i64 = [3, 1, 4, 1, 5, 9]\n\
             var acc: i64 = 0\n\
             var i: i64 = 0\n\
             while i < 6 {\n\
             bump((&mut xs[i]) as *i64, i * 2)\n\
             acc = acc * 3 + xs[i]\n\
             i += 1\n\
             }\n\
             print_i64(acc)\n\
             }\n",
        ),
        (
            "when_select",
            "fn classify(x: i64) -> i64 { return when { x < 0 => -1, x == 0 => 0, _ => x * 2 } } fn main() { var total: i64 = 0 var i: i64 = -3 while i <= 3 { total = total * 10 + classify(i) i += 1 } print_i64(total) }\n",
        ),
        (
            "plan_machine",
            "state Idle {\n\
             var count: i64[0..16] = 0\n\
             entry { print(\"idle\\n\") }\n\
             on start -> Running { count = 0 }\n\
             }\n\
             state Running {\n\
             var count: i64[0..16] = 0\n\
             on tick [count < 3] -> Self {\n\
             print_i64(count)\n\
             count += 1\n\
             }\n\
             on stop -> Idle { }\n\
             }\n\
             fire start\n\
             fire tick\n\
             fire tick\n\
             fire tick\n\
             fire tick\n\
             fire stop\n\
             fn main() { print(\"done\\n\") }\n",
        ),
    ];
    for (name, source) in cases {
        check_case(name, source);
    }
}

const VECTOR_SOURCE: &str = "fn blend(a: u8x16, b: u8x16) -> u8x16 {\n\
    return (a + b) ^ (a & b)\n\
}\n\
fn main() {\n\
    let a: [16]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]\n\
    let b: [16]u8 = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]\n\
    let r: [16]u8 = blend(a as u8x16, b as u8x16) as [16]u8\n\
    print_i64(r[0] as i64)\n\
    print_i64(r[7] as i64)\n\
    print_i64(r[15] as i64)\n\
    let inv: [16]u8 = (~(a as u8x16)) as [16]u8\n\
    print_i64(inv[0] as i64)\n\
    print_i64(inv[15] as i64)\n\
    print_bool((a as u8x16) == (a as u8x16))\n\
    print_bool((a as u8x16) == (b as u8x16))\n\
    print_bool((a as u8x16) != (b as u8x16))\n\
    let c: [32]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]\n\
    let d: [32]u8 = [32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]\n\
    let w: [32]u8 = ((c as u8x32) + (d as u8x32) - ((c as u8x32) | (d as u8x32))) as [32]u8\n\
    print_i64(w[0] as i64)\n\
    print_i64(w[15] as i64)\n\
    print_i64(w[16] as i64)\n\
    print_i64(w[31] as i64)\n\
    let winv: [32]u8 = (~(c as u8x32)) as [32]u8\n\
    print_i64(winv[0] as i64)\n\
    print_i64(winv[31] as i64)\n\
    print_bool((c as u8x32) == (c as u8x32))\n\
    print_bool((c as u8x32) != (c as u8x32))\n\
    print_bool((c as u8x32) == (d as u8x32))\n\
    print_bool((c as u8x32) != (d as u8x32))\n\
    let wa: [8]u16 = [1, 2, 3, 4, 5, 6, 7, 65535]\n\
    let wb: [8]u16 = [65535, 1, 2, 3, 4, 5, 6, 7]\n\
    let wc: [8]u16 = ((wa as u16x8) + (wb as u16x8) - ((wa as u16x8) & (wb as u16x8))) as [8]u16\n\
    print_i64(wc[0] as i64)\n\
    print_i64(wc[7] as i64)\n\
    let ha: [16]i16 = [1, -2, 3, -4, 5, -6, 7, -8, 9, -10, 11, -12, 13, -14, 15, -16]\n\
    let hb: [16]i16 = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]\n\
    let hc: [16]i16 = ((ha as i16x16) - (hb as i16x16)) as [16]i16\n\
    print_i64(hc[0] as i64)\n\
    print_i64(hc[15] as i64)\n\
    let da: [4]u32 = [1, 4000000000, 3, 4]\n\
    let db: [4]u32 = [5, 1000000000, 7, 8]\n\
    let dc: [4]u32 = (((da as u32x4) + (db as u32x4)) ^ ((da as u32x4) - (db as u32x4))) as [4]u32\n\
    print_i64(dc[0] as i64)\n\
    print_i64(dc[1] as i64)\n\
    let qa: [4]u64 = [1, 2, 3, 4000000000]\n\
    let qb: [4]u64 = [10, 20, 30, 40]\n\
    let qc: [4]u64 = ((qa as u64x4) + (qb as u64x4) - ((qa as u64x4) | (qb as u64x4))) as [4]u64\n\
    print_i64(qc[0] as i64)\n\
    print_i64(qc[3] as i64)\n\
    let ia: [2]i64 = [-1, 9223372036854775807]\n\
    let ib: [2]i64 = [1, 1]\n\
    let ic: [2]i64 = ((ia as i64x2) + (ib as i64x2)) as [2]i64\n\
    print_i64(ic[0])\n\
    print_i64(ic[1])\n\
    let sa: [16]i8 = [-128, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 127]\n\
    let sb: [16]i8 = [-1, -1, -1, -1, -1, -1, -1, -1, 1, 1, 1, 1, 1, 1, 1, 1]\n\
    let sc: [16]i8 = ((sa as i8x16) - (sb as i8x16)) as [16]i8\n\
    print_i64(sc[0] as i64)\n\
    print_i64(sc[15] as i64)\n\
}\n";

#[test]
fn vm_native_and_llvm_agree_on_vectors() {
    check_case("vectors", VECTOR_SOURCE);
    let dir = temp_dir("vectors-ir");
    let path = dir.join("vectors.bplus");
    std::fs::write(&path, support::legacy_source(VECTOR_SOURCE)).expect("write vector source");
    let ir = bpc()
        .args(["emit-llvm", &path.to_string_lossy()])
        .output()
        .expect("emit vector llvm ir");
    assert!(ir.status.success());
    let text = String::from_utf8_lossy(&ir.stdout);
    for marker in [
        "<16 x i8>",
        "<32 x i8>",
        "<16 x i16>",
        "<8 x i16>",
        "<4 x i32>",
        "<4 x i64>",
        "<2 x i64>",
        "add <32 x i8>",
        "sub <16 x i16>",
        "xor <4 x i32>",
        "and <8 x i16>",
        "or <4 x i64>",
        "xor <16 x i8>",
        "icmp eq <16 x i8>",
        "bitcast <16 x i1>",
        "icmp eq <32 x i8>",
    ] {
        assert!(text.contains(marker), "llvm ir missing `{marker}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const SCANNER_SOURCE: &str = "fn main() {\n\
    let a: [16]u8 = [3, 1, 3, 4, 5, 3, 7, 8, 9, 10, 11, 12, 13, 14, 15, 3]\n\
    print_i64(a.scan_eq(3) as i64)\n\
    print_i64(a.scan_eq(99) as i64)\n\
    let same: [16]u8 = [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7]\n\
    print_i64(same.scan_eq(7) as i64)\n\
    let b: [32]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 200, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 200]\n\
    print_i64(b.scan_eq(200) as i64)\n\
    print_i64(b.scan_eq(15) as i64)\n\
    let lut_arr: [16]u8 = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]\n\
    let r: [16]u8 = a.shuffle_lut(lut_arr)\n\
    print_i64(r[0] as i64)\n\
    print_i64(r[1] as i64)\n\
    print_i64(r[15] as i64)\n\
    let tl: [32]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 99, 98, 97, 96, 95, 94, 93, 92, 91, 90, 89, 88, 87, 86, 85, 84]\n\
    let rw: [32]u8 = b.shuffle_lut(tl)\n\
    print_i64(rw[0] as i64)\n\
    print_i64(rw[15] as i64)\n\
    print_i64(rw[17] as i64)\n\
    print_i64(rw[31] as i64)\n\
    let low: [16]u8 = [0, 128, 1, 129, 2, 130, 3, 131, 4, 132, 5, 133, 6, 134, 7, 135]\n\
    let tl16: [16]u8 = [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25]\n\
    let rl: [16]u8 = low.shuffle_lut(tl16)\n\
    print_i64(rl[0] as i64)\n\
    print_i64(rl[1] as i64)\n\
    print_i64(rl[15] as i64)\n\
    let va: BitPlane<128> = a as BitPlane<128>\n\
    let vl: BitPlane<128> = lut_arr as BitPlane<128>\n\
    let vo: BitPlane<128> = va.shuffle_lut(vl)\n\
    let vr: [16]u8 = vo as [16]u8\n\
    print_i64(va.scan_eq(3) as i64)\n\
    print_i64(vr[0] as i64)\n\
    print_i64(vr[15] as i64)\n\
    let vw: BitPlane<256> = b as BitPlane<256>\n\
    let vt: BitPlane<256> = tl as BitPlane<256>\n\
    let vwo: BitPlane<256> = vw.shuffle_lut(vt)\n\
    let vwr: [32]u8 = vwo as [32]u8\n\
    print_i64(vw.scan_eq(200) as i64)\n\
    print_i64(vwr[17] as i64)\n\
    print_i64(vwr[31] as i64)\n\
}\n";

#[test]
fn vm_native_and_llvm_agree_on_scanner_builtins() {
    check_case("scanner", SCANNER_SOURCE);
    let dir = temp_dir("scanner-ir");
    let path = dir.join("scanner.bplus");
    std::fs::write(&path, support::legacy_source(SCANNER_SOURCE)).expect("write scanner source");
    let ir = bpc()
        .args(["emit-llvm", &path.to_string_lossy()])
        .output()
        .expect("emit scanner llvm ir");
    assert!(ir.status.success());
    let text = String::from_utf8_lossy(&ir.stdout);
    for marker in [
        "icmp eq <16 x i8>",
        "icmp eq <32 x i8>",
        "bitcast <16 x i1>",
        "bitcast <32 x i1>",
        "llvm.x86.avx2.pshuf.b",
        "llvm.x86.ssse3.pshuf.b.128",
    ] {
        assert!(text.contains(marker), "llvm ir missing `{marker}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const SCANNER_VECTOR_SOURCE: &str = "fn main() {\n\
    let a: [16]u8 = [3, 1, 3, 4, 5, 3, 7, 8, 9, 10, 11, 12, 13, 14, 15, 3]\n\
    let va: u8x16 = a as u8x16\n\
    print_i64(va.scan_eq(3) as i64)\n\
    let id16: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]\n\
    let vl: u8x16 = id16 as u8x16\n\
    let r: [16]u8 = va.shuffle_lut(vl) as [16]u8\n\
    print_i64(r[0] as i64)\n\
    print_i64(r[15] as i64)\n\
    let b: [32]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 200, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 200]\n\
    let vb: u8x32 = b as u8x32\n\
    print_i64(vb.scan_eq(200) as i64)\n\
    let c: [32]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31]\n\
    let vc: u8x32 = c as u8x32\n\
    let rev32: [32]u8 = [31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]\n\
    let vt: u8x32 = rev32 as u8x32\n\
    let rw: [32]u8 = vc.shuffle_lut(vt) as [32]u8\n\
    print_i64(rw[0] as i64)\n\
    print_i64(rw[16] as i64)\n\
    print_i64(rw[31] as i64)\n\
}\n";

#[test]
fn scanner_methods_work_directly_on_vectors() {
    let output = check_case("scanner-vector", SCANNER_VECTOR_SOURCE);
    assert_eq!(
        output, "32805\n3\n3\n2147549184\n31\n15\n0\n",
        "unexpected vector scanner output"
    );
}

#[test]
fn struct_field_reordering_preserves_access() {
    let source = "struct Mixed { a: u8, b: i64, c: u8, d: i32 }\n\
        fn main() {\n\
            var one = Mixed { a: 1, b: 2, c: 3, d: 4 }\n\
            print_i64(sizeof(Mixed) as i64)\n\
            print_i64(one.a as i64)\n\
            print_i64(one.b)\n\
            print_i64(one.c as i64)\n\
            print_i64(one.d as i64)\n\
            var many: [2]Mixed = [Mixed { a: 5, b: 6, c: 7, d: 8 }, Mixed { a: 9, b: 10, c: 11, d: 12 }]\n\
            print_i64(many[1].b)\n\
            print_i64(many[0].d as i64)\n\
        }\n";
    let output = check_case("struct-reorder", source);
    assert_eq!(output, "16\n1\n2\n3\n4\n10\n8\n");
}
