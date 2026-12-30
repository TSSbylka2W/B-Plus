mod support;

use std::path::Path;

const SIMD_SOURCE: &str = r"
fn main() {
    let left_u8: Aligned<64, [16]u8> = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 255]
    let right_u8: Aligned<64, [16]u8> = [0, 2, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 1]
    let left_vector_u8: Aligned<64, u8x16> = left_u8 as Aligned<64, u8x16>
    let right_vector_u8: Aligned<64, u8x16> = right_u8 as Aligned<64, u8x16>
    let max_vector_u8: Aligned<64, u8x16> = simd_max(left_vector_u8, right_vector_u8)
    let eq_vector_u8: Aligned<64, u8x16> = simd_cmpeq(max_vector_u8, left_vector_u8)
    print_i64(simd_movemask(eq_vector_u8))
    print_i64(simd_reduce_max(max_vector_u8) as i64)
    print_bool(left_vector_u8 <= right_vector_u8)
    print_bool(left_vector_u8 == right_vector_u8)
    print_bool(left_vector_u8 != right_vector_u8)
    let left_u16: Aligned<64, [8]u16> = [1, 2, 3, 65535, 5, 6, 7, 8]
    let right_u16: Aligned<64, [8]u16> = [1, 9, 3, 65535, 5, 0, 7, 8]
    let left_vector_u16: Aligned<64, u16x8> = left_u16 as Aligned<64, u16x8>
    let right_vector_u16: Aligned<64, u16x8> = right_u16 as Aligned<64, u16x8>
    let max_vector_u16: Aligned<64, u16x8> = simd_max(left_vector_u16, right_vector_u16)
    let eq_vector_u16: Aligned<64, u16x8> = simd_cmpeq(max_vector_u16, left_vector_u16)
    print_i64(simd_movemask(eq_vector_u16))
    print_i64(simd_reduce_max(max_vector_u16) as i64)
    let left_i32: Aligned<64, [8]i32> = [-5, 2, 7, 0, 100, -1, 4, 9]
    let right_i32: Aligned<64, [8]i32> = [-9, 2, 3, 8, 50, 1, 4, 12]
    let left_vector_i32: Aligned<64, i32x8> = left_i32 as Aligned<64, i32x8>
    let right_vector_i32: Aligned<64, i32x8> = right_i32 as Aligned<64, i32x8>
    let max_vector_i32: Aligned<64, i32x8> = simd_max(left_vector_i32, right_vector_i32)
    print_i64(simd_movemask(simd_cmpeq(max_vector_i32, left_vector_i32)))
    print_i64(simd_reduce_max(max_vector_i32) as i64)
    let left_f32: Aligned<64, [4]f32> = [-1.5, 2.5, 3.0, 0.0]
    let right_f32: Aligned<64, [4]f32> = [-2.5, 2.5, 5.0, -1.0]
    let left_vector_f32: Aligned<64, f32x4> = left_f32 as Aligned<64, f32x4>
    let right_vector_f32: Aligned<64, f32x4> = right_f32 as Aligned<64, f32x4>
    let max_vector_f32: Aligned<64, f32x4> = simd_max(left_vector_f32, right_vector_f32)
    print_i64(simd_movemask(simd_cmpeq(left_vector_f32, right_vector_f32)))
    print_bool(simd_reduce_max(max_vector_f32) == 5.0)
}
";

