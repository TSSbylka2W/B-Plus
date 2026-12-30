use crate::project_dag::{
    FunctionNode, MAX_FUNCTION_LINES, MAX_FUNCTIONS_PER_FILE, ModuleNode, ProjectDag,
};
use crate::verify_pool_types::CodeLanguage;

fn function(name: &str, responsibility: &str) -> FunctionNode {
    FunctionNode {
        name: name.to_owned(),
        responsibility: responsibility.to_owned(),
        budget_lines: MAX_FUNCTION_LINES,
    }
}

fn extension(language: CodeLanguage) -> &'static str {
    match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    }
}

fn make_module(
    name: &str,
    language: CodeLanguage,
    responsibility: &str,
    dependencies: &[String],
    functions: Vec<FunctionNode>,
) -> ModuleNode {
    ModuleNode {
        name: name.to_owned(),
        path: format!("src/{name}.{}", extension(language)),
        responsibility: responsibility.to_owned(),
        dependencies: dependencies.to_vec(),
        functions,
    }
}

fn first_ident(text: &str) -> Option<String> {
    let start = text
        .find(|ch: char| ch.is_ascii_alphabetic() || ch == '_')?;
    let rest = text.get(start..)?;
    let ident: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect();
    (!ident.is_empty()).then_some(ident)
}

fn sanitize_name(text: &str) -> String {
    let mut out = String::new();
    let mut last_us = true;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_us = false;
        } else if !last_us && !out.is_empty() {
            out.push('_');
            last_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "solution".to_owned()
    } else {
        out
    }
}

fn contains_phrase(lower: &str, phrases: &[&str]) -> Option<(usize, usize)> {
    phrases.iter().find_map(|phrase| {
        lower
            .find(phrase)
            .map(|start| (start, start.saturating_add(phrase.len())))
    })
}

fn parse_functions(text: &str) -> Vec<FunctionNode> {
    let mut out: Vec<FunctionNode> = Vec::new();
    for raw in text.split([',', ';']) {
        for piece in raw.split(" and ").flat_map(|item| item.split(" Рё ")) {
            let segment = piece.trim();
            let lower = segment.to_ascii_lowercase();
            if segment.is_empty()
                || lower.starts_with("depends")
                || lower.starts_with("Р·Р°РІРёСЃРёС‚")
                || lower.starts_with("with ")
                || lower.starts_with("СЃ ")
            {
                continue;
            }
            let cleaned = segment
                .strip_prefix("fn ")
                .unwrap_or(segment)
                .trim();
            let Some(name) = first_ident(cleaned) else {
                continue;
            };
            if name == "module" || name == "depends" || out.iter().any(|item| item.name == name) {
                continue;
            }
            let responsibility = cleaned
                .get(name.len()..)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .unwrap_or("implement behavior");
            out.push(function(&name, responsibility));
        }
    }
    out
}

fn split_module_clause(clause: &str) -> Option<(String, String)> {
    let lower = clause.to_ascii_lowercase();
    let (_, keyword_end) = contains_phrase(&lower, &["module ", "РјРѕРґСѓР»СЊ "])?;
    if clause.get(..keyword_end).is_some_and(|prefix| {
        let trimmed = prefix.trim();
        !(lower.starts_with("module "))
            && !(lower.starts_with("РјРѕРґСѓР»СЊ "))
            && !trimmed.to_ascii_lowercase().ends_with("module")
            && !trimmed.to_ascii_lowercase().ends_with("РјРѕРґСѓР»СЊ")
    }) {
        return None;
    }
    let rest = clause.get(keyword_end..)?.trim();
    let (name_text, body_text) = if let Some((left, right)) = rest.split_once(':') {
        (left, right)
    } else {
        let body_start = contains_phrase(&rest.to_ascii_lowercase(), &[" with ", " СЃ ", " functions ", " С„СѓРЅРєС†РёРё "])
            .map_or(rest.len(), |(start, _)| start);
        (rest.get(..body_start).unwrap_or(rest), rest.get(body_start..).unwrap_or(""))
    };
    let name = sanitize_name(&first_ident(name_text)?);
    let body = contains_phrase(&body_text.to_ascii_lowercase(), &[" with ", " СЃ ", " functions ", " С„СѓРЅРєС†РёРё "])
        .map_or(body_text, |(_, end)| body_text.get(end..).unwrap_or(body_text));
    Some((name, body.trim().to_owned()))
}

