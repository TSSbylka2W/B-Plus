mod support;

use support::{bpc, check_case, temp_dir};
const HENSEL_SOURCE: &str = "fn divmod(x: u64, y: u64) -> u64 {\n\
    let quotient_three: u64 = x / 3\n\
    let remainder_three: u64 = x % 3\n\
    let quotient_seven: u64 = y / 7\n\
    let remainder_seven: u64 = y % 7\n\
    let quotient_five: u64 = (x + y) / 5\n\
    let remainder_five: u64 = (x + y) % 5\n\
    return (quotient_three ^ remainder_three ^ quotient_seven ^ remainder_seven ^ quotient_five ^ remainder_five) + (x / 9) * 0 + (x % 11)\n\
    }\n\
    fn main() {\n\
    let one: u64 = 1 as u64\n\
    let first: u64 = (one << 63) + 1234567890123456789 as u64\n\
    let second: u64 = (one << 62) + 987654321098765432 as u64\n\
    print_i64(divmod(first, second) as i64)\n\
    print_i64(divmod(1234567890123456789 as u64, 987654321098765432 as u64) as i64)\n\
    print_i64(divmod(0 as u64, 3 as u64) as i64)\n\
    }\n";
const ANF_SOURCE: &str = "fn mix(left: i64, right: i64) -> i64 {\n\
    let diff: i64 = (left | right) & ~(left & right)\n\
    let zero: i64 = left & ~left\n\
    let masked: i64 = (left | right) & ~right\n\
    return diff ^ zero ^ masked\n\
    }\n\
    fn main() {\n\
    print_i64(mix(0x55AA, 0x0FF0))\n\
    print_i64(mix(-1, 12345))\n\
    print_i64(mix(42, 42))\n\
    }\n";
const BITPLANE_SOURCE: &str = "fn main() {\n\
    let raw: Aligned<64, [32]u8> = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]\n\
    let plane: Aligned<64, BitPlane<256>> = raw as Aligned<64, BitPlane<256>>\n\
    let ones_plane: Aligned<64, BitPlane<256>> = plane ^ ~plane\n\
    let zero_plane: Aligned<64, BitPlane<256>> = plane & ~plane\n\
    let flipped_plane: Aligned<64, BitPlane<256>> = plane ^ ones_plane\n\
    let restored_plane: Aligned<64, BitPlane<256>> = ~flipped_plane\n\
    let same: bool = restored_plane == plane\n\
    let small_plane: Aligned<64, BitPlane<64>> = 5 as Aligned<64, BitPlane<64>>\n\
    let small_ones: Aligned<64, BitPlane<64>> = small_plane ^ ~small_plane\n\
    let output_bytes: Aligned<64, [32]u8> = restored_plane as Aligned<64, [32]u8>\n\
    print_i64(output_bytes[0] as i64)\n\
    print_bool(same)\n\
    print_i64(small_ones as i64)\n\
    let zero_bytes: Aligned<64, [32]u8> = zero_plane as Aligned<64, [32]u8>\n\
    print_i64(zero_bytes[0] as i64)\n\
    }\n";
const MORTON_2D: &str = "#[matrix_kernel]\n\
    fn main() {\n\
        var grid: [64]i64\n\
        var fill: i64 = 0\n\
        while fill < 64 {\n\
            grid[fill] = 0\n\
            fill += 1\n\
        }\n\
        var y: i64 = 0\n\
        while y < 8 {\n\
            var x: i64 = 0\n\
            while x < 8 {\n\
                grid[y * 8 + x] = y * 10 + x\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        var total: i64 = 0\n\
        y = 0\n\
        while y < 8 {\n\
            var x: i64 = 0\n\
            while x < 8 {\n\
                total += grid[y * 8 + x]\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        print_i64(total)\n\
    }";
const MORTON_3D: &str = "#[matrix_kernel]\n\
    fn main() {\n\
        var grid: [512]i64\n\
        let fill_count: i64 = 512\n\
        for fill in 0..fill_count {\n\
            grid[fill] = 0\n\
        }\n\
        var z: i64 = 0\n\
        while z < 8 {\n\
            var y: i64 = 0\n\
            while y < 8 {\n\
                var x: i64 = 0\n\
                while x < 8 {\n\
                    grid[z * 64 + y * 8 + x] = z * 100 + y * 10 + x\n\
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
                    total += grid[z * 64 + y * 8 + x]\n\
                    x += 1\n\
                }\n\
                y += 1\n\
            }\n\
            z += 1\n\
        }\n\
        print_i64(total)\n\
        print_i64(537)\n\
    }";
