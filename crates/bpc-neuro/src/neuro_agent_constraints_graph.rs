use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::header_line;
use crate::verify_pool_types::CodeLanguage;

fn tuple_inner(ty: &str) -> Option<&str> {
    let trimmed = ty.trim();
    let inner = if trimmed.starts_with("&[") && trimmed.ends_with(']') {
        trimmed.get(2..trimmed.len().saturating_sub(1))?
    } else if trimmed.starts_with("Vec<") && trimmed.ends_with('>') {
        trimmed.get(4..trimmed.len().saturating_sub(1))?
    } else {
        return None;
    };
    inner.trim().strip_prefix('(')?.strip_suffix(')')
}

fn edge_types(ty: &str) -> Option<Vec<&str>> {
    let inner = tuple_inner(ty)?;
    let parts: Vec<&str> = inner
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    Some(parts)
}

fn find_count_param<'a>(contract: &'a Contract, text: &str) -> Option<&'a str> {
    let lower = text.to_lowercase();
    let size_names = ["n", "count", "size", "vertices", "nodes"];
    contract
        .params
        .iter()
        .find(|(name, ty)| {
            matches!(ty.trim(), "usize" | "u64" | "u32")
                && (size_names
                    .iter()
                    .any(|item| name.eq_ignore_ascii_case(item))
                    || lower.contains("vertices")
                    || lower.contains("graph"))
        })
        .map(|(name, _)| name.as_str())
}

fn find_edges_param(contract: &Contract, arity: usize) -> Option<(&str, Vec<&str>)> {
    contract.params.iter().find_map(|(name, ty)| {
        let parts = edge_types(ty)?;
        (parts.len() == arity).then_some((name.as_str(), parts))
    })
}

fn topo_source(task: &AgentTask, contract: &Contract, text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let wanted = lower.contains("topolog") || lower.contains("kahn") || lower.contains("topo_sort");
    if !wanted {
        return None;
    }
    if contract.return_type.trim() != "Vec<usize>" {
        return None;
    }
    let n = find_count_param(contract, text)?;
    let (edges, parts) = find_edges_param(contract, 2)?;
    if parts.first().copied() != Some("usize") || parts.get(1).copied() != Some("usize") {
        return None;
    }
    let body = format!(
        "    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); {n}];\n    let mut indegree: Vec<usize> = vec![0; {n}];\n    for edge in {edges} {{\n        if edge.0 < {n} && edge.1 < {n} {{\n            adjacency[edge.0].push(edge.1);\n            indegree[edge.1] += 1;\n        }}\n    }}\n    let mut queue: Vec<usize> = Vec::new();\n    let mut scan = 0usize;\n    while scan < {n} {{\n        if indegree[scan] == 0 {{\n            queue.push(scan);\n        }}\n        scan += 1;\n    }}\n    let mut order: Vec<usize> = Vec::new();\n    let mut cursor = 0usize;\n    while cursor < queue.len() {{\n        let node = queue[cursor];\n        order.push(node);\n        cursor += 1;\n        let neighbors = adjacency[node].clone();\n        for next in neighbors {{\n            if indegree[next] == 0 {{\n                continue;\n            }}\n            indegree[next] -= 1;\n            if indegree[next] == 0 {{\n                queue.push(next);\n            }}\n        }}\n    }}\n    if order.len() == {n} {{ order }} else {{ Vec::new() }}\n"
    );
    Some(format!("{} {{\n{body}}}\n", header_line(task)))
}

fn dijkstra_source(task: &AgentTask, contract: &Contract, text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let wanted = lower.contains("dijkstra")
        || (lower.contains("shortest") && lower.contains("weighted"))
        || (lower.contains("shortest path") && lower.contains("graph"));
    if !wanted {
        return None;
    }
    let return_type = contract.return_type.trim();
    let weight_type = return_type
        .strip_prefix("Vec<")
        .and_then(|rest| rest.strip_suffix('>'))?
        .trim();
    if !matches!(
        weight_type,
        "i64" | "i32" | "isize" | "u64" | "u32" | "usize"
    ) {
        return None;
    }
    let n = find_count_param(contract, text)?;
    let (edges, parts) = find_edges_param(contract, 3)?;
    if parts.first().copied() != Some("usize") || parts.get(1).copied() != Some("usize") {
        return None;
    }
    if parts.get(2).copied() != Some(weight_type) {
        return None;
    }
    let source_name = contract.params.iter().find_map(|(name, ty)| {
        (ty.trim() == "usize" && name != n && (name != edges)).then_some(name.as_str())
    })?;
    let max_expr = if weight_type.starts_with('u') {
        format!("{weight_type}::MAX")
    } else {
        "i64::MAX".to_owned()
    };
    let zero = "0";
    let body = format!(
        "    let mut adjacency: Vec<Vec<(usize, {weight_type})>> = vec![Vec::new(); {n}];\n    for edge in {edges} {{\n        if edge.0 < {n} && edge.1 < {n} {{\n            adjacency[edge.0].push((edge.1, edge.2));\n        }}\n    }}\n    let mut dist: Vec<{weight_type}> = vec![{max_expr}; {n}];\n    let mut visited: Vec<bool> = vec![false; {n}];\n    if {source_name} < {n} {{\n        dist[{source_name}] = {zero};\n    }}\n    let mut step = 0usize;\n    while step < {n} {{\n        let mut current: usize = {n};\n        let mut best: {weight_type} = {max_expr};\n        let mut scan = 0usize;\n        while scan < {n} {{\n            if !visited[scan] && dist[scan] < best {{\n                best = dist[scan];\n                current = scan;\n            }}\n            scan += 1;\n        }}\n        if current == {n} {{\n            break;\n        }}\n        visited[current] = true;\n        let neighbors = adjacency[current].clone();\n        for (next, weight) in neighbors {{\n            if visited[next] {{\n                continue;\n            }}\n            let candidate = best.saturating_add(weight);\n            if candidate < dist[next] {{\n                dist[next] = candidate;\n            }}\n        }}\n        step += 1;\n    }}\n    dist\n"
    );
    Some(format!("{} {{\n{body}}}\n", header_line(task)))
}

pub fn graph_candidates(task: &AgentTask, contract: &Contract, text: &str) -> Vec<String> {
    if task.language != CodeLanguage::Rust || task.signature.contains("struct ") {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(source) = topo_source(task, contract, text) {
        out.push(source);
    }
    if let Some(source) = dijkstra_source(task, contract, text) {
        out.push(source);
    }
    out
}
