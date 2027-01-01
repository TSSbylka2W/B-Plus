mod assets;
mod dumps;

use crate::compile::compile_frontend;
use bpc_diagnostics::Diagnostic;
use bpc_source::LineIndex;
use std::fmt::Write as _;

const TABS: [(&str, &str); 5] = [
    ("hir", "HIR"),
    ("bir", "BIR"),
    ("mir", "MIR"),
    ("cfg", "CFG"),
    ("llvm", "LLVM IR"),
];

pub fn render_view(source: &str, file: &str) -> Result<String, Vec<Diagnostic>> {
    let compiled = compile_frontend(source, file)?;
    let index = LineIndex::new(source);
    let mir_lines = dumps::mir_lines(&compiled.mir, &compiled.map, &index);
    let llvm = bpc_llvm::emit_with_triple(&compiled.mir, "x86_64-pc-windows-gnu")
        .unwrap_or_else(|error| format!("llvm emit failed: {error}"));
    let mut out = String::new();
    let title = escape(file);
    let _ = write!(
        out,
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <title>B+ view - {title}</title>\n<style>{}</style>\n</head>\n<body>\n",
        assets::CSS
    );
    let _ = write!(out, "<header><h1>B+ view: {title}</h1><nav>");
    for (key, label) in TABS {
        let _ = write!(
            out,
            "<button data-pane=\"{key}\">{label}</button>"
        );
    }
    out.push_str("</nav></header>\n<main>\n<section class=\"left\">\n");
    for (number, line) in source.lines().enumerate() {
        let line_number = number + 1;
        let _ = writeln!(
            out,
            "<div class=\"row sline\" data-line=\"{line_number}\"><span class=\"ln\">{line_number}</span>\
             <span class=\"code\">{}</span></div>",
            escape(line)
        );
    }
    out.push_str("</section>\n<section class=\"right\">\n");
    pane(&mut out, "hir", &escape(&dumps::hir(&compiled.hir)));
    pane(&mut out, "bir", &escape(&dumps::bir(&compiled.bir)));
    let mir_html = mir_markup(&mir_lines);
    let _ = writeln!(out, "<div class=\"pane\" data-pane=\"mir\"><pre>{mir_html}</pre></div>");
    pane(&mut out, "cfg", &escape(&dumps::cfg(&compiled.mir)));
    pane(&mut out, "llvm", &escape(&llvm));
    out.push_str("</section>\n</main>\n<footer>B+ strict debugger view</footer>\n");
    let _ = writeln!(out, "<script>{}</script>\n</body>\n</html>", assets::JS);
    Ok(out)
}

pub fn render_layers(source: &str, file: &str) -> Result<String, Vec<Diagnostic>> {
    let compiled = compile_frontend(source, file)?;
    let index = LineIndex::new(source);
    let mut out = String::new();
    let _ = write!(out, "== HIR ==\n{}", dumps::hir(&compiled.hir));
    let _ = write!(out, "\n== BIR ==\n{}", dumps::bir(&compiled.bir));
    out.push_str("\n== MIR ==\n");
    for (line, text) in dumps::mir_lines(&compiled.mir, &compiled.map, &index) {
        if line == 0 {
            let _ = writeln!(out, "{text}");
        } else {
            let _ = writeln!(out, "{text}   ; line {line}");
        }
    }
    let _ = write!(out, "\n== CFG ==\n{}", dumps::cfg(&compiled.mir));
    let llvm = bpc_llvm::emit_with_triple(&compiled.mir, "x86_64-pc-windows-gnu")
        .unwrap_or_else(|error| format!("llvm emit failed: {error}"));
    let _ = write!(out, "\n== LLVM IR ==\n{llvm}");
    Ok(out)
}

fn pane(out: &mut String, key: &str, text: &str) {
    let _ = writeln!(
        out,
        "<div class=\"pane\" data-pane=\"{key}\"><pre>{text}</pre></div>"
    );
}

fn mir_markup(lines: &[(u32, String)]) -> String {
    let mut out = String::new();
    for (line, text) in lines {
        let escaped = escape(text);
        if *line == 0 {
            let _ = writeln!(out, "<span class=\"ins\">{escaped}</span>");
        } else {
            let _ = writeln!(
                out,
                "<span class=\"ins\" data-line=\"{line}\">{escaped}</span>"
            );
        }
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}