const WIDE_SOURCE: &str = r"
fn main() {
    let left: Aligned<64, [32]i32> = [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,-5]
    let right: Aligned<64, [32]i32> = [1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1]
    let vector_left: Aligned<64, Simd<i32, 32>> = left as Aligned<64, Simd<i32, 32>>
    let vector_right: Aligned<64, Simd<i32, 32>> = right as Aligned<64, Simd<i32, 32>>
    let max_vec: Aligned<64, Simd<i32, 32>> = simd_max(vector_left, vector_right)
    print_i64(simd_movemask(simd_cmpeq(max_vec, vector_right)))
    print_i64(simd_reduce_max(max_vec) as i64)
    let left_bytes: Aligned<64, [32]u8> = [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31]
    let right_bytes: Aligned<64, [32]u8> = [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,30]
    let bytes_left_vector: Aligned<64, u8x32> = left_bytes as Aligned<64, u8x32>
    let bytes_right_vector: Aligned<64, u8x32> = right_bytes as Aligned<64, u8x32>
    print_i64(simd_movemask(simd_cmpeq(bytes_left_vector, bytes_right_vector)))
    print_i64(simd_reduce_max(simd_max(bytes_left_vector, bytes_right_vector)) as i64)
}
";

const GPU_SOURCE: &str = r#"
import "std/simd.bplus"

fn work(index: i64, shared: i64, scratch: i64) -> i64 {
    return index + shared + scratch
}

#[gpu]
fn warp_batch(item_count: i64, output_buffer: *i64) {
    output_buffer[0] = output_buffer[0] + parallel_batch(count: item_count, workers: 4, shared: 10, scratch_bytes: 64, step: work)
}

#[gpu]
fn warp_simd(input_left: *i32, input_right: *i32, output_buffer: *i64) {
    var index: i64 = 0
    var left_buffer: Aligned<64, [32]i32> = [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]
    var right_buffer: Aligned<64, [32]i32> = [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]
    while index < 32 {
        left_buffer[index] = input_left[index]
        right_buffer[index] = input_right[index]
        index = index + 1
    }
    let vec_left: Simd<i32, 32> = left_buffer as Simd<i32, 32>
    let vec_right: Simd<i32, 32> = right_buffer as Simd<i32, 32>
    let vec_max: Simd<i32, 32> = simd_max(vec_left, vec_right)
    let vec_eq: Simd<i32, 32> = simd_cmpeq(vec_max, vec_left)
    output_buffer[0] = output_buffer[0] + (simd_reduce_max(vec_max) as i64) + simd_movemask(vec_eq)
}
"#;

#[test]
fn simd_builtins_match_vm_native_and_llvm() {
    support::check_case("simd-builtins", SIMD_SOURCE);
    support::check_case("simd-wide", WIDE_SOURCE);
}

#[test]
fn strict_cli_accepts_simd_module_and_gpu_targets() {
    let dir = support::temp_dir("simd-cli");
    let std_dir = dir.join("std");
    std::fs::create_dir_all(&std_dir).expect("create std dir");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::copy(repo_root.join("std/simd.bplus"), std_dir.join("simd.bplus"))
        .expect("copy simd module");
    let source_path = dir.join("simd_cli.bplus");
    std::fs::write(&source_path, GPU_SOURCE).expect("write gpu source");
    for command in ["check", "strict"] {
        let output = support::bpc()
            .arg(command)
            .arg(&source_path)
            .output()
            .expect("run check");
        assert!(
            output.status.success(),
            "{command} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let ptx_path = dir.join("simd_cli.ptx");
    let ptx = support::bpc()
        .args(["ptx", &source_path.to_string_lossy(), "-o"])
        .arg(&ptx_path)
        .output()
        .expect("emit ptx");
    assert!(
        ptx.status.success(),
        "ptx failed: {}",
        String::from_utf8_lossy(&ptx.stderr)
    );
    let text = std::fs::read_to_string(&ptx_path).expect("read ptx");
    assert!(text.contains("shfl.sync"));
    assert!(text.contains("vote.ballot"));
    let spv_path = dir.join("simd_cli.spv");
    let spv = support::bpc()
        .args(["spirv", &source_path.to_string_lossy(), "-o"])
        .arg(&spv_path)
        .output()
        .expect("emit spirv");
    assert!(
        spv.status.success(),
        "spirv failed: {}",
        String::from_utf8_lossy(&spv.stderr)
    );
    let bytes = std::fs::read(&spv_path).expect("read spirv");
    bpc_backend::spirv::validate_bytes(&bytes).expect("valid spirv");
}
