use crate::error::CliError;
use bpc_hir::{
    HirExpr, HirExprKind, HirLiteral, HirPipeline, HirPipelinePass, HirProgram, HirStmt,
    HirStmtKind,
};
use std::fmt::Write as _;

#[derive(Clone, Copy)]
struct ResourceSpec {
    hlsl_type: &'static str,
    register: char,
    structured: bool,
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
        let spec = resource_spec(type_name)?;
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

fn resource_spec(name: &str) -> Result<ResourceSpec, CliError> {
    match name {
        "input" | "texture" | "texture2d" => Ok(ResourceSpec {
            hlsl_type: "Texture2D<float4>",
            register: 't',
            structured: false,
        }),
        "transient" | "output" | "rwtexture" | "rwtexture2d" => Ok(ResourceSpec {
            hlsl_type: "RWTexture2D<float4>",
            register: 'u',
            structured: false,
        }),
        "structured" => Ok(ResourceSpec {
            hlsl_type: "StructuredBuffer<float4>",
            register: 't',
            structured: true,
        }),
        "rwstructured" => Ok(ResourceSpec {
            hlsl_type: "RWStructuredBuffer<float4>",
            register: 'u',
            structured: true,
        }),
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
            let _ = writeln!(out, "    float4 value{index} = {load};");
        }
    }
    let value = if reads.is_empty() {
        "float4(0, 0, 0, 0)"
    } else {
        "value0"
    };
    for resource in &writes {
        let slot = if resource.spec.structured {
            "tid.x"
        } else {
            "tid.xy"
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

fn property<'a>(statements: &'a [HirStmt], target: &str) -> Option<&'a HirExpr> {
    statements
        .iter()
        .find_map(|statement| match &statement.kind {
            HirStmtKind::PropertyAssign {
                target: name,
                value,
            } if name == target => Some(value),
            _ => None,
        })
}

fn opaque_name(expr: &HirExpr) -> Option<&str> {
    if let HirExprKind::Opaque { name, .. } = &expr.kind {
        Some(name.as_str())
    } else {
        None
    }
}

fn string_value(expr: &HirExpr) -> Option<String> {
    if let HirExprKind::Literal(HirLiteral::String(text)) = &expr.kind {
        let inner = text
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(text);
        Some(inner.to_owned())
    } else {
        None
    }
}

fn int_value(expr: &HirExpr) -> Option<u128> {
    if let HirExprKind::Literal(HirLiteral::Int { value, .. }) = &expr.kind {
        Some(*value)
    } else {
        None
    }
}
