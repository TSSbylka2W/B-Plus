use crate::intent::IntentKind;
use crate::workspace::WorkspaceReport;
use bpc_vault::Node;

fn has_error_code(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(index, byte)| {
        *byte == b'E'
            && index + 5 <= bytes.len()
            && bytes[index + 1..index + 5]
                .iter()
                .all(u8::is_ascii_digit)
    })
}

pub fn is_technical_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.contains("src/")
        || lower.contains("crates/")
        || lower.contains(".rs")
        || lower.contains(".bplus")
        || lower.contains("c:\\")
        || lower.contains("c:/")
        || lower.contains("context=anastasia_state")
        || lower.contains("anastasia_state")
        || lower.contains("снимок")
        || lower.contains("памяти")
    {
        return true;
    }
    has_error_code(text)
}

pub fn is_technical_node(node: &Node) -> bool {
    let tags = node.tags.join(" ");
    let body: String = node.body.chars().take(512).collect();
    is_technical_text(tags.as_str())
        || is_technical_text(node.title.as_str())
        || is_technical_text(body.as_str())
}

pub fn is_code_intent(intent: &crate::intent::IntentPrediction) -> bool {
    intent.about_task
        || matches!(
            intent.kind,
            IntentKind::AngryAtBug | IntentKind::EngineeringRequest
        )
}

pub fn is_code_talk(report: &WorkspaceReport) -> bool {
    is_code_intent(&report.intent)
}

pub fn is_everyday_node(node: &Node) -> bool {
    !is_technical_node(node)
}
