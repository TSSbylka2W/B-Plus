use crate::neuro_agent_ir::{CollectionLoop, IrExpr, IrLoop, IrStmt};
use crate::neuro_agent_ir_codegen::Renderer;
use crate::verify_pool_types::CodeLanguage;

fn array_bound(renderer: &Renderer, bound: Option<&str>, param: &str) -> String {
    if let Some(value) = bound.filter(|item| !item.trim().is_empty()) {
        if renderer.language == CodeLanguage::Rust && value.trim().starts_with("len(") {
            return format!("{param}.len()");
        }
        return value.trim().to_owned();
    }
    match renderer.language {
        CodeLanguage::Rust => format!("{param}.len()"),
        CodeLanguage::BPlus => format!("len({param})"),
    }
}

fn item_expr(renderer: &Renderer, base: String, extra: &[IrExpr]) -> String {
    let mut parts = vec![base];
    for item in extra {
        parts.push(renderer.expr(item, true));
    }
    parts.join(" + ")
}

pub fn render_loop(loop_node: &IrLoop, renderer: &Renderer, indent: usize, out: &mut Vec<String>) {
    let pad = "    ".repeat(indent);
    let semi = if renderer.language == CodeLanguage::Rust {
        ";"
    } else {
        ""
    };
    match loop_node {
        IrLoop::Range {
            var,
            from,
            to,
            acc,
            ty,
            item,
        } => {
            let init_ty = if ty.trim().is_empty() {
                renderer.ty.clone()
            } else {
                ty.clone()
            };
            let init_prefix = match renderer.language {
                CodeLanguage::BPlus => format!("{pad}var {acc}: {init_ty} = 0"),
                CodeLanguage::Rust => format!("{pad}let mut {acc}: {init_ty} = 0;"),
            };
            out.push(init_prefix);
            out.push(format!(
                "{pad}for {var} in {}..{} {{",
                renderer.expr(from, true),
                renderer.expr(to, true)
            ));
            let body = item_expr(renderer, renderer.expr(item, true), &[]);
            out.push(format!("{pad}    {acc} += {body}{semi}"));
            out.push(format!("{pad}}}"));
        }
        IrLoop::Array {
            index,
            param,
            acc,
            ty,
            extra,
            bound,
        } => {
            let init_ty = if ty.trim().is_empty() {
                renderer.ty.clone()
            } else {
                ty.clone()
            };
            let init_prefix = match renderer.language {
                CodeLanguage::BPlus => format!("{pad}var {acc}: {init_ty} = 0"),
                CodeLanguage::Rust => format!("{pad}let mut {acc}: {init_ty} = 0;"),
            };
            out.push(init_prefix);
            let bound_text = array_bound(renderer, bound.as_deref(), param);
            out.push(format!("{pad}for {index} in 0..{bound_text} {{"));
            let base = match renderer.language {
                CodeLanguage::Rust => format!("({param}[{index}] as {init_ty})"),
                CodeLanguage::BPlus => format!("{param}[{index}]"),
            };
            let item = item_expr(renderer, base, extra);
            out.push(format!("{pad}    {acc} += {item}{semi}"));
            out.push(format!("{pad}}}"));
        }
        IrLoop::Fold(spec) => render_collection(spec, false, renderer, indent, out),
        IrLoop::Scan(spec) => render_collection(spec, true, renderer, indent, out),
    }
}

fn length_expr(source: &str, string_source: bool, language: CodeLanguage) -> String {
    match language {
        CodeLanguage::Rust => format!("({source}).len()"),
        CodeLanguage::BPlus if string_source => format!("strlen({source})"),
        CodeLanguage::BPlus => format!("len({source})"),
    }
}

fn index_decl(index: &str, language: CodeLanguage, pad: &str) -> String {
    match language {
        CodeLanguage::Rust => format!("{pad}let mut {index}: usize = 0;"),
        CodeLanguage::BPlus => format!("{pad}var {index}: i64 = 0"),
    }
}

