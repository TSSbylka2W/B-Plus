use crate::diagnostic::Diagnostic;
use crate::json::to_json_line;
use std::fmt::{self, Write as _};

pub fn render_json_lines(diagnostics: &[Diagnostic]) -> Result<String, fmt::Error> {
    let mut sorted: Vec<&Diagnostic> = diagnostics.iter().collect();
    sorted.sort_by(|left, right| left.cmp_deterministic(right));
    let mut output = String::new();
    for diagnostic in sorted {
        output.push_str(&to_json_line(diagnostic)?);
        output.push('\n');
    }
    Ok(output)
}

pub fn render_human(diagnostics: &[Diagnostic]) -> Result<String, fmt::Error> {
    let mut sorted: Vec<&Diagnostic> = diagnostics.iter().collect();
    sorted.sort_by(|left, right| left.cmp_deterministic(right));
    let mut output = String::new();
    for diagnostic in sorted {
        write_human(&mut output, diagnostic)?;
    }
    Ok(output)
}

fn write_human(output: &mut String, diagnostic: &Diagnostic) -> fmt::Result {
    let location = format_location(diagnostic);
    writeln!(
        output,
        "{location}{}: {}: {}",
        diagnostic.severity(),
        diagnostic.id(),
        diagnostic.message()
    )?;
    write_detail(output, "expected", diagnostic.expected())?;
    write_detail(output, "found", diagnostic.found())?;
    write_detail(output, "help", diagnostic.help())?;
    for fix in diagnostic.fixes() {
        writeln!(output, "  fix [{}]: {}", fix.safety().as_str(), fix.title())?;
    }
    for related in diagnostic.related() {
        writeln!(
            output,
            "  note {}:{}-{}: {}",
            related.file(),
            related.span().start(),
            related.span().end(),
            related.message()
        )?;
    }
    Ok(())
}

fn format_location(diagnostic: &Diagnostic) -> String {
    match (diagnostic.file(), diagnostic.span()) {
        (Some(file), Some(span)) => format!("{file}:{}-{}: ", span.start(), span.end()),
        (Some(file), None) => format!("{file}: "),
        (None, _) => String::new(),
    }
}

fn write_detail(output: &mut String, label: &str, value: Option<&str>) -> fmt::Result {
    if let Some(text) = value {
        writeln!(output, "  {label}: {text}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{render_human, render_json_lines};
    use crate::edit::Edit;
    use crate::{ByteSpan, Diagnostic, Fix, FixSafety, Severity, Stage};

    fn sample(id: &str, start: u32) -> Diagnostic {
        let span = ByteSpan::try_new(start, start + 2).expect("valid span");
        let edit = Edit::try_new(start, start + 2, "ok").expect("valid edit");
        let fix = Fix::try_new("replace", FixSafety::Safe, vec![edit]).expect("valid fix");
        Diagnostic::try_new(id, Severity::Error, Stage::Parser, "unexpected token")
            .expect("valid id")
            .with_file("main.bplus")
            .with_span(span)
            .with_fix(fix)
    }

    #[test]
    fn sorts_and_renders_both_formats() {
        let later = sample("E0002", 10);
        let earlier = sample("E0001", 2);
        let input = vec![later, earlier];
        let json = render_json_lines(&input).expect("render json");
        let first = json.lines().next().expect("first line");
        assert!(first.contains("\"id\":\"E0001\""));
        assert!(first.contains("\"replacement\":\"ok\""));
        let human = render_human(&input).expect("render human");
        let first_human = human.lines().next().expect("first human line");
        assert!(first_human.starts_with("main.bplus:2-4: error: E0001:"));
    }
}
