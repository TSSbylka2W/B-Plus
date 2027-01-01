use crate::codeinject::append_code;
use crate::repeat::{neighbor_query, repeat_key};
use crate::vault_io::{open_vault, save_vault, vault_root};
use bpc_vault::{
    BRIEFING_LIMIT, QueryOptions, briefing_with_changes, changed_files, context_in_root,
    default_context_limit, file_briefing_mode, list_files, load_index, query, refs, search_code,
    sync_if_stale, unix_now,
};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Mutex, OnceLock};

static QUERY_HISTORY: OnceLock<Mutex<BTreeMap<String, u32>>> = OnceLock::new();

fn is_repeated(key: &str) -> bool {
    let history = QUERY_HISTORY.get_or_init(|| Mutex::new(BTreeMap::new()));
    let Ok(mut guard) = history.lock() else {
        return false;
    };
    let count = guard.entry(key.to_owned()).or_insert(0);
    *count += 1;
    *count > 1
}

pub use crate::vault_io::sync_tool;

pub fn recall_tool(
    text: &str,
    layers: Option<u8>,
    budget: Option<usize>,
) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("`query` must not be empty".to_owned());
    }
    let root = vault_root();
    let _ = sync_if_stale(&root);
    let mut vault = open_vault(&root);
    let mut options = QueryOptions::default();
    if let Some(value) = layers {
        options.layers = value;
    }
    if let Some(value) = budget {
        options.budget = value.max(1);
    }
    let key = repeat_key(text);
    let mut effective = text.to_owned();
    let mut switched = None;
    if is_repeated(&key)
        && let Some(neighbor) = neighbor_query(&vault, text)
    {
        switched = Some(neighbor.clone());
        effective = neighbor;
    }
    let slice = query(&vault, &effective, options);
    if vault.touch_nodes(&slice.selected, unix_now()) > 0 && load_index(&root).is_ok() {
        let _ = save_vault(&root, &vault);
    }
    let truncated = slice.truncated;
    let mut output = slice.text;
    if truncated {
        output.push_str("\nnote: recall truncated by token budget; narrow query or raise budget.");
    }
    if let Some(neighbor) = switched {
        let _ = writeln!(
            output,
            "\nnote: repeated query; switched to neighbors: {neighbor}"
        );
    }
    append_code(&vault, &root, &effective, &mut output);
    Ok(output)
}

pub fn briefing_tool(task: &str) -> Result<String, String> {
    if task.trim().is_empty() {
        return Err("`task` must not be empty".to_owned());
    }
    let root = vault_root();
    let changes = changed_files(&root);
    let _ = sync_if_stale(&root);
    let vault = open_vault(&root);
    Ok(briefing_with_changes(
        &vault,
        task,
        BRIEFING_LIMIT,
        &changes,
    ))
}

pub fn context_tool(target: &str) -> Result<String, String> {
    if target.trim().is_empty() {
        return Err("`target` must not be empty".to_owned());
    }
    let root = vault_root();
    let _ = sync_if_stale(&root);
    let vault = open_vault(&root);
    Ok(context_in_root(
        &root,
        &vault,
        target,
        default_context_limit(),
    ))
}

pub fn file_tool(
    path: &str,
    focus: Option<&str>,
    lines: Option<&str>,
    mode: Option<&str>,
) -> Result<String, String> {
    if path.trim().is_empty() {
        return Err("`path` must not be empty".to_owned());
    }
    let root = vault_root();
    file_briefing_mode(&root, path, focus, lines, mode)
}

pub fn search_tool(
    query: &str,
    path: Option<&str>,
    limit: Option<usize>,
    ignore_case: bool,
) -> Result<String, String> {
    if query.trim().is_empty() {
        return Err("`query` must not be empty".to_owned());
    }
    let root = vault_root();
    Ok(search_code(&root, query, path, limit, ignore_case))
}

pub fn files_tool(path: Option<&str>, pattern: Option<&str>, limit: Option<usize>) -> String {
    let root = vault_root();
    list_files(&root, path, pattern, limit)
}

pub fn refs_tool(symbol: &str) -> Result<String, String> {
    if symbol.trim().is_empty() {
        return Err("`symbol` must not be empty".to_owned());
    }
    let root = vault_root();
    let _ = sync_if_stale(&root);
    let vault = open_vault(&root);
    Ok(refs(&vault, symbol, 7000))
}
