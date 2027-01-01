use bpc_debug::{render_layers, render_view};

const PROGRAM: &str = "fn add(a: i64, b: i64) -> i64 {\n    let sum = a + b\n    return sum\n}\n\nfn main() {\n    let x = add(2, 3)\n    let y = x * 4\n    print_i64(y)\n}\n";

#[test]
fn renders_all_intermediate_formats() {
    let html = render_view(PROGRAM, "test.bplus").expect("view");
    for pane in ["hir", "bir", "mir", "cfg", "llvm"] {
        assert!(html.contains(&format!("data-pane=\"{pane}\"")), "{pane}");
    }
    assert!(html.contains("B+ view: test.bplus"));
    assert!(html.contains("class=\"row sline\" data-line=\"1\""));
    assert!(html.contains("data-line=\"2\""), "mir line markers");
    assert!(html.contains("define "), "llvm ir content");
    assert!(html.contains("fn f"), "mir function listing");
    assert!(html.contains("<script>"), "interactive script");
}

#[test]
fn layers_dump_all_stages() {
    let text = render_layers(PROGRAM, "test.bplus").expect("layers");
    for marker in [
        "== HIR ==",
        "== BIR ==",
        "== MIR ==",
        "== CFG ==",
        "== LLVM IR ==",
    ] {
        assert!(text.contains(marker), "{marker}");
    }
    assert!(text.contains("; line 2"), "mir line markers");
    assert!(text.contains("define "), "llvm ir content");
}

#[test]
fn escapes_html_in_source() {
    let source = "fn main() {\n    let x = 1 < 2\n}\n";
    let html = render_view(source, "esc.bplus").expect("view");
    assert!(html.contains("1 &lt; 2"), "escaped source line");
}

#[test]
fn reports_diagnostics_for_broken_source() {
    let error = render_view("fn main() { let = }", "bad.bplus");
    assert!(error.is_err());
}

#[test]
fn focus_highlight_metadata_matches_source_lines() {
    let html = render_view(PROGRAM, "test.bplus").expect("view");
    assert!(
        html.contains("<span class=\"ins\" data-line=\"2\">"),
        "line 2 marker"
    );
    assert!(
        html.contains("<span class=\"ins\">"),
        "unmapped instructions"
    );
}