fn index_step(index: &str, language: CodeLanguage, pad: &str) -> String {
    match language {
        CodeLanguage::Rust => format!("{pad}    {index} += 1;"),
        CodeLanguage::BPlus => format!("{pad}    {index} = {index} + 1"),
    }
}

fn item_access(
    source: &str,
    index: &str,
    ty: &str,
    string_source: bool,
    language: CodeLanguage,
) -> String {
    match language {
        CodeLanguage::Rust if string_source => {
            format!("({source}).as_bytes()[{index}] as {ty}")
        }
        CodeLanguage::Rust => format!("{source}[{index}] as {ty}"),
        CodeLanguage::BPlus if string_source => format!("mem_read_u8({source} as i64, {index})"),
        CodeLanguage::BPlus => format!("{source}[{index}]"),
    }
}

pub fn render_collection(
    spec: &CollectionLoop,
    scan: bool,
    renderer: &Renderer,
    indent: usize,
    out: &mut Vec<String>,
) {
    let pad = "    ".repeat(indent);
    let ty = if spec.ty.trim().is_empty() {
        renderer.ty.clone()
    } else {
        spec.ty.clone()
    };
    let init = renderer.expr(&spec.init, true);
    let decl = match renderer.language {
        CodeLanguage::Rust => format!("{pad}let mut {}: {ty} = {init};", spec.acc),
        CodeLanguage::BPlus => format!("{pad}var {}: {ty} = {init}", spec.acc),
    };
    out.push(decl);
    let bound = length_expr(&spec.source, spec.string_source, renderer.language);
    let rust = renderer.language == CodeLanguage::Rust;
    if rust {
        out.push(index_decl(&spec.index, renderer.language, &pad));
        out.push(format!("{pad}while {} < {bound} {{", spec.index));
    } else {
        out.push(format!("{pad}for {} in 0..{bound} {{", spec.index));
    }
    let item = item_access(
        &spec.source,
        &spec.index,
        &ty,
        spec.string_source,
        renderer.language,
    );
    let semi = if renderer.language == CodeLanguage::Rust {
        ";"
    } else {
        ""
    };
    out.push(format!("{pad}    let {}: {ty} = {item}{semi}", spec.item));
    let body = renderer.expr(&spec.body, true);
    let update = format!("{} = {} {} {body}", spec.acc, spec.acc, spec.op);
    if let Some(filter) = &spec.filter {
        let cond = renderer.expr(filter, true);
        out.push(format!("{pad}    if {cond} {{"));
        out.push(format!("{pad}        {update}{semi}"));
        out.push(format!("{pad}    }}"));
    } else {
        out.push(format!("{pad}    {update}{semi}"));
    }
    if scan && let Some(target) = &spec.target {
        out.push(format!(
            "{pad}    {target}[{}] = {}{semi}",
            spec.index, spec.acc
        ));
    }
    if rust {
        out.push(index_step(&spec.index, renderer.language, &pad));
    }
    out.push(format!("{pad}}}"));
}

pub fn render_while_len(
    index: &str,
    source: &str,
    string_source: bool,
    body: &[IrStmt],
    renderer: &Renderer,
    indent: usize,
    out: &mut Vec<String>,
) {
    let pad = "    ".repeat(indent);
    let bound = length_expr(source, string_source, renderer.language);
    let rust = renderer.language == CodeLanguage::Rust;
    if rust {
        out.push(index_decl(index, renderer.language, &pad));
        out.push(format!("{pad}while {index} < {bound} {{"));
    } else {
        out.push(format!("{pad}for {index} in 0..{bound} {{"));
    }
    renderer.render_body(body, indent.saturating_add(1), out);
    if rust {
        out.push(index_step(index, renderer.language, &pad));
    }
    out.push(format!("{pad}}}"));
}

pub fn collection_exprs(spec: &CollectionLoop) -> Vec<&IrExpr> {
    let mut out = vec![&spec.init, &spec.body];
    if let Some(filter) = &spec.filter {
        out.push(filter);
    }
    out
}

#[cfg(test)]
#[path = "neuro_agent_ir_collection_tests.rs"]
mod tests;
