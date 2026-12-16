use crate::error::CliError;
use crate::hlsl_util::{int_value, opaque_name, property, string_value};
use bpc_hir::{
    HirExpr, HirExprKind, HirPipeline, HirPipelinePass, HirProgram, HirStmt, HirStmtKind,
};
use std::fmt::Write as _;

#[derive(Clone)]
struct ResourceSpec {
    hlsl_type: String,
    register: char,
    structured: bool,
    value_type: String,
}

struct Resource {
    name: String,
    spec: ResourceSpec,
}

pub fn generate(program: &HirProgram) -> Result<String, CliError> {
    if program.pipelines.is_empty() {
        return Err(CliError::Runtime(
            "bpc hlsl: program has no pipeline".to_owned(),
        ));
    }
    let mut out = String::from("#include \"/Engine/Public/Platform.ush\"\n\n");
    let definitions = crate::hlsl_gpu::struct_definitions(program)?;
    out.push_str(&definitions);
    for (index, pipeline) in program.pipelines.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        render_pipeline(&mut out, pipeline)?;
    }
    Ok(out)
}

fn render_pipeline(out: &mut String, pipeline: &HirPipeline) -> Result<(), CliError> {
    let resources = collect_resources(out, pipeline)?;
    if !resources.is_empty() {
        out.push('\n');
    }
    for pass in &pipeline.passes {
        render_pass(out, pipeline, pass, &resources)?;
    }
    Ok(())
}

fn collect_resources(out: &mut String, pipeline: &HirPipeline) -> Result<Vec<Resource>, CliError> {
    let mut resources = Vec::new();
    let mut next_t = 0_u32;
    let mut next_u = 0_u32;
    for resource in &pipeline.resources {
        let type_name = resource_type(&resource.statements, &resource.name, pipeline)?;
        let element = crate::hlsl_gpu::resource_element(&resource.statements)?;
        let spec = resource_spec(type_name, element.as_deref())?;
        let index = if spec.register == 't' {
            let assigned = next_t;
            next_t = next_t.saturating_add(1);
            assigned
        } else {
            let assigned = next_u;
            next_u = next_u.saturating_add(1);
            assigned
        };
        let _ = writeln!(
            out,
            "{} {} : register({}{});",
            spec.hlsl_type, resource.name, spec.register, index
        );
        resources.push(Resource {
            name: resource.name.clone(),
            spec,
        });
    }
    Ok(resources)
}

fn resource_type<'a>(
    statements: &'a [HirStmt],
    name: &str,
    pipeline: &HirPipeline,
) -> Result<&'a str, CliError> {
    let expr = property(statements, "type").ok_or_else(|| {
        CliError::Runtime(format!(
            "bpc hlsl: resource `{name}` in pipeline `{}` has no `type`",
            pipeline.name
        ))
    })?;
    opaque_name(expr).ok_or_else(|| {
        CliError::Runtime(format!(
            "bpc hlsl: resource `{name}` in pipeline `{}` needs an identifier type",
            pipeline.name
        ))
    })
}

fn resource_spec(name: &str, element: Option<&str>) -> Result<ResourceSpec, CliError> {
    let texture = |hlsl_type: &str, register: char| {
        Ok(ResourceSpec {
            hlsl_type: hlsl_type.to_owned(),
            register,
            structured: false,
            value_type: "float4".to_owned(),
        })
    };
    match name {
        "input" | "texture" | "texture2d" => texture("Texture2D<float4>", 't'),
        "transient" | "output" | "rwtexture" | "rwtexture2d" => texture("RWTexture2D<float4>", 'u'),
        "structured" | "rwstructured" => {
            let value_type = element.unwrap_or("float4").to_owned();
            let (prefix, register) = if name == "structured" {
                ("StructuredBuffer", 't')
            } else {
                ("RWStructuredBuffer", 'u')
            };
            Ok(ResourceSpec {
                hlsl_type: format!("{prefix}<{value_type}>"),
                register,
                structured: true,
                value_type,
            })
        }
        other => Err(CliError::Runtime(format!(
            "bpc hlsl: unknown resource type `{other}`"
        ))),
    }
}