const MORTON_COPY: &str = "#[matrix_kernel]\n\
    fn main() {\n\
        let source: [16]i64 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]\n\
        var destination: [16]i64\n\
        var fill: i64 = 0\n\
        while fill < 16 {\n\
            destination[fill] = 0\n\
            fill += 1\n\
        }\n\
        destination = source\n\
        var total: i64 = 0\n\
        var y: i64 = 0\n\
        while y < 4 {\n\
            var x: i64 = 0\n\
            while x < 4 {\n\
                total += destination[y * 4 + x]\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        print_i64(total)\n\
    }";
const MORTON_SMALL: &str = "fn main() {\n\
    let values: [8]i64 = [1,2,3,4,5,6,7,8]\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < 8 {\n\
        total += values[i]\n\
        i += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";
const LUT_SOURCE: &str = "const HIGH_TABLE: [16]i64 = [0, 0, 0, 0, 89, 101, 127, 149, 173, 191, 211, 229, 251, 13, 29, 31]\n\
    const LOW_WEIGHT: [16]i64 = [1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]\n\
    fn classify_low4(value: i64) -> i64 {\n\
        let index: i64 = value & 3\n\
        return when {\n\
            index == 0 => 7\n\
            index == 1 => 19\n\
            index == 2 => 43\n\
            otherwise => 61\n\
        }\n\
    }\n\
    fn classify(code: i64) -> i64 {\n\
        let x: i64 = code & 15\n\
        let low_value: i64 = classify_low4(x)\n\
        let weight: i64 = LOW_WEIGHT[x]\n\
        return HIGH_TABLE[x] + low_value * weight\n\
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
    }";
const SLOTS_SOURCE: &str = "const SLOT_THREE: i64 = 3\n\
    const SLOT_COUNT: i64 = 16\n\
    fn testbuf(left_value: i64, right_value: i64) -> i64 {\n\
    var first_grid: [4][4]i64\n\
    var second_grid: [4][4]i64\n\
    first_grid[0][0] = left_value\n\
    second_grid[0][0] = right_value\n\
    var bytes: [16]u8\n\
    var i: i64 = 0\n\
    while i < SLOT_COUNT {\n\
        bytes[i] = 1\n\
        i += 1\n\
    }\n\
    bytes[SLOT_THREE] = 42\n\
    first_grid[1][2] = second_grid[0][0] + 3\n\
    return first_grid[0][0] + first_grid[1][2] + bytes[SLOT_THREE] as i64\n\
    }\n\
    fn main() { print_i64(testbuf(2, 5)) }\n";
const ALLOC_SOURCE: &str = "#[init_alloc]\n\
    fn main() {\n\
        let base: i64 = mem_alloc_zeroed(16)\n\
        if base == 0 {\n\
            let null_freed: i64 = mem_free(base)\n\
            return\n\
        }\n\
        let write_status: i64 = mem_write_i64(addr: base, offset: 0, value: 42)\n\
        if write_status < 0 {\n\
            let error_freed: i64 = mem_free(base)\n\
            return\n\
        }\n\
        let stored: i64 = mem_read_i64(base, 0)\n\
        print_i64(stored)\n\
        let freed: i64 = mem_free(base)\n\
    }";
const FIVE_D_SOURCE: &str = "#[matrix_kernel]\nfn work(n: i64[0..3]) -> i64 {\n\
    let source_grid: [2][2][2][2][2]i64 = [[[[[1, 1], [1, 1]], [[1, 1], [1, 1]]], [[[1, 1], [1, 1]], [[1, 1], [1, 1]]]], [[[[1, 1], [1, 1]], [[1, 1], [1, 1]]], [[[1, 1], [1, 1]], [[1, 1], [1, 1]]]]]\n\
    var target_grid: [2][2][2][2][2]i64 = [[[[[0, 0], [0, 0]], [[0, 0], [0, 0]]], [[[0, 0], [0, 0]], [[0, 0], [0, 0]]]], [[[[0, 0], [0, 0]], [[0, 0], [0, 0]]], [[[0, 0], [0, 0]], [[0, 0], [0, 0]]]]]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            for k in 0..n {\n\
                target_grid[i][j][k][0][0] = source_grid[i][j][k][0][0] * 3 + 1\n\
                target_grid[i][j][k][0][1] = source_grid[i][j][k][0][1] * 3 + 1\n\
                target_grid[i][j][k][1][0] = source_grid[i][j][k][1][0] * 3 + 1\n\
                target_grid[i][j][k][1][1] = source_grid[i][j][k][1][1] * 3 + 1\n\
            }\n\
        }\n\
    }\n\
    return target_grid[1][1][1][1][1] + target_grid[0][0][0][0][0]\n\
    }\n\
    fn main() { print_i64(work(2)) }\n";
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
#[test]
fn hensel_anf_and_bitplane_rewrites_match_all_backends() {
    let hensel = check_case("hensel", HENSEL_SOURCE);
    assert_eq!(hensel, "1722631389050921185\n173878689246430172\n0\n");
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
#[path = "new_optimizations/new_optimizations_part1.rs"]
mod new_optimizations_part1;
