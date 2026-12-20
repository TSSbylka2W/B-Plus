use crate::graph_pipeline::{PipelineInfo, collect_pipelines};
use crate::graph_plan;
use crate::graph_svg::escape;
use crate::graph_svg_pipe::pipeline_svg;
use crate::graph_svg_plan::plan_svg;
use bpc_parser::ast::Program;
use bpc_strict::{PlanGraph, build_plan_graph};
use std::fmt::Write;

const STYLE: &str = "\
:root { color-scheme: light; --ink:#0f172a; --muted:#64748b; --line:#cbd5e1; --bg:#f8fafc; --card:#ffffff; --accent:#2563eb; --ok:#15803d; --warn:#b91c1c; }
* { box-sizing: border-box; }
body { margin: 0; padding: 32px; font-family: 'Segoe UI', system-ui, sans-serif; color: var(--ink); background: var(--bg); }
header { margin-bottom: 24px; }
h1 { margin: 0 0 4px; font-size: 26px; }
h2 { margin: 0 0 10px; font-size: 19px; }
section { background: var(--card); border: 1px solid var(--line); border-radius: 14px; padding: 22px; margin-bottom: 22px; }
.source, .meta, .empty { color: var(--muted); margin: 4px 0 12px; font-size: 13px; }
.canvas { overflow-x: auto; border: 1px solid var(--line); border-radius: 10px; background: #fff; padding: 8px; }
svg.diagram { display: block; max-width: 100%; height: auto; font-family: inherit; }
svg .edge { stroke: #475569; stroke-width: 1.6; fill: none; }
svg .elabel { font-size: 11px; fill: #334155; paint-order: stroke; stroke: #fff; stroke-width: 4px; stroke-linejoin: round; }
svg .node rect { fill: #eff6ff; stroke: var(--accent); stroke-width: 1.6; }
svg .node.initial rect { fill: #dbeafe; stroke-width: 2.4; }
svg .node.final rect { fill: #dcfce7; stroke: var(--ok); }
svg .node.missing rect { fill: #fee2e2; stroke: var(--warn); stroke-dasharray: 5 4; }
svg .node.pass rect { fill: #eef2ff; stroke: #4f46e5; }
svg .node.output rect { fill: #fff7ed; stroke: #c2410c; }
svg .node.resource rect { fill: #ecfeff; stroke: #0e7490; }
svg .name { font-size: 13px; font-weight: 600; fill: var(--ink); }
svg .tag { font-size: 10px; font-weight: 400; fill: var(--muted); }
table { width: 100%; border-collapse: collapse; margin-top: 14px; font-size: 13px; }
th, td { text-align: left; padding: 7px 9px; border-bottom: 1px solid #e2e8f0; vertical-align: top; }
th { color: var(--muted); font-weight: 600; }
code { background: #f1f5f9; padding: 1px 5px; border-radius: 4px; font-size: 12px; }
.parallel { margin-top: 12px; font-size: 13px; }
details.source-box { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 12px 16px; }
details.source-box pre { margin: 10px 0 0; font-size: 12px; overflow-x: auto; white-space: pre; }
";

pub fn html(program: &Program, title: &str) -> String {
    let plan = build_plan_graph(program);
    let pipelines = collect_pipelines(program);
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = writeln!(out, "<title>B-Plus graph: {}</title>", escape(title));
    out.push_str("<style>\n");
    out.push_str(STYLE);
    out.push_str("</style>\n</head>\n<body>\n<header><h1>B-Plus architecture graph</h1>");
    let _ = writeln!(out, "<p class=\"source\">{}</p></header>", escape(title));
    if let Some(plan) = &plan {
        out.push_str(&plan_section(plan));
    }
    for pipeline in &pipelines {
        out.push_str(&pipeline_section(pipeline));
    }
    if plan.is_none() && pipelines.is_empty() {
        out.push_str("<p class=\"empty\">No PLAN states or pipeline stages in this program.</p>\n");
    }
    out.push_str("<details class=\"source-box\"><summary>Mermaid source</summary><pre>");
    out.push_str(&escape(&graph_plan::mermaid(program)));
    out.push_str("</pre></details>\n</body>\n</html>\n");
    out
}

fn plan_section(plan: &PlanGraph) -> String {
    let mut out = String::new();
    out.push_str("<section><h2>PLAN state machine</h2>\n");
    if plan.fires.is_empty() {
        out.push_str("<p class=\"meta\">No static <code>fire</code> sequence.</p>\n");
    } else {
        let _ = writeln!(
            out,
            "<p class=\"meta\">Fire order: {}</p>",
            plan.fires
                .iter()
                .map(|fire| format!("<code>{}</code>", escape(&fire.event)))
                .collect::<Vec<_>>()
                .join(" → ")
        );
    }
    let _ = writeln!(
        out,
        "<div class=\"canvas\">{}</div>",
        plan_svg(plan, "arrow-plan")
    );
    out.push_str("<table><thead><tr><th>State</th><th>Role</th><th>Outgoing transitions</th></tr></thead><tbody>\n");
    for (index, state) in plan.states.iter().enumerate() {
        let role = match (index == 0, state.final_state, state.reachable) {
            (_, _, false) => "unreachable",
            (true, true, true) => "initial, final",
            (true, false, true) => "initial",
            (false, true, true) => "final",
            (false, false, true) => "",
        };
        let outgoing = state
            .transitions
            .iter()
            .filter_map(|transition| {
                let target = plan.states.get(transition.target)?;
                let guard = if transition.guarded { " [guard]" } else { "" };
                Some(format!(
                    "<code>{}{guard}</code> → <code>{}</code>",
                    escape(&transition.event),
                    escape(&target.name)
                ))
            })
            .collect::<Vec<_>>();
        let outgoing = if outgoing.is_empty() {
            "—".to_owned()
        } else {
            outgoing.join("; ")
        };
        let _ = writeln!(
            out,
            "<tr><td><code>{}</code></td><td>{role}</td><td>{outgoing}</td></tr>",
            escape(&state.name)
        );
    }
    out.push_str("</tbody></table></section>\n");
    out
}

fn pipeline_section(pipeline: &PipelineInfo) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<section><h2>Pipeline <code>{}</code></h2>",
        escape(&pipeline.name)
    );
    let resources = pipeline
        .resources
        .iter()
        .map(|resource| {
            let kind = resource.kind.as_deref().unwrap_or("resource");
            format!("<code>{}</code> ({})", escape(&resource.name), escape(kind))
        })
        .collect::<Vec<_>>();
    let _ = writeln!(
        out,
        "<p class=\"meta\">Resources: {}</p>",
        resources.join(", ")
    );
    let _ = writeln!(
        out,
        "<div class=\"canvas\">{}</div>",
        pipeline_svg(pipeline, "arrow-pipe")
    );
    out.push_str("<table><thead><tr><th>Pass</th><th>Shader</th><th>Dispatch</th><th>Reads</th><th>Writes</th></tr></thead><tbody>\n");
    for pass in &pipeline.passes {
        let reads = join_names(&pass.reads);
        let writes = join_names(&pass.writes);
        let shader = pass
            .shader
            .as_deref()
            .map_or_else(|| "-".to_owned(), escape);
        let dispatch = pass
            .dispatch
            .as_deref()
            .map_or_else(|| "-".to_owned(), escape);
        let _ = writeln!(
            out,
            "<tr><td><code>{}</code></td><td>{shader}</td><td>{dispatch}</td><td>{reads}</td><td>{writes}</td></tr>",
            escape(&pass.name)
        );
    }
    out.push_str("</tbody></table>\n");
    let pairs = pipeline.parallel_passes();
    if pairs.is_empty() {
        out.push_str("<p class=\"parallel\">No independent pass pairs detected (passes need a shared read and disjoint, hazard-free writes).</p>\n");
    } else {
        let rendered = pairs
            .iter()
            .filter_map(|&(left, right)| {
                let first = pipeline.passes.get(left)?;
                let second = pipeline.passes.get(right)?;
                Some(format!(
                    "<code>{}</code> ‖ <code>{}</code>",
                    escape(&first.name),
                    escape(&second.name)
                ))
            })
            .collect::<Vec<_>>();
        let _ = writeln!(
            out,
            "<p class=\"parallel\">Independent passes (eligible for parallel execution): {}</p>",
            rendered.join(", ")
        );
    }
    out.push_str("</section>\n");
    out
}

fn join_names(names: &[String]) -> String {
    if names.is_empty() {
        return "—".to_owned();
    }
    names
        .iter()
        .map(|name| format!("<code>{}</code>", escape(name)))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::html;
    use bpc_parser::parse_program;

    #[test]
    fn renders_self_contained_page_with_svg_tables_and_mermaid() {
        let source = concat!(
            "state Idle { on start -> Running }\n",
            "final state Running { on stop -> Idle }\n",
            "pipeline Frame {\n",
            "  resource src { type = input }\n",
            "  resource left_out { type = output }\n",
            "  resource right_out { type = output }\n",
            "  pass left { read = src\n write = left_out }\n",
            "  pass right { read = src\n write = right_out }\n",
            "}\n"
        );
        let program = match parse_program(source, "test.bplus") {
            Ok(program) => program,
            Err(error) => panic!("parse failed: {error:?}"),
        };
        let page = html(&program, "test.bplus");
        assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
        assert!(page.contains("<svg class=\"diagram\""), "{page}");
        assert!(page.contains("arrow-plan"), "{page}");
        assert!(page.contains("arrow-pipe"), "{page}");
        assert!(page.contains("Idle --&gt; Running: start"), "{page}");
        assert!(page.contains("stateDiagram-v2"), "{page}");
        assert!(
            page.contains("<code>left</code> ‖ <code>right</code>"),
            "{page}"
        );
        assert!(
            !page.contains("http://") && !page.contains("https://"),
            "{page}"
        );
    }
}
