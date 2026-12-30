use crate::error::CliError;
use crate::neuro_http::{
    Request, read_request, respond, respond_json, sse_event, start_sse,
};
use crate::neuro_json::{Json, escape, last_user_prompt, parse};
use crate::neuro_serve_model::{ServeModel, complete_model};
use std::io;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const MODEL_ID: &str = "neuro-7d";
const MAX_QUERY_CHARS: usize = 4000;

pub fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

struct Shared {
    model: Option<ServeModel>,
    root: PathBuf,
    brain_path: PathBuf,
    max_new: usize,
    idle_timeout: u64,
    last_activity: AtomicU64,
}

impl Shared {
    fn touch(&self) {
        self.last_activity.store(unix_seconds(), Ordering::Relaxed);
    }

    pub(super) fn idle_seconds(&self) -> u64 {
        unix_seconds().saturating_sub(self.last_activity.load(Ordering::Relaxed))
    }

    pub(super) fn save_weights(&self) {
        if let Some(model) = &self.model
            && let Err(error) = model.save_path(&self.brain_path)
        {
            eprintln!(
                "neuro serve idle save failed for {}: {error}",
                self.brain_path.display()
            );
        }
    }
}

fn models_body() -> String {
    format!(
        "{{\"object\":\"list\",\"data\":[{{\"id\":\"{MODEL_ID}\",\"object\":\"model\",\"created\":0,\"owned_by\":\"bpc-neuro\",\"name\":\"Neuro 7D Brain\"}}]}}"
    )
}

fn truncate_query(prompt: &str) -> String {
    prompt.chars().take(MAX_QUERY_CHARS).collect()
}

fn completion_body(model: &str, content: &str, prompt_tokens: usize, completion_tokens: usize) -> String {
    let total = prompt_tokens.saturating_add(completion_tokens);
    format!(
        "{{\"id\":\"chatcmpl-neuro\",\"object\":\"chat.completion\",\"created\":0,\"model\":\"{}\",\"choices\":[{{\"index\":0,\"message\":{{\"role\":\"assistant\",\"content\":\"{}\"}},\"finish_reason\":\"stop\"}}],\"usage\":{{\"prompt_tokens\":{prompt_tokens},\"completion_tokens\":{completion_tokens},\"total_tokens\":{total}}}}}",
        escape(model),
        escape(content)
    )
}

fn sse_chunk(model: &str, role: bool, content: &str, finish: Option<&str>) -> String {
    let role_part = if role { "\"role\":\"assistant\"" } else { "" };
    let content_part = if content.is_empty() {
        String::new()
    } else if role {
        format!(",\"content\":\"{}\"", escape(content))
    } else {
        format!("\"content\":\"{}\"", escape(content))
    };
    let delta = format!("{{{role_part}{content_part}}}");
    let finish_text = finish.map_or_else(|| "null".to_owned(), |value| format!("\"{value}\""));
    format!(
        "{{\"id\":\"chatcmpl-neuro\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"{}\",\"choices\":[{{\"index\":0,\"delta\":{delta},\"finish_reason\":{finish_text}}}]}}",
        escape(model)
    )
}

fn stream_content(stream: &mut TcpStream, model: &str, content: &str) -> io::Result<()> {
    start_sse(stream)?;
    let chars: Vec<char> = content.chars().collect();
    let mut start = 0_usize;
    while start < chars.len() {
        let end = start.saturating_add(120).min(chars.len());
        let piece: String = chars.get(start..end).unwrap_or_default().iter().collect();
        let chunk = sse_chunk(model, start == 0, &piece, None);
        sse_event(stream, &chunk)?;
        start = end;
    }
    if chars.is_empty() {
        let first = sse_chunk(model, true, "", None);
        sse_event(stream, &first)?;
    }
    let last = sse_chunk(model, false, "", Some("stop"));
    sse_event(stream, &last)?;
    sse_event(stream, "[DONE]")
}

fn agent_chat(
    stream: &mut TcpStream,
    body: &[u8],
    shared: &Shared,
    model: &str,
    stream_mode: bool,
) -> io::Result<()> {
    let Ok(text) = std::str::from_utf8(body) else {
        return respond_json(stream, 400, "{\"error\":\"body is not utf8\"}");
    };
    let content = match crate::neuro_code_agent::parse_task(text) {
        Err(error) => format!("agent error: {error}"),
        Ok(task) => match crate::neuro_code_agent::execute(&shared.root, &task) {
            Ok(outcome) if outcome.success => outcome.code,
            Ok(outcome) => crate::neuro_code_agent::render_outcome(&outcome),
            Err(error) => format!("agent error: {error:?}"),
        },
    };
    if stream_mode {
        stream_content(stream, model, &content)
    } else {
        respond_json(stream, 200, &completion_body(model, &content, 0, 1))
    }
}

