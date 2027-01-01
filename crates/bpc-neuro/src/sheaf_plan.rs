use crate::project_dag::{FunctionNode, ProjectDag};
use std::collections::BTreeMap;
const IGNORED_CALLS: [&str; 16] = [
    "Box",
    "Err",
    "None",
    "Ok",
    "Option",
    "Result",
    "Some",
    "String",
    "Vec",
    "assert",
    "assert_eq",
    "if",
    "len",
    "loop",
    "match",
    "while",
];
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CallRequirement {
    pub function: String,
    pub callee: String,
    pub arity: usize,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SheafSection {
    pub module: String,
    pub exports: Vec<FunctionNode>,
    pub requirements: Vec<CallRequirement>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GlueEdge {
    pub module: String,
    pub provider: String,
    pub symbol: String,
    pub arity: usize,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SheafPlan {
    pub sections: Vec<SheafSection>,
    pub edges: Vec<GlueEdge>,
    pub errors: Vec<String>,
}
fn signature_of(function: &FunctionNode) -> String {
    let params = function
        .params
        .iter()
        .map(|(_, ty)| ty.trim())
        .collect::<Vec<_>>()
        .join(",");
    format!("({params})->{}", function.return_type.trim())
}
fn parse_call_args(text: &str, open: usize) -> Option<Vec<String>> {
    let mut depth = 0_i32;
    let mut parts = Vec::new();
    let mut start = open.saturating_add(1);
    for (offset, ch) in text.get(open..)?.char_indices() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let inside = text.get(start..open + offset).unwrap_or("");
                    if !inside.trim().is_empty() {
                        parts.extend(
                            inside
                                .split(',')
                                .map(|item| item.trim().to_owned())
                                .filter(|item| !item.is_empty()),
                        );
                    }
                    return Some(parts);
                }
            }
            ',' if depth == 1 => {
                if let Some(part) = text.get(start..open + offset) {
                    let trimmed = part.trim();
                    if !trimmed.is_empty() {
                        parts.push(trimmed.to_owned());
                    }
                }
                start = open + offset + 1;
            }
            _ => {}
        }
    }
    None
}
fn call_requirements(function: &FunctionNode) -> Vec<CallRequirement> {
    let text = &function.responsibility;
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let ch = char::from(bytes[index]);
        if !(ch.is_ascii_alphabetic() || ch == '_') {
            index = index.saturating_add(1);
            continue;
        }
        if index > 0 && (char::from(bytes[index - 1]).is_alphanumeric() || bytes[index - 1] == b'_')
        {
            index = index.saturating_add(1);
            continue;
        }
        let mut end = index;
        while end < bytes.len() && (char::from(bytes[end]).is_alphanumeric() || bytes[end] == b'_')
        {
            end = end.saturating_add(1);
        }
        let name = text.get(index..end).unwrap_or("");
        let mut cursor = end;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor = cursor.saturating_add(1);
        }
        if bytes.get(cursor) == Some(&b'(') {
            if !IGNORED_CALLS.contains(&name)
                && let Some(args) = parse_call_args(text, cursor)
                && !out.iter().any(|item: &CallRequirement| item.callee == name)
            {
                out.push(CallRequirement {
                    function: function.name.clone(),
                    callee: name.to_owned(),
                    arity: args.len(),
                });
            }
            if let Some(close) = parse_close(text, cursor) {
                index = close.saturating_add(1);
                continue;
            }
        }
        index = end;
    }
    out
}
fn parse_close(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0_i32;
    for (offset, ch) in text.get(open..)?.char_indices() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}
