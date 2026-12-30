use bpc_lsp::check::{check_source, diagnostics_json, offset_to_position, position_to_offset};
use bpc_lsp::hover::hover_text;
use bpc_lsp::json;
use bpc_lsp::transport::{read_message, send_message};
use bpc_lsp::uri::uri_to_path;
use std::io::Cursor;

#[test]
fn reports_syntax_diagnostics_with_ranges() {
    let source = "fn main() {\n    let value: i64 = \n}\n";
    let diagnostics = check_source("broken.bplus", source);
    assert_ne!(diagnostics, Vec::new());
    let payload = diagnostics_json(source, &diagnostics);
    assert!(payload.starts_with('['));
    assert!(json::parse(&payload).is_ok());
    assert!(payload.contains("\"source\":\"bpc\""));
}

#[test]
fn clean_source_has_no_diagnostics() {
    let source = "fn main() {\n    let value: i64 = 40 + 2\n    print_i64(value)\n}\n";
    assert_eq!(check_source("clean.bplus", source), Vec::new());
}

#[test]
fn positions_and_hover_round_trip() {
    let source = "fn main() {\n    let value: i64 = 7\n}\n";
    let offset = position_to_offset(source, 1, 19);
    assert_eq!(offset, Some(31));
    assert_eq!(offset_to_position(source, 31), (1, 19));
    let hover = hover_text(source, 1, 16);
    assert!(hover.is_some_and(|text| text.contains("i64")));
}

#[test]
fn json_escapes_and_parses_nested_values() {
    let text = "{\"a\":[1,\"x\\n\\\"y\\\"\"],\"b\":true,\"c\":null}";
    let parsed = json::parse(text);
    assert!(parsed.is_ok());
    if let Ok(value) = parsed {
        assert_eq!(
            value.get("a").and_then(|item| item.arr()).map(<[_]>::len),
            Some(2)
        );
        assert_eq!(
            value
                .get("a")
                .and_then(|item| item.arr())
                .and_then(|items| items.get(1))
                .and_then(json::Value::str),
            Some("x\n\"y\"")
        );
        assert!(json::parse(&json::render(&value)).is_ok());
    }
}

#[test]
fn transport_round_trips_content_length_frames() {
    let mut buffer = Vec::new();
    send_message(&mut buffer, "{\"jsonrpc\":\"2.0\",\"id\":1}");
    let mut cursor = Cursor::new(buffer);
    let message = read_message(&mut cursor);
    assert_eq!(message.as_deref(), Some("{\"jsonrpc\":\"2.0\",\"id\":1}"));
}

#[test]
fn decodes_file_uri_and_encodes_responses() {
    assert_eq!(
        uri_to_path("file:///C:/B-Plus/std/mmio.bplus"),
        "C:/B-Plus/std/mmio.bplus"
    );
    assert_eq!(
        uri_to_path("file:///C:/B%20Plus/a.bplus"),
        "C:/B Plus/a.bplus"
    );
    let rendered = json::render(&json::Value::Obj(vec![
        ("id".to_owned(), json::Value::Int(7)),
        ("result".to_owned(), json::Value::Null),
    ]));
    assert_eq!(rendered, "{\"id\":7,\"result\":null}");
}
