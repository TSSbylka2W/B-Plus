use super::*;
#[test]
pub fn morton_layouts_match_all_backends_and_emit_expected_masks() {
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
pub fn lut_memory_pack_and_five_d_pipeline_match_all_backends() {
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
