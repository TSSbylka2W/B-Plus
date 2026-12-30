#[path = "explain_hard_style.rs"]
pub mod explain_hard_style;
#[path = "explain_hard_style_ext.rs"]
pub mod explain_hard_style_ext;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub id: &'static str,
    pub title: &'static str,
    pub stage: &'static str,
    pub message: &'static str,
    pub help: &'static str,
    pub example: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Human,
    Json,
    Agent,
}

pub fn parse_format(value: &str) -> Result<Format, String> {
    match value {
        "human" => Ok(Format::Human),
        "json" => Ok(Format::Json),
        "agent" => Ok(Format::Agent),
        other => Err(format!(
            "bpc explain: unknown format `{other}` (expected human | json | agent)"
        )),
    }
}

pub fn lookup(raw: &str) -> Result<&'static Entry, String> {
    let digits = raw
        .strip_prefix('E')
        .or_else(|| raw.strip_prefix('e'))
        .unwrap_or(raw);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "bpc explain: invalid code `{raw}` (expected E0000)"
        ));
    }
    let id: u32 = digits
        .parse()
        .map_err(|_| format!("bpc explain: invalid code `{raw}` (expected E0000)"))?;
    let id_text = format!("E{id:04}");
    crate::explain_catalog::FRONTEND
        .iter()
        .chain(crate::explain_layout::LAYOUT)
        .chain(crate::explain_strict::STRICT)
        .chain(crate::explain_strict_ext::STRICT_EXT)
        .chain(explain_hard_style::HARD_STYLE_A)
        .chain(explain_hard_style::HARD_STYLE_B)
        .chain(explain_hard_style_ext::HARD_STYLE_EXT)
        .chain(crate::explain_middle::MIDDLE)
        .find(|entry| entry.id == id_text)
        .ok_or_else(|| format!("bpc explain: unknown code {id_text}"))
}

pub fn render(entry: &Entry, format: Format) -> String {
    match format {
        Format::Human => render_human(entry),
        Format::Json => render_json(entry, false),
        Format::Agent => render_json(entry, true),
    }
}

fn render_human(entry: &Entry) -> String {
    format!(
        "{}: {}\n  stage:   {}\n  message: {}\n  help:    {}\n  example: {}\n",
        entry.id, entry.title, entry.stage, entry.message, entry.help, entry.example
    )
}

fn render_json(entry: &Entry, agent: bool) -> String {
    let mut output = String::new();
    output.push_str("{\"schema\":\"bpc.explain/1\",\"id\":\"");
    output.push_str(entry.id);
    output.push_str("\",\"title\":\"");
    push_escaped(&mut output, entry.title);
    output.push_str("\",\"stage\":\"");
    push_escaped(&mut output, entry.stage);
    output.push_str("\",\"message\":\"");
    push_escaped(&mut output, entry.message);
    output.push_str("\",\"help\":\"");
    push_escaped(&mut output, entry.help);
    output.push_str("\",\"example\":\"");
    push_escaped(&mut output, entry.example);
    output.push_str("\",\"docs\":\"AGENTS/ERROR_CODES.md#");
    output.push_str(entry.id);
    output.push('"');
    if agent && let Some(card) = bpc_vault::canonical_fix(entry.id) {
        output.push_str(",\"canonical_fix\":\"");
        push_escaped(&mut output, card);
        output.push('"');
    }
    output.push_str("}\n");
    output
}

fn push_escaped(output: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(output, "\\u{:04x}", u32::from(control));
            }
            regular => output.push(regular),
        }
    }
}