fn chat_completion(stream: &mut TcpStream, body: &[u8], shared: &Shared) -> io::Result<()> {
    let Ok(text) = std::str::from_utf8(body) else {
        return respond_json(stream, 400, "{\"error\":\"body is not utf8\"}");
    };
    let Some(parsed) = parse(text) else {
        return respond_json(stream, 400, "{\"error\":\"invalid json body\"}");
    };
    let model_id = parsed
        .get("model")
        .and_then(Json::as_str)
        .unwrap_or(MODEL_ID);
    let stream_mode = parsed
        .get("stream")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    if parsed.get("target_file").is_some() && parsed.get("signature").is_some() {
        return agent_chat(stream, body, shared, model_id, stream_mode);
    }
    let Some(prompt) = last_user_prompt(&parsed) else {
        return respond_json(stream, 400, "{\"error\":\"missing user message\"}");
    };
    if let Some(outcome) =
        neuro_serve_tools_http::handle_tool_turn(stream, &parsed, &prompt, model_id, stream_mode)
    {
        return outcome;
    }
    if let Some(blueprint) = crate::neuro_code_agent::extract_blueprint(&prompt) {
        return agent_chat(
            stream,
            blueprint.as_bytes(),
            shared,
            model_id,
            stream_mode,
        );
    }
    let query = truncate_query(&prompt);
    let Some(model) = shared.model.as_ref() else {
        return respond_json(
            stream,
            503,
            "{\"error\":\"chat completions need a 7D brain file\"}",
        );
    };
    let completion = match complete_model(model, &shared.root, &query, shared.max_new) {
        Ok(completion) => completion,
        Err(error) => {
            let message = escape(&error);
            let payload = format!("{{\"error\":\"{message}\"}}");
            return respond_json(stream, 500, &payload);
        }
    };
    let content = completion.content;
    if stream_mode {
        return stream_content(stream, model_id, &content);
    }
    let body = completion_body(
        model_id,
        &content,
        completion.prompt_tokens,
        completion.generated_tokens,
    );
    respond_json(stream, 200, &body)
}

fn agent_task(stream: &mut TcpStream, body: &[u8], shared: &Shared) -> io::Result<()> {
    let Ok(text) = std::str::from_utf8(body) else {
        return respond_json(stream, 400, "{\"error\":\"body is not utf8\"}");
    };
    let task = match crate::neuro_code_agent::parse_task(text) {
        Ok(task) => task,
        Err(error) => {
            let payload = format!("{{\"error\":\"{}\"}}", escape(&error));
            return respond_json(stream, 400, &payload);
        }
    };
    match crate::neuro_code_agent::execute(&shared.root, &task) {
        Ok(outcome) => respond_json(stream, 200, &crate::neuro_code_agent::outcome_json(&outcome)),
        Err(error) => {
            let payload = format!("{{\"error\":\"{}\"}}", escape(&format!("{error:?}")));
            respond_json(stream, 500, &payload)
        }
    }
}

fn handle(mut stream: TcpStream, shared: &Shared) -> io::Result<()> {
    let Some(request) = read_request(&mut stream)? else {
        return Ok(());
    };
    shared.touch();
    eprintln!(
        "neuro serve {} {} body={}",
        request.method,
        request.path,
        request.body.len()
    );
    route(&mut stream, &request, shared)
}

fn route(stream: &mut TcpStream, request: &Request, shared: &Shared) -> io::Result<()> {
    match (request.method.as_str(), request.path.as_str()) {
        ("OPTIONS", _) => respond(stream, 204, "text/plain", b""),
        ("GET", "/health") => {
            respond_json(stream, 200, "{\"status\":\"ok\",\"model\":\"neuro-7d\"}")
        }
        ("GET", "/v1/models" | "/models") => respond_json(stream, 200, &models_body()),
        ("POST", "/v1/chat/completions" | "/chat/completions") => {
            chat_completion(stream, &request.body, shared)
        }
        ("POST", "/v1" | "/v1/agent" | "/v1/task" | "/v1/tasks" | "/agent") => {
            agent_task(stream, &request.body, shared)
        }
        _ => respond_json(stream, 404, "{\"error\":\"not found\"}"),
    }
}

fn resolve_root(root: Option<&str>) -> PathBuf {
    root.map_or_else(
        || std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        PathBuf::from,
    )
}

fn load_model(
    root_path: &Path,
    brain_path: &Path,
) -> Result<(Option<ServeModel>, String), CliError> {
    crate::neuro_serve_model::load_serve_model(root_path, brain_path)
}
mod neuro_serve_ext1;
mod neuro_serve_tools;
mod neuro_serve_tools_http;
pub use self::neuro_serve_ext1::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_timeout_tracks_activity_and_defaults() {
        let shared = Shared {
            model: None,
            root: PathBuf::from("."),
            brain_path: PathBuf::from("brain.bin"),
            max_new: 64,
            idle_timeout: 3600,
            last_activity: AtomicU64::new(unix_seconds().saturating_sub(50)),
        };
        assert_eq!(shared.idle_timeout, 3600);
        assert!(shared.idle_seconds() >= 49);
        shared.touch();
        assert!(shared.idle_seconds() <= 2);
    }
}