fn dependency_closure<'a>(dag: &'a ProjectDag, module: &str, out: &mut Vec<&'a str>) {
    let Some(node) = dag.modules.iter().find(|item| item.name == module) else {
        return;
    };
    for dep in &node.dependencies {
        if !out.contains(&dep.as_str()) {
            out.push(dep.as_str());
            dependency_closure(dag, dep, out);
        }
    }
}
fn check_overlaps(
    dag: &ProjectDag,
    exports: &BTreeMap<String, Vec<(String, String)>>,
    errors: &mut Vec<String>,
) {
    for node in &dag.modules {
        let mut order = Vec::new();
        dependency_closure(dag, &node.name, &mut order);
        let mut visible: BTreeMap<String, (String, String)> = BTreeMap::new();
        for module_name in &order {
            let Some(export_list) = exports.get(*module_name) else {
                continue;
            };
            for (name, signature) in export_list {
                if let Some((existing_module, existing_sig)) = visible.get(name)
                    && existing_sig != signature
                {
                    errors.push(format!(
                        "overlap conflict for {name} between {existing_module} and {module_name}"
                    ));
                } else {
                    visible.insert(name.clone(), (module_name.to_string(), signature.clone()));
                }
            }
        }
    }
}
fn check_requirements(
    dag: &ProjectDag,
    exports: &BTreeMap<String, Vec<(String, String)>>,
    functions: &BTreeMap<String, BTreeMap<String, FunctionNode>>,
    sections: &mut [SheafSection],
    edges: &mut Vec<GlueEdge>,
    errors: &mut Vec<String>,
) {
    for section in sections.iter_mut() {
        let mut closure = Vec::new();
        dependency_closure(dag, &section.module, &mut closure);
        for requirement in &section.requirements {
            let local = functions
                .get(&section.module)
                .is_some_and(|map| map.contains_key(&requirement.callee));
            if local {
                continue;
            }
            let Some(providers) = exports.get(&requirement.callee) else {
                continue;
            };
            let reachable: Vec<(&String, &String)> = providers
                .iter()
                .filter(|(provider, _)| closure.contains(&provider.as_str()))
                .map(|(provider, sig)| (provider, sig))
                .collect();
            if reachable.is_empty() {
                errors.push(format!(
                    "module {} function {} calls {} without dependency overlap",
                    section.module, requirement.function, requirement.callee
                ));
                continue;
            }
            let Some((provider, _)) = reachable.first() else {
                continue;
            };
            let Some(target) = functions
                .get(*provider)
                .and_then(|map| map.get(&requirement.callee))
            else {
                continue;
            };
            if target.params.len() != requirement.arity {
                errors.push(format!(
                    "module {} function {} calls {} with {} args but {} expects {}",
                    section.module,
                    requirement.function,
                    requirement.callee,
                    requirement.arity,
                    provider,
                    target.params.len()
                ));
                continue;
            }
            edges.push(GlueEdge {
                module: section.module.clone(),
                provider: (*provider).clone(),
                symbol: requirement.callee.clone(),
                arity: requirement.arity,
            });
        }
    }
}
pub fn analyze(dag: &ProjectDag) -> SheafPlan {
    let mut plan = SheafPlan::default();
    let mut exports: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut functions: BTreeMap<String, BTreeMap<String, FunctionNode>> = BTreeMap::new();
    for node in &dag.modules {
        let mut module_functions = BTreeMap::new();
        for function in &node.functions {
            exports
                .entry(function.name.clone())
                .or_default()
                .push((node.name.clone(), signature_of(function)));
            module_functions.insert(function.name.clone(), function.clone());
        }
        functions.insert(node.name.clone(), module_functions);
        let requirements: Vec<CallRequirement> =
            node.functions.iter().flat_map(call_requirements).collect();
        plan.sections.push(SheafSection {
            module: node.name.clone(),
            exports: node.functions.clone(),
            requirements,
        });
    }
    check_overlaps(dag, &exports, &mut plan.errors);
    let mut edges = Vec::new();
    check_requirements(
        dag,
        &exports,
        &functions,
        &mut plan.sections,
        &mut edges,
        &mut plan.errors,
    );
    plan.edges = edges;
    plan
}
impl SheafPlan {
    pub fn consistent(&self) -> bool {
        self.errors.is_empty()
    }
    pub fn summary(&self) -> String {
        format!(
            "sections={} edges={} errors={}",
            self.sections.len(),
            self.edges.len(),
            self.errors.len()
        )
    }
}
#[cfg(test)]
#[path = "sheaf_plan_tests.rs"]
mod tests;
