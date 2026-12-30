use crate::check::{check_source, diagnostics_json};
use crate::hover::hover_text;
use crate::json::{self, Value};
use crate::transport::{read_message, send_message};
use crate::uri::uri_to_path;
use std::collections::BTreeMap;
use std::io::Write;

struct Document {
    path: String,
    text: String,
}

const INITIALIZE_RESULT: &str = "{\"capabilities\":{\"textDocumentSync\":{\"openClose\":true,\"change\":1,\"save\":{\"includeText\":true}},\"hoverProvider\":true}}";

fn respond<W: Write>(writer: &mut W, id: &Value, result: &str) {
    let body = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{result}}}",
        json::render(id)
    );
    send_message(writer, &body);
}

fn respond_error<W: Write>(writer: &mut W, id: &Value, code: i64, message: &str) {
    let body = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":{code},\"message\":\"{}\"}}}}",
        json::render(id),
        json::escape(message)
    );
    send_message(writer, &body);
}

fn publish<W: Write>(writer: &mut W, uri: &str, diagnostics: &str) {
    let body = format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":\"{}\",\"diagnostics\":{diagnostics}}}}}",
        json::escape(uri)
    );
    send_message(writer, &body);
}

fn text_document(params: &Value) -> Option<(&str, &Value)> {
    let document = params.get("textDocument")?;
    let uri = document.get("uri")?.str()?;
    Some((uri, document))
}

fn diagnose<W: Write>(writer: &mut W, uri: &str, document: &Document) {
    let found = check_source(&document.path, &document.text);
    let payload = diagnostics_json(&document.text, &found);
    publish(writer, uri, &payload);
}

fn did_open<W: Write>(
    params: Option<&Value>,
    docs: &mut BTreeMap<String, Document>,
    writer: &mut W,
) {
    let Some(params) = params else { return };
    let Some((uri, document)) = text_document(params) else {
        return;
    };
    let Some(text) = document.get("text").and_then(Value::str) else {
        return;
    };
    let entry = Document {
        path: uri_to_path(uri),
        text: text.to_owned(),
    };
    let key = uri.to_owned();
    diagnose(writer, &key, &entry);
    let _ = docs.insert(key, entry);
}

fn changed_text(params: &Value) -> Option<&str> {
    let changes = params.get("contentChanges")?.arr()?;
    changes.first()?.get("text")?.str()
}

fn did_change<W: Write>(
    params: Option<&Value>,
    docs: &mut BTreeMap<String, Document>,
    writer: &mut W,
) {
    let Some(params) = params else { return };
    let Some((uri, _)) = text_document(params) else {
        return;
    };
    let Some(text) = changed_text(params) else {
        return;
    };
    let Some(document) = docs.get_mut(uri) else {
        return;
    };
    text.clone_into(&mut document.text);
    let key = uri.to_owned();
    let snapshot = Document {
        path: document.path.clone(),
        text: document.text.clone(),
    };
    diagnose(writer, &key, &snapshot);
}

fn did_save<W: Write>(
    params: Option<&Value>,
    docs: &mut BTreeMap<String, Document>,
    writer: &mut W,
) {
    let Some(params) = params else { return };
    let Some((uri, _)) = text_document(params) else {
        return;
    };
    if let Some(text) = params.get("text").and_then(Value::str)
        && let Some(document) = docs.get_mut(uri)
    {
        text.clone_into(&mut document.text);
    }
    if let Some(document) = docs.get(uri) {
        let snapshot = Document {
            path: document.path.clone(),
            text: document.text.clone(),
        };
        let key = uri.to_owned();
        diagnose(writer, &key, &snapshot);
    }
}

fn did_close<W: Write>(
    params: Option<&Value>,
    docs: &mut BTreeMap<String, Document>,
    writer: &mut W,
) {
    let Some(params) = params else { return };
    let Some((uri, _)) = text_document(params) else {
        return;
    };
    let _ = docs.remove(uri);
    publish(writer, uri, "[]");
}

fn hover<W: Write>(
    id: Option<&Value>,
    params: Option<&Value>,
    docs: &BTreeMap<String, Document>,
    writer: &mut W,
) {
    let Some(id) = id else { return };
    let Some(params) = params else {
        respond(writer, id, "null");
        return;
    };
    let Some(uri) = params
        .get("textDocument")
        .and_then(|document| document.get("uri"))
        .and_then(Value::str)
    else {
        respond(writer, id, "null");
        return;
    };
    let position = params.get("position");
    let line = position
        .and_then(|value| value.get("line"))
        .and_then(Value::int)
        .and_then(|value| u32::try_from(value).ok());
    let character = position
        .and_then(|value| value.get("character"))
        .and_then(Value::int)
        .and_then(|value| u32::try_from(value).ok());
    let found = match (docs.get(uri), line, character) {
        (Some(document), Some(line), Some(character)) => {
            hover_text(&document.text, line, character)
        }
        _ => None,
    };
    let Some(text) = found else {
        respond(writer, id, "null");
        return;
    };
    let result = format!(
        "{{\"contents\":{{\"kind\":\"markdown\",\"value\":\"{}\"}}}}",
        json::escape(&text)
    );
    respond(writer, id, &result);
}

fn dispatch<W: Write>(
    message: &Value,
    docs: &mut BTreeMap<String, Document>,
    writer: &mut W,
) -> bool {
    let method = message
        .get("method")
        .and_then(Value::str)
        .unwrap_or_default();
    let id = message.get("id");
    let params = message.get("params");
    match method {
        "initialize" => {
            if let Some(id) = id {
                respond(writer, id, INITIALIZE_RESULT);
            }
        }
        "shutdown" => {
            if let Some(id) = id {
                respond(writer, id, "null");
            }
        }
        "exit" => return false,
        "textDocument/didOpen" => did_open(params, docs, writer),
        "textDocument/didChange" => did_change(params, docs, writer),
        "textDocument/didSave" => did_save(params, docs, writer),
        "textDocument/didClose" => did_close(params, docs, writer),
        "textDocument/hover" => hover(id, params, docs, writer),
        _ => {
            if let Some(id) = id {
                respond_error(writer, id, -32601, "method not found");
            }
        }
    }
    true
}

pub fn run() -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut docs: BTreeMap<String, Document> = BTreeMap::new();
    while let Some(body) = read_message(&mut reader) {
        let Ok(message) = json::parse(&body) else {
            continue;
        };
        if !dispatch(&message, &mut docs, &mut writer) {
            break;
        }
    }
    0
}
