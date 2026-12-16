use crate::hlsl::generate;

const BLUR: &str = "pipeline Blur {\n\
    resource scene {\n        type = input\n        format = \"rgba8\"\n    }\n\
    resource bright {\n        type = transient\n        format = \"rgba16f\"\n    }\n\
    resource out {\n        type = output\n        format = \"rgba8\"\n    }\n\
    pass bright_pass {\n        shader = \"bright.hlsl\"\n        read = scene\n        write = bright\n        dispatch(8, 8, 1)\n    }\n\
    pass blur_pass {\n        shader = \"blur.hlsl\"\n        read = bright\n        write = out\n        dispatch(16, 16, 1)\n    }\n}";

fn program(source: &str) -> Result<bpc_hir::HirProgram, String> {
    crate::pipeline::lower_hir_source(source, "test.b+").map_err(|items| {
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
fn allows_write_without_read() {
    let source =
        "pipeline P { resource r { type = output } pass p { shader = \"p.hlsl\" write = r } }";
    let hir = program(source).expect("hir");
    let text = generate(&hir).expect("hlsl");
    assert!(text.contains("#include \"p.hlsl\"\n"));
    assert!(text.contains("r[tid.xy] = float4(0, 0, 0, 0);\n"));
}
