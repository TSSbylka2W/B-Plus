use crate::error::CliError;
use crate::hlsl_util::{opaque_name, property};
use bpc_hir::{HirProgram, HirStmt, HirStruct};
use bpc_typecheck::{IntKind, StructLayout, Ty};
use std::collections::BTreeSet;
use std::fmt::Write as _;

pub fn resource_element(statements: &[HirStmt]) -> Result<Option<String>, CliError> {
    let Some(expr) = property(statements, "element") else {
        return Ok(None);
    };
    opaque_name(expr).map_or_else(
        || {
            Err(CliError::Runtime(
                "bpc hlsl: `element` must be a struct name".to_owned(),
            ))
        },
        |name| Ok(Some(name.to_owned())),
    )
}

pub fn struct_definitions(program: &HirProgram) -> Result<String, CliError> {
    let mut out = String::new();
    let mut emitted = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    for pipeline in &program.pipelines {
        for resource in &pipeline.resources {
            let Some(name) = resource_element(&resource.statements)? else {
                continue;
            };
            let structure = find_struct(program, &name)?;
            emit_struct(program, structure, &mut out, &mut emitted, &mut visiting)?;
        }
    }
    Ok(out)
}

fn find_struct<'a>(program: &'a HirProgram, name: &str) -> Result<&'a HirStruct, CliError> {
    program
        .structs
        .iter()
        .find(|item| item.name == name)
        .ok_or_else(|| CliError::Runtime(format!("bpc hlsl: unknown GPU struct `{name}`")))
}

fn emit_struct(
    program: &HirProgram,
    structure: &HirStruct,
    out: &mut String,
    emitted: &mut BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> Result<(), CliError> {
    if emitted.contains(&structure.name) {
        return Ok(());
    }
    if !visiting.insert(structure.name.clone()) {
        return Err(CliError::Runtime(format!(
            "bpc hlsl: recursive GPU struct `{}`",
            structure.name
        )));
    }
    for field in &structure.fields {
        emit_named_fields(program, &field.ty, out, emitted, visiting)?;
    }
    visiting.remove(&structure.name);
    let layout = program
        .layouts
        .struct_layout(structure.def)
        .ok_or_else(|| {
            CliError::Runtime(format!(
                "bpc hlsl: struct `{}` has no layout",
                structure.name
            ))
        })?;
    render_struct(out, program, structure, layout)?;
    emitted.insert(structure.name.clone());
    Ok(())
}

fn emit_named_fields(
    program: &HirProgram,
    ty: &Ty,
    out: &mut String,
    emitted: &mut BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> Result<(), CliError> {
    match ty {
        Ty::Named(def) => {
            let name = program
                .structs
                .iter()
                .find(|item| item.def == *def)
                .map(|item| item.name.clone())
                .ok_or_else(|| {
                    CliError::Runtime(
                        "bpc hlsl: GPU struct field references an unknown type".to_owned(),
                    )
                })?;
            let nested = find_struct(program, &name)?;
            emit_struct(program, nested, out, emitted, visiting)
        }
        Ty::Array {
            length: Some(_),
            element,
        } => emit_named_fields(program, element, out, emitted, visiting),
        _ => Ok(()),
    }
}

fn render_struct(
    out: &mut String,
    program: &HirProgram,
    structure: &HirStruct,
    layout: &StructLayout,
) -> Result<(), CliError> {
    let _ = writeln!(out, "struct {} {{", structure.name);
    for (field, field_layout) in structure.fields.iter().zip(&layout.fields) {
        let declaration = declarator(&field.ty, &field.name, program)?;
        let _ = writeln!(
            out,
            "    {declaration}; // offset {}, size {}",
            field_layout.offset, field_layout.size
        );
    }
    let _ = writeln!(out, "}}; // size {}, align {}", layout.size, layout.align);
    out.push('\n');
    Ok(())
}

fn declarator(ty: &Ty, name: &str, program: &HirProgram) -> Result<String, CliError> {
    match ty {
        Ty::Array {
            length: Some(count),
            element,
        } => declarator(element, &format!("{name}[{count}]"), program),
        Ty::Array { length: None, .. } => Err(CliError::Runtime(
            "bpc hlsl: slices are not supported in GPU structs".to_owned(),
        )),
        other => Ok(format!("{} {name}", hlsl_type(other, program)?)),
    }
}

fn hlsl_type(ty: &Ty, program: &HirProgram) -> Result<String, CliError> {
    match ty {
        Ty::Int(kind) => int_type(*kind),
        Ty::F32 => Ok("float".to_owned()),
        Ty::F64 => Ok("double".to_owned()),
        Ty::Bool => Ok("bool".to_owned()),
        Ty::Named(def) => program
            .structs
            .iter()
            .find(|item| item.def == *def)
            .map(|item| item.name.clone())
            .ok_or_else(|| {
                CliError::Runtime(
                    "bpc hlsl: GPU struct field references an unknown type".to_owned(),
                )
            }),
        other => Err(CliError::Runtime(format!(
            "bpc hlsl: unsupported GPU field type `{other:?}`"
        ))),
    }
}

fn int_type(kind: IntKind) -> Result<String, CliError> {
    let name = match kind {
        IntKind::I8 | IntKind::I16 | IntKind::I32 => "int",
        IntKind::U8 | IntKind::U16 | IntKind::U32 => "uint",
        IntKind::I64 => "int64_t",
        IntKind::U64 => "uint64_t",
        IntKind::BeU16 | IntKind::BeU32 | IntKind::BeU64 => {
            return Err(CliError::Runtime(
                "bpc hlsl: big-endian fields are not supported in GPU structs".to_owned(),
            ));
        }
    };
    Ok(name.to_owned())
}
