use super::neuro_serve_tools::{ToolCall, last_tool_result, maybe_tool_call};
use crate::neuro_http::{respond_json, sse_event, start_sse};
use crate::neuro_json::{Json, escape};
use std::io;
use std::net::TcpStream;

fn tool_completion_body(model: &str, call: &ToolCall) -> String {
    format!(
        "{{\"id\":\"chatcmpl-neuro\",\"object\":\"chat.completion\",\"created\":0,\"model\":\"{}\",\"choices\":[{{\"index\":0,\"message\":{{\"role\":\"assistant\",\"content\":null,\"tool_calls\":[{{\"id\":\"call_neuro_0\",\"type\":\"function\",\"function\":{{\"name\":\"{}\",\"arguments\":\"{}\"}}}}]}},\"finish_reason\":\"tool_calls\"}}],\"usage\":{{\"prompt_tokens\":0,\"completion_tokens\":1,\"total_tokens\":1}}}}",
        escape(model),
        escape(&call.name),
        escape(&call.arguments)
    )
}

fn stream_tool_call(stream: &mut TcpStream, model: &str, call: &ToolCall) -> io::Result<()> {
    start_sse(stream)?;
    let first = format!(
        "{{\"id\":\"chatcmpl-neuro\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"{}\",\"choices\":[{{\"index\":0,\"delta\":{{\"role\":\"assistant\",\"tool_calls\":[{{\"index\":0,\"id\":\"call_neuro_0\",\"type\":\"function\",\"function\":{{\"name\":\"{}\",\"arguments\":\"{}\"}}}}]}},\"finish_reason\":null}}]}}",
        escape(model),
        escape(&call.name),
        escape(&call.arguments)
    );
    sse_event(stream, &first)?;
    let last = format!(
        "{{\"id\":\"chatcmpl-neuro\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"{}\",\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"tool_calls\"}}]}}",
        escape(model)
    );
    sse_event(stream, &last)?;
    sse_event(stream, "[DONE]")
}

pub(super) fn handle_tool_turn(
    stream: &mut TcpStream,
    parsed: &Json,
    prompt: &str,
    model: &str,
    stream_mode: bool,
) -> Option<io::Result<()>> {
    if let Some(result) = last_tool_result(parsed) {
        let content = format!("Tool result: {result}");
        let outcome = if stream_mode {
            super::stream_content(stream, model, &content)
        } else {
            respond_json(stream, 200, &super::completion_body(model, &content, 0, 1))
        };
        return Some(outcome);
    }
    let call = maybe_tool_call(parsed, prompt)?;
    let outcome = if stream_mode {
        stream_tool_call(stream, model, &call)
    } else {
        respond_json(stream, 200, &tool_completion_body(model, &call))
    };
    Some(outcome)
}