fn render_pass(
    out: &mut String,
    pipeline: &HirPipeline,
    pass: &HirPipelinePass,
    resources: &[Resource],
) -> Result<(), CliError> {
    let reads = resource_refs(&pass.statements, "read", resources, pipeline, pass)?;
    let writes = resource_refs(&pass.statements, "write", resources, pipeline, pass)?;
    for resource in &writes {
        if resource.spec.register != 'u' {
            return Err(CliError::Runtime(format!(
                "bpc hlsl: pass `{}` cannot write to read-only resource `{}`",
                pass.name, resource.name
            )));
        }
    }
    let shader = match property(&pass.statements, "shader") {
        Some(expr) => Some(string_value(expr).ok_or_else(|| {
            CliError::Runtime(format!(
                "bpc hlsl: `shader` in pass `{}` must be a string literal",
                pass.name
            ))
        })?),
        None => None,
    };
    let threads = dispatch(&pass.statements, &pass.name)?;
    if let Some(shader) = shader.as_deref() {
        let _ = writeln!(out, "#include \"{shader}\"");
    }
    let _ = writeln!(
        out,
        "[numthreads({}, {}, {})]",
        threads[0], threads[1], threads[2]
    );
    let _ = write!(
        out,
        "void {}(uint3 tid : SV_DispatchThreadID)\n{{\n",
        pass.name
    );
    if !reads.is_empty() {
        out.push_str("    uint3 coord = uint3(tid.xy, 0);\n");
        for (index, resource) in reads.iter().enumerate() {
            let load = if resource.spec.structured {
                format!("{}.Load(tid.x)", resource.name)
            } else {
                format!("{}.Load(coord)", resource.name)
            };
            let _ = writeln!(
                out,
                "    {} value{index} = {load};",
                resource.spec.value_type
            );
        }
    }
    for resource in &writes {
        let slot = if resource.spec.structured {
            "tid.x"
        } else {
            "tid.xy"
        };
        let value = if reads.is_empty() {
            if resource.spec.value_type == "float4" {
                "float4(0, 0, 0, 0)".to_owned()
            } else {
                format!("({})0", resource.spec.value_type)
            }
        } else {
            "value0".to_owned()
        };
        let _ = writeln!(out, "    {}[{slot}] = {value};", resource.name);
    }
    out.push_str("}\n\n");
    Ok(())
}

fn resource_refs<'a>(
    statements: &[HirStmt],
    target: &str,
    resources: &'a [Resource],
    pipeline: &HirPipeline,
    pass: &HirPipelinePass,
) -> Result<Vec<&'a Resource>, CliError> {
    let mut refs = Vec::new();
    for statement in statements {
        let HirStmtKind::PropertyAssign {
            target: name,
            value,
        } = &statement.kind
        else {
            continue;
        };
        if name != target {
            continue;
        }
        let referenced = opaque_name(value).ok_or_else(|| {
            CliError::Runtime(format!(
                "bpc hlsl: `{target}` in pass `{}` must name a resource",
                pass.name
            ))
        })?;
        let resource = resources
            .iter()
            .find(|resource| resource.name == referenced)
            .ok_or_else(|| {
                CliError::Runtime(format!(
                    "bpc hlsl: pass `{}` in pipeline `{}` references unknown resource `{referenced}`",
                    pass.name, pipeline.name
                ))
            })?;
        refs.push(resource);
    }
    Ok(refs)
}

fn dispatch(statements: &[HirStmt], pass: &str) -> Result<[u128; 3], CliError> {
    for statement in statements {
        let HirStmtKind::Expr(expr) = &statement.kind else {
            continue;
        };
        let HirExprKind::Call { callee, args } = &expr.kind else {
            continue;
        };
        if opaque_name(callee) != Some("dispatch") {
            continue;
        }
        if args.len() != 3 {
            return Err(CliError::Runtime(format!(
                "bpc hlsl: dispatch in pass `{pass}` expects 3 integer arguments"
            )));
        }
        let x = dispatch_arg(&args[0], pass)?;
        let y = dispatch_arg(&args[1], pass)?;
        let z = dispatch_arg(&args[2], pass)?;
        return Ok([x, y, z]);
    }
    Ok([1, 1, 1])
}

fn dispatch_arg(expr: &HirExpr, pass: &str) -> Result<u128, CliError> {
    int_value(expr).ok_or_else(|| {
        CliError::Runtime(format!(
            "bpc hlsl: dispatch in pass `{pass}` expects integer arguments"
        ))
    })
}
