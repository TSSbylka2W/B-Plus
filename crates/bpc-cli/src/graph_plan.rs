use crate::graph_pipeline::{PipelineInfo, collect_pipelines};
use bpc_parser::ast::Program;
use bpc_strict::{PlanGraph, build_plan_graph};
use std::fmt::Write;

pub fn mermaid(program: &Program) -> String {
    let plan = build_plan_graph(program);
    let pipelines = collect_pipelines(program);
    if plan.is_none() && pipelines.is_empty() {
        return "flowchart TD\n    empty[\"no PLAN states or pipeline stages\"]\n".to_owned();
    }
    let mut out = String::new();
    if let Some(plan) = &plan {
        plan_mermaid(plan, &mut out);
    }
    for pipeline in &pipelines {
        if !out.is_empty() {
            out.push('\n');
        }
        pipeline_mermaid(pipeline, &mut out);
    }
    out
}

fn plan_mermaid(plan: &PlanGraph, out: &mut String) {
    out.push_str("stateDiagram-v2\n");
    let Some(initial) = plan.initial() else {
        return;
    };
    let _ = writeln!(out, "    [*] --> {}", initial.name);
    for (index, state) in plan.states.iter().enumerate() {
        if index > 0 && !state.reachable {
            let _ = writeln!(
                out,
                "    state \"{} (unreachable)\" as {}",
                state.name, state.name
            );
        }
    }
    for state in &plan.states {
        for transition in &state.transitions {
            let target = plan
                .states
                .get(transition.target)
                .map_or("???", |target| target.name.as_str());
            let guard = if transition.guarded { " [guard]" } else { "" };
            let _ = writeln!(
                out,
                "    {} --> {}: {}{}",
                state.name, target, transition.event, guard
            );
        }
    }
    for state in &plan.states {
        if state.final_state {
            let _ = writeln!(
                out,
                "    note right of {}\n        final\n    end note",
                state.name
            );
        }
    }
}

fn pipeline_mermaid(pipeline: &PipelineInfo, out: &mut String) {
    let _ = writeln!(out, "flowchart LR");
    let _ = writeln!(
        out,
        "    subgraph pipe_{}[\"pipeline {}\"]",
        pipeline.name, pipeline.name
    );
    let _ = writeln!(out, "        direction LR");
    for resource in &pipeline.resources {
        let mut details = Vec::new();
        if let Some(kind) = &resource.kind {
            details.push(kind.clone());
        }
        if let Some(format) = &resource.format {
            details.push(format.clone());
        }
        let label = if details.is_empty() {
            resource.name.clone()
        } else {
            format!("{} ({})", resource.name, details.join(", "))
        };
        let _ = writeln!(
            out,
            "        res_{}[\"{}\"]",
            resource.name,
            sanitize(&label)
        );
    }
    for pass in &pipeline.passes {
        let label = pass.shader.as_ref().map_or_else(
            || pass.name.clone(),
            |shader| format!("{} / {}", pass.name, shader),
        );
        let _ = writeln!(out, "        pass_{}[\"{}\"]", pass.name, sanitize(&label));
    }
    for pass in &pipeline.passes {
        for read in &pass.reads {
            if pipeline.resource(read).is_some() {
                let _ = writeln!(out, "        res_{read} -->|read| pass_{}", pass.name);
            }
        }
        for written in &pass.writes {
            if pipeline.resource(written).is_some() {
                let _ = writeln!(out, "        pass_{} -->|write| res_{written}", pass.name);
            }
        }
    }
    let _ = writeln!(out, "    end");
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '"' => '\'',
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::mermaid;
    use bpc_parser::parse_program;

    fn render(source: &str) -> String {
        match parse_program(source, "test.bplus") {
            Ok(program) => mermaid(&program),
            Err(error) => panic!("parse failed: {error:?}"),
        }
    }

    #[test]
    fn renders_plan_states_and_transitions() {
        let text = render(
            "state Idle { on start -> Running } \
             state Running { on tick [count < 3] -> Self on stop -> Idle } \
             final state Done { }",
        );
        assert!(text.starts_with("stateDiagram-v2\n"), "{text}");
        assert!(text.contains("[*] --> Idle"), "{text}");
        assert!(text.contains("Idle --> Running: start"), "{text}");
        assert!(text.contains("Running --> Running: tick [guard]"), "{text}");
        assert!(text.contains("note right of Done"), "{text}");
        assert!(text.contains("\"Done (unreachable)\" as Done"), "{text}");
    }

    #[test]
    fn renders_pipeline_resources_and_passes() {
        let text = render(concat!(
            "pipeline Frame {\n",
            "  resource src { type = input\n format = \"rgba8\" }\n",
            "  resource dst { type = output }\n",
            "  pass copy { shader = \"copy.hlsl\"\n read = src\n write = dst }\n",
            "}\n"
        ));
        assert!(text.contains("flowchart LR"), "{text}");
        assert!(
            text.contains("subgraph pipe_Frame[\"pipeline Frame\"]"),
            "{text}"
        );
        assert!(text.contains("res_src[\"src (input, rgba8)\"]"), "{text}");
        assert!(text.contains("pass_copy[\"copy / copy.hlsl\"]"), "{text}");
        assert!(text.contains("res_src -->|read| pass_copy"), "{text}");
        assert!(text.contains("pass_copy -->|write| res_dst"), "{text}");
    }

    #[test]
    fn handles_sources_without_diagrams() {
        let text = render("fn main() { print_i64(1) }");
        assert!(text.contains("no PLAN states or pipeline stages"), "{text}");
    }
}
