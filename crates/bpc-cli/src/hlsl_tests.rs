use crate::hlsl::generate;

const BLUR: &str = "pipeline Blur {\n\
    resource scene {\n        type = input\n        format = \"rgba8\"\n    }\n\
    resource bright {\n        type = transient\n        format = \"rgba16f\"\n    }\n\
    resource out {\n        type = output\n        format = \"rgba8\"\n    }\n\
    pass bright_pass {\n        shader = \"bright.hlsl\"\n        read = scene\n        write = bright\n        dispatch(8, 8, 1)\n    }\n\
    pass blur_pass {\n        shader = \"blur.hlsl\"\n        read = bright\n        write = out\n        dispatch(16, 16, 1)\n    }\n}";

fn program(source: &str) -> Result<bpc_hir::HirProgram, String> {
    crate::pipeline::lower_hir_source(source, "test.bplus").map_err(|items| {
        items
            .iter()
            .map(|item| item.message().to_owned())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

fn render(source: &str) -> Result<String, String> {
    let hir = program(source)?;
    generate(&hir).map_err(|error| format!("{error:?}"))
}

#[test]
fn renders_blur_pipeline() {
    let hir = program(BLUR).expect("valid pipeline");
    let text = generate(&hir).expect("hlsl");
    assert!(text.starts_with("#include \"/Engine/Public/Platform.ush\"\n\n"));
    assert!(text.contains("Texture2D<float4> scene : register(t0);\n"));
    assert!(text.contains("RWTexture2D<float4> bright : register(u0);\n"));
    assert!(text.contains("RWTexture2D<float4> out : register(u1);\n"));
    assert!(text.contains(
        "#include \"bright.hlsl\"\n[numthreads(8, 8, 1)]\n\
         void bright_pass(uint3 tid : SV_DispatchThreadID)\n{\n\
         \x20   uint3 coord = uint3(tid.xy, 0);\n\
         \x20   float4 value0 = scene.Load(coord);\n\
         \x20   bright[tid.xy] = value0;\n}\n"
    ));
    assert!(text.contains(
        "#include \"blur.hlsl\"\n[numthreads(16, 16, 1)]\n\
         void blur_pass(uint3 tid : SV_DispatchThreadID)\n{\n\
         \x20   uint3 coord = uint3(tid.xy, 0);\n\
         \x20   float4 value0 = bright.Load(coord);\n\
         \x20   out[tid.xy] = value0;\n}\n"
    ));
}

#[test]
fn handles_structured_and_default_dispatch() {
    let source = "pipeline P {\n\
        resource src {\n type = structured\n }\n\
        resource dst {\n type = rwstructured\n }\n\
        pass copy {\n read = src\n write = dst\n }\n}";
    let hir = program(source).expect("valid pipeline");
    let text = generate(&hir).expect("hlsl");
    assert!(text.contains("StructuredBuffer<float4> src : register(t0);\n"));
    assert!(text.contains("RWStructuredBuffer<float4> dst : register(u0);\n"));
    assert!(text.contains("[numthreads(1, 1, 1)]\n"));
    assert!(text.contains("float4 value0 = src.Load(tid.x);\n"));
    assert!(text.contains("dst[tid.x] = value0;\n"));
}

#[test]
fn rejects_missing_or_invalid_pipelines() {
    let plain = program("fn main() {}").expect("valid plain program");
    assert!(generate(&plain).is_err());
    let no_type = "pipeline P { resource r { format = \"rgba8\" } pass p { read = r } }";
    assert!(render(no_type).is_err());
    let bad_type = "pipeline P { resource r { type = magic } pass p { write = r } }";
    assert!(render(bad_type).is_err());
    let unknown = "pipeline P { resource r { type = input } pass p { read = missing } }";
    assert!(render(unknown).is_err());
    let readonly = "pipeline P { resource r { type = input } pass p { write = r } }";
    assert!(render(readonly).is_err());
    let bad_dispatch = "pipeline P { pass p { dispatch(1, 2) } }";
    assert!(render(bad_dispatch).is_err());
}

#[test]
fn renders_gpu_struct_layout_and_offsets() {
    let source = "#[repr(C)]\nstruct GpuRecord { id: u32, pos: [4]f32, flags: u64 }\n\
        pipeline P {\n\
            resource src { type = structured element = GpuRecord }\n\
            resource dst { type = rwstructured element = GpuRecord }\n\
            pass copy { read = src write = dst }\n\
        }";
    let text = render(source).expect("valid gpu struct");
    assert!(text.contains(
        "struct GpuRecord {\n\
         \x20   uint id; // offset 0, size 4\n\
         \x20   float pos[4]; // offset 4, size 16\n\
         \x20   uint64_t flags; // offset 24, size 8\n\
         }; // size 32, align 8\n\n"
    ));
    assert!(text.contains("StructuredBuffer<GpuRecord> src : register(t0);\n"));
    assert!(text.contains("RWStructuredBuffer<GpuRecord> dst : register(u0);\n"));
    assert!(text.contains("    GpuRecord value0 = src.Load(tid.x);\n"));
    assert!(text.contains("    dst[tid.x] = value0;\n"));
}

#[test]
fn renders_nested_gpu_struct_once() {
    let source = "#[repr(C)]\nstruct Vec4 { x: f32, y: f32, z: f32, w: f32 }\n\
        #[repr(C)]\nstruct GpuRecord { pos: Vec4, flags: u64, extra: u64 }\n\
        pipeline P {\n\
            resource src { type = structured element = GpuRecord }\n\
            resource dst { type = rwstructured element = GpuRecord }\n\
            pass copy { read = src write = dst }\n\
        }";
    let text = render(source).expect("nested gpu struct");
    assert_eq!(text.matches("struct Vec4 {").count(), 1);
    assert_eq!(text.matches("struct GpuRecord {").count(), 1);
    assert!(text.contains("    Vec4 pos; // offset 0, size 16\n"));
    assert!(text.contains("    uint64_t flags; // offset 16, size 8\n"));
    assert!(text.contains("}; // size 32, align 8\n"));
}

#[test]
fn rejects_invalid_gpu_structs() {
    let packed = "#[packed]\nstruct S { x: f32, y: f32, z: f32, w: f32 }\n\
        pipeline P { resource r { type = structured element = S } }";
    assert!(render(packed).is_err());
    let endian = "#[repr(C)]\nstruct S { x: be_u32, pad: [3]u32 }\n\
        pipeline P { resource r { type = structured element = S } }";
    assert!(render(endian).is_err());
}

#[test]
fn allows_write_without_read() {
    let source =
        "pipeline P { resource r { type = output } pass p { shader = \"p.hlsl\" write = r } }";
    let hir = program(source).expect("hir");
    let text = generate(&hir).expect("hlsl");
    assert!(text.contains("#include \"p.hlsl\"\n"));
    assert!(text.contains("r[tid.xy] = float4(0, 0, 0, 0);\n"));
}
