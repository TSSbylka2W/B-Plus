use bpc_parser::ast::{
    AssignOp, Expr, ExprKind, ItemKind, Literal, PipelinePass, PipelineResource, Program, Stmt,
    StmtKind,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResourceInfo {
    pub name: String,
    pub kind: Option<String>,
    pub format: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PassInfo {
    pub name: String,
    pub reads: Vec<String>,
    pub writes: Vec<String>,
    pub shader: Option<String>,
    pub dispatch: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PipelineInfo {
    pub name: String,
    pub resources: Vec<ResourceInfo>,
    pub passes: Vec<PassInfo>,
}

impl PipelineInfo {
    pub fn resource(&self, name: &str) -> Option<&ResourceInfo> {
        self.resources.iter().find(|resource| resource.name == name)
    }

    pub fn parallel_passes(&self) -> Vec<(usize, usize)> {
        let mut pairs = Vec::new();
        for (left, first) in self.passes.iter().enumerate() {
            for (right, second) in self.passes.iter().enumerate().skip(left + 1) {
                if passes_are_parallel(first, second) {
                    pairs.push((left, right));
                }
            }
        }
        pairs
    }
}

pub fn collect_pipelines(program: &Program) -> Vec<PipelineInfo> {
    let mut pipelines = Vec::new();
    for item in program.items() {
        let ItemKind::Pipeline(pipeline) = &item.kind else {
            continue;
        };
        let resources = pipeline
            .resources
            .iter()
            .map(resource_info)
            .collect::<Vec<_>>();
        let passes = pipeline.passes.iter().map(pass_info).collect::<Vec<_>>();
        pipelines.push(PipelineInfo {
            name: pipeline.name.clone(),
            resources,
            passes,
        });
    }
    pipelines
}

fn resource_info(resource: &PipelineResource) -> ResourceInfo {
    ResourceInfo {
        name: resource.name.clone(),
        kind: property_text(&resource.statements, "type"),
        format: property_text(&resource.statements, "format"),
    }
}

fn pass_info(pass: &PipelinePass) -> PassInfo {
    PassInfo {
        name: pass.name.clone(),
        reads: property_names(&pass.statements, "read"),
        writes: property_names(&pass.statements, "write"),
        shader: property_text(&pass.statements, "shader"),
        dispatch: property(&pass.statements, "dispatch").and_then(call_text),
    }
}

fn passes_are_parallel(first: &PassInfo, second: &PassInfo) -> bool {
    let shares_read = first.reads.iter().any(|name| second.reads.contains(name));
    if !shares_read {
        return false;
    }
    let writes_disjoint = !first.writes.iter().any(|name| second.writes.contains(name));
    let no_hazard = !first.writes.iter().any(|name| second.reads.contains(name))
        && !second.writes.iter().any(|name| first.reads.contains(name));
    writes_disjoint && no_hazard
}

fn property<'a>(statements: &'a [Stmt], name: &str) -> Option<&'a Expr> {
    statements.iter().find_map(|statement| {
        let StmtKind::Expr(expr) = &statement.kind else {
            return None;
        };
        match &expr.kind {
            ExprKind::Assign {
                target,
                op: AssignOp::Assign,
                value,
            } => match &target.kind {
                ExprKind::Identifier(target_name) if target_name == name => Some(value.as_ref()),
                _ => None,
            },
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Identifier(callee_name) if callee_name == name => Some(expr),
                _ => None,
            },
            _ => None,
        }
    })
}

fn property_text(statements: &[Stmt], name: &str) -> Option<String> {
    property(statements, name).and_then(value_text)
}

fn property_names(statements: &[Stmt], name: &str) -> Vec<String> {
    let mut names = Vec::new();
    for statement in statements {
        let StmtKind::Expr(expr) = &statement.kind else {
            continue;
        };
        let ExprKind::Assign {
            target,
            op: AssignOp::Assign,
            value,
        } = &expr.kind
        else {
            continue;
        };
        if let ExprKind::Identifier(target_name) = &target.kind
            && target_name == name
            && let ExprKind::Identifier(value_name) = &value.kind
            && !names.contains(value_name)
        {
            names.push(value_name.clone());
        }
    }
    names
}

fn value_text(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.clone()),
        ExprKind::Literal(Literal::String(text)) => {
            let trimmed = text
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or(text);
            Some(trimmed.to_owned())
        }
        ExprKind::Literal(Literal::Int(text)) => Some(text.clone()),
        ExprKind::Paren(inner) => value_text(inner),
        _ => None,
    }
}

fn call_text(expr: &Expr) -> Option<String> {
    let ExprKind::Call { callee, args } = &expr.kind else {
        return None;
    };
    let ExprKind::Identifier(name) = &callee.kind else {
        return None;
    };
    let rendered = args.iter().filter_map(value_text).collect::<Vec<_>>();
    Some(format!("{name}({})", rendered.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::collect_pipelines;
    use bpc_parser::parse_program;

    fn source(text: &str) -> Vec<super::PipelineInfo> {
        match parse_program(text, "test.bplus") {
            Ok(program) => collect_pipelines(&program),
            Err(error) => panic!("parse failed: {error:?}"),
        }
    }

    #[test]
    fn reads_resources_and_passes() {
        let pipelines = source(concat!(
            "pipeline Frame {\n",
            "  resource input_frame {\n    type = input\n    format = \"rgba8\"\n  }\n",
            "  resource output_frame {\n    type = output\n    format = \"rgba8\"\n  }\n",
            "  pass copy {\n    shader = \"copy.hlsl\"\n    read = input_frame\n    write = output_frame\n    dispatch(8, 8, 1)\n  }\n",
            "}\n"
        ));
        assert_eq!(pipelines.len(), 1);
        let pipeline = &pipelines[0];
        assert_eq!(pipeline.name, "Frame");
        assert_eq!(pipeline.resources.len(), 2);
        assert_eq!(
            pipeline
                .resource("input_frame")
                .and_then(|r| r.kind.as_deref()),
            Some("input")
        );
        let pass = &pipeline.passes[0];
        assert_eq!(pass.reads, ["input_frame"]);
        assert_eq!(pass.writes, ["output_frame"]);
        assert_eq!(pass.shader.as_deref(), Some("copy.hlsl"));
        assert_eq!(pass.dispatch.as_deref(), Some("dispatch(8, 8, 1)"));
    }

    #[test]
    fn finds_independent_passes_with_shared_reads() {
        let pipelines = source(concat!(
            "pipeline P {\n",
            "  resource src { type = input }\n",
            "  resource a { type = output }\n",
            "  resource b { type = output }\n",
            "  pass left { read = src\n write = a }\n",
            "  pass right { read = src\n write = b }\n",
            "  pass merge { read = a\n write = b }\n",
            "}\n"
        ));
        let pairs = pipelines[0].parallel_passes();
        assert!(pairs.contains(&(0, 1)), "{pairs:?}");
        assert!(!pairs.contains(&(0, 2)), "{pairs:?}");
        assert!(!pairs.contains(&(1, 2)), "{pairs:?}");
    }
}
