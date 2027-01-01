use crate::mcp_json::Json;
use bpc_debug::meta::{debug_tool_description, layers_tool_description};
use bpc_debug::tools::{debug_text, layers_text};

fn argument(arguments: Option<&Json>, key: &str) -> Option<String> {
    arguments
        .and_then(|value| value.get(key))
        .and_then(Json::as_str)
        .map(str::to_owned)
}

fn string_property(description: &str) -> Json {
    Json::object(vec![
        ("type", Json::Str("string".to_owned())),
        ("description", Json::Str(description.to_owned())),
    ])
}

pub fn tool_definitions() -> Vec<Json> {
    let debug = Json::object(vec![
        ("name", Json::Str("bpc_debug".to_owned())),
        ("description", Json::Str(debug_tool_description())),
        (
            "inputSchema",
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                (
                    "properties",
                    Json::object(vec![
                        ("path", string_property("path to the .bplus source file")),
                        (
                            "script",
                            string_property("debugger commands, default `c` (continue)"),
                        ),
                        (
                            "breakpoints",
                            string_property("comma-separated source lines for breakpoints"),
                        ),
                    ]),
                ),
                (
                    "required",
                    Json::Array(vec![Json::Str("path".to_owned())]),
                ),
            ]),
        ),
    ]);
    let layers = Json::object(vec![
        ("name", Json::Str("bpc_layers".to_owned())),
        ("description", Json::Str(layers_tool_description())),
        (
            "inputSchema",
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                (
                    "properties",
                    Json::object(vec![(
                        "path",
                        string_property("path to the .bplus source file"),
                    )]),
                ),
                (
                    "required",
                    Json::Array(vec![Json::Str("path".to_owned())]),
                ),
            ]),
        ),
    ]);
    vec![debug, layers]
}

pub fn invoke(name: &str, arguments: Option<&Json>) -> Option<Result<String, String>> {
    match name {
        "bpc_debug" => Some(debug_tool(arguments)),
        "bpc_layers" => Some(layers_tool(arguments)),
        _ => None,
    }
}

fn source_of(arguments: Option<&Json>) -> Result<(String, String), String> {
    let path = argument(arguments, "path").ok_or_else(|| "missing `path` argument".to_owned())?;
    let source =
        std::fs::read_to_string(&path).map_err(|error| format!("cannot read `{path}`: {error}"))?;
    Ok((path, source))
}

fn layers_tool(arguments: Option<&Json>) -> Result<String, String> {
    let (path, source) = source_of(arguments)?;
    layers_text(&source, &path)
}

fn debug_tool(arguments: Option<&Json>) -> Result<String, String> {
    let (path, source) = source_of(arguments)?;
    let breakpoints = argument(arguments, "breakpoints").unwrap_or_default();
    let script = argument(arguments, "script");
    debug_text(&source, &path, &breakpoints, script.as_deref())
}