fn extract_dependencies(text: &str) -> (String, Vec<String>) {
    let lower = text.to_ascii_lowercase();
    let Some((start, end)) = contains_phrase(&lower, &["depends on", "Р·Р°РІРёСЃРёС‚ РѕС‚"]) else {
        return (text.to_owned(), Vec::new());
    };
    let functions = text.get(..start).unwrap_or("").trim().to_owned();
    let deps = text
        .get(end..)
        .unwrap_or("")
        .split([',', ';'])
        .flat_map(|item| item.split(" and "))
        .flat_map(|item| item.split(" Рё "))
        .filter_map(first_ident)
        .map(|name| sanitize_name(&name))
        .collect();
    (functions, deps)
}

fn parse_dependency_clause(clause: &str) -> Option<(String, Vec<String>)> {
    if contains_phrase(&clause.to_ascii_lowercase(), &["module ", "РјРѕРґСѓР»СЊ "]).is_some() {
        return None;
    }
    let lower = clause.to_ascii_lowercase();
    let (start, end) = contains_phrase(&lower, &["depends on", "Р·Р°РІРёСЃРёС‚ РѕС‚"])?;
    let owner = first_ident(clause.get(..start)?)?;
    let deps = clause
        .get(end..)?
        .split([',', ';'])
        .flat_map(|item| item.split(" and "))
        .flat_map(|item| item.split(" Рё "))
        .filter_map(first_ident)
        .map(|name| sanitize_name(&name))
        .collect();
    Some((sanitize_name(&owner), deps))
}

fn split_budget(modules: Vec<ModuleNode>, language: CodeLanguage) -> Vec<ModuleNode> {
    let mut out = Vec::new();
    for module in modules {
        let mut functions = module.functions.clone();
        if functions.is_empty() {
            functions.push(function(&module.name, &module.responsibility));
        }
        if functions.len() <= MAX_FUNCTIONS_PER_FILE {
            out.push(ModuleNode {
                functions,
                ..module
            });
            continue;
        }
        for (index, chunk) in functions.chunks(MAX_FUNCTIONS_PER_FILE).enumerate() {
            let chunk = chunk.to_vec();
            if index == 0 {
                out.push(ModuleNode {
                    functions: chunk,
                    ..module.clone()
                });
            } else {
                let name = format!("{}_part{}", module.name, index + 1);
                let mut dependencies = module.dependencies.clone();
                let previous = format!("{}_part{}", module.name, index);
                let previous_name = if index == 1 {
                    module.name.clone()
                } else {
                    previous
                };
                dependencies.push(previous_name);
                out.push(make_module(
                    &name,
                    language,
                    &module.responsibility,
                    &dependencies,
                    chunk,
                ));
            }
        }
    }
    out
}

pub fn decompose_task(prompt: &str, language: CodeLanguage) -> ProjectDag {
    let mut modules: Vec<ModuleNode> = Vec::new();
    let mut pending_deps: Vec<(String, Vec<String>)> = Vec::new();
    for clause in prompt.split(['\n', ';']) {
        let text = clause.trim();
        if text.is_empty() {
            continue;
        }
        if let Some((name, body)) = split_module_clause(text) {
            let (function_text, dependencies) = extract_dependencies(&body);
            let functions = parse_functions(&function_text);
            let responsibility = format!("module {name} responsibilities");
            modules.push(make_module(&name, language, &responsibility, &dependencies, functions));
        } else if let Some(pair) = parse_dependency_clause(text) {
            pending_deps.push(pair);
        }
    }
    if modules.is_empty() {
        let lower = prompt.to_ascii_lowercase();
        let words: Vec<&str> = lower
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .filter(|word| {
                !word.is_empty()
                    && !matches!(
                        *word,
                        "write" | "create" | "make" | "build" | "about" | "with" | "and" | "for"
                    )
            })
            .collect();
        let name = words
            .first()
            .map_or_else(|| "solution".to_owned(), |word| sanitize_name(word));
        let functions = parse_functions(prompt);
        let responsibility = format!("main task implementation for {name}");
        modules.push(make_module(&name, language, &responsibility, &[], functions));
    }
    for (owner, deps) in pending_deps {
        if let Some(target) = modules.iter_mut().find(|item| item.name == owner) {
            for dep in deps {
                if !target.dependencies.contains(&dep) {
                    target.dependencies.push(dep);
                }
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut unique = Vec::new();
    for node in modules {
        if seen.iter().any(|name| name == &node.name) {
            continue;
        }
        seen.push(node.name.clone());
        unique.push(node);
    }
    for node in &mut unique {
        node.dependencies.retain(|dep| dep != &node.name);
        node.dependencies.sort();
        node.dependencies.dedup();
    }
    ProjectDag {
        language,
        modules: split_budget(unique, language),
    }
}
