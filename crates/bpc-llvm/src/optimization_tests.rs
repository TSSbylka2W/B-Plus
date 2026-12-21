use crate::emitter_tests::ir;

fn function_body<'a>(text: &'a str, marker: &str) -> &'a str {
    let Some(start) = text.find(marker) else {
        panic!("missing function {marker}: {text}");
    };
    let rest = &text[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |index| index + 3);
    &rest[..end]
}

fn alias_fields(line: &str) -> Option<(&str, &str)> {
    let scope_at = line.find("!alias.scope !")? + "!alias.scope !".len();
    let scope_len = line[scope_at..]
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(line.len() - scope_at);
    let scope = &line[scope_at..scope_at + scope_len];
    let noalias_at = line.find("!noalias !")? + "!noalias !".len();
    let noalias_len = line[noalias_at..]
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(line.len() - noalias_at);
    let noalias = &line[noalias_at..noalias_at + noalias_len];
    Some((scope, noalias))
}

#[test]
fn emits_noalias_params_and_slot_alias_metadata() {
    let text = ir("#[secret]\n\
         fn add_to(x: &mut i64, y: &mut i64) {\n\
             *x = *x + *y\n\
         }\n\
         fn main() {\n\
             var a: i64 = 1\n\
             var b: i64 = 2\n\
             add_to(&mut a, &mut b)\n\
             add_to(&mut a, &mut b)\n\
             print_i64(a + b)\n\
         }\n");
    assert!(
        text.contains("ptr noalias nonnull align 8 dereferenceable(8) %p0"),
        "{text}"
    );
    assert!(
        text.contains("ptr noalias nonnull align 8 dereferenceable(8) %p1"),
        "{text}"
    );
    assert!(text.contains("!alias.scope !"), "{text}");
    assert!(text.contains("!noalias !"), "{text}");
    assert!(text.contains("distinct !{!"), "{text}");
}

#[test]
fn emits_noalias_memory_alloc_results() {
    let text = ir("fn main() {\n\
             let n: i64 = read_i64()\n\
             if n > 0 && n <= 64 {\n\
                 let p: i64 = mem_alloc(n)\n\
                 if p != 0 {\n\
                     mem_free(p)\n\
                 }\n\
             }\n\
         }\n");
    assert!(
        text.contains("call fastcc align 16 noalias ptr @bpc_rt_mem_alloc(i64"),
        "{text}"
    );
    assert!(
        text.contains("define fastcc align 16 noalias ptr @bpc_rt_mem_alloc(i64"),
        "{text}"
    );
}

#[test]
fn gives_independent_mutable_params_distinct_alias_scopes() {
    let text = ir("#[secret]\n\
         fn add_to(x: &mut i64, y: &mut i64) {\n\
             *x = *x + *y\n\
         }\n\
         fn main() {\n\
             var a: i64 = 1\n\
             var b: i64 = 2\n\
             add_to(&mut a, &mut b)\n\
             print_i64(a + b)\n\
         }\n");
    let body = function_body(&text, "define internal fastcc noundef i64 @fn_");
    let x_line = body
        .lines()
        .find(|line| line.contains("load i64, ptr %p0"))
        .unwrap_or("");
    let y_line = body
        .lines()
        .find(|line| line.contains("load i64, ptr %p1"))
        .unwrap_or("");
    let Some((x_scope, x_noalias)) = alias_fields(x_line) else {
        panic!("missing metadata on x load: {body}");
    };
    let Some((y_scope, y_noalias)) = alias_fields(y_line) else {
        panic!("missing metadata on y load: {body}");
    };
    assert_ne!(x_scope, y_scope, "{body}");
    assert_ne!(x_noalias, y_noalias, "{body}");
}

#[test]
fn keeps_shared_references_may_alias() {
    let text = ir("#[secret]\n\
         fn both(a: &i64, b: &i64) -> i64 {\n\
             return *a + *b\n\
         }\n\
         fn main() {\n\
             var a: i64 = 1\n\
             var b: i64 = 2\n\
             print_i64(both(&a, &b))\n\
         }\n");
    let body = function_body(&text, "define internal fastcc noundef i64 @fn_");
    assert!(
        body.contains("ptr nonnull align 8 dereferenceable(8) %p0"),
        "{body}"
    );
    assert!(body.contains("!alias.scope !"), "{body}");
    assert!(!body.contains("!noalias !"), "{body}");
}

#[test]
fn keeps_large_stack_slots_at_sixty_four_byte_alignment() {
    let text = ir("fn main() {\n\
             var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
             print_i64(xs[0])\n\
         }\n");
    assert!(text.contains("alloca [64 x i8], align 64"), "{text}");
}

#[test]
fn gives_fresh_allocations_distinct_alias_scopes() {
    let text = ir("fn main() {\n\
             let p: i64 = mem_alloc(64)\n\
             if p == 0 { return }\n\
             let q: i64 = mem_alloc_zeroed(64)\n\
             if q == 0 { mem_free(p); return }\n\
             let w: i64 = mem_write_i64(p, 0, 1)\n\
             if w < 0 { mem_free(p); mem_free(q); return }\n\
             let v: i64 = mem_read_i64(q, 0)\n\
             print_i64(v)\n\
             mem_free(p)\n\
             mem_free(q)\n\
         }\n");
    let scopes = text
        .lines()
        .filter(|line| line.contains("distinct !{!") && line.contains(", !\""))
        .count();
    assert_eq!(scopes, 2, "{text}");
    let write_line = text
        .lines()
        .find(|line| line.contains("store i64 1, ptr") && line.contains("!alias.scope !"))
        .unwrap_or("");
    let read_line = text
        .lines()
        .find(|line| line.contains("= load i64, ptr") && line.contains("!alias.scope !"))
        .unwrap_or("");
    let Some((write_scope, write_noalias)) = alias_fields(write_line) else {
        panic!("missing metadata on allocation write: {text}");
    };
    let Some((read_scope, read_noalias)) = alias_fields(read_line) else {
        panic!("missing metadata on allocation read: {text}");
    };
    assert_ne!(write_scope, read_scope, "{text}");
    assert_ne!(write_noalias, read_noalias, "{text}");
}
