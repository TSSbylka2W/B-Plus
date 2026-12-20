use crate::args::Target;
use crate::error::CliError;
use crate::pipeline;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    Block, Expr, ExprKind, FunctionItem, Item, ItemKind, Literal, Program, Stmt, StmtKind,
    TestItem, TypeExpr,
};

pub fn run(path: &str) -> Result<u8, CliError> {
    let program = pipeline::with_source(path, bpc_parser::load_program_with_tests)?;
    let tests: Vec<TestItem> = program.tests().to_vec();
    if tests.is_empty() {
        return Err(CliError::Runtime("no inline tests found".to_owned()));
    }
    let mut counter = 0_u32;
    let mut items: Vec<Item> = program
        .items()
        .iter()
        .filter(
            |item| !matches!(&item.kind, ItemKind::Function(function) if function.name == "main"),
        )
        .cloned()
        .collect();
    for (index, test) in tests.iter().enumerate() {
        let name = format!("__bplus_test_{index}");
        items.push(function_item(&name, test.body.clone(), &mut counter));
    }
    items.push(function_item(
        "main",
        main_body(&tests, &mut counter),
        &mut counter,
    ));
    let test_program = Program::new(items);
    let mir = pipeline::lower_parsed(&test_program, path).map_err(CliError::Diagnostics)?;
    let target = Target::host();
    let bytes = crate::native::image(&mir, target, None)?;
    let code = crate::native::run_image(&bytes, target)?;
    if code != 0 {
        return Err(CliError::Runtime(format!(
            "inline tests failed with exit code {code}"
        )));
    }
    Ok(0)
}

fn next_span(counter: &mut u32) -> ByteSpan {
    let start = *counter;
    *counter = counter.saturating_add(2);
    ByteSpan::saturating_new(start, start.saturating_add(1))
}

fn function_item(name: &str, body: Block, counter: &mut u32) -> Item {
    Item {
        kind: ItemKind::Function(FunctionItem {
            name: name.to_owned(),
            type_params: Vec::new(),
            const_params: Vec::new(),
            bounds: Vec::new(),
            exported: false,
            attributes: Vec::new(),
            params: Vec::new(),
            return_type: TypeExpr::Named("void".to_owned()),
            clauses: Vec::new(),
            body,
        }),
        span: next_span(counter),
    }
}

fn main_body(tests: &[TestItem], counter: &mut u32) -> Block {
    let mut statements = Vec::new();
    for (index, test) in tests.iter().enumerate() {
        let call = call_expr(&format!("__bplus_test_{index}"), Vec::new(), counter);
        statements.push(Stmt::new(StmtKind::Expr(call), next_span(counter)));
        let escaped = test.name.replace('\\', "\\\\").replace('"', "\\\"");
        let text = format!("\"test {escaped} ... ok\\n\"");
        let literal_span = next_span(counter);
        let print = call_expr(
            "print",
            vec![Expr::new(
                ExprKind::Literal(Literal::String(text)),
                literal_span,
            )],
            counter,
        );
        statements.push(Stmt::new(StmtKind::Expr(print), next_span(counter)));
    }
    Block {
        statements,
        span: next_span(counter),
    }
}

fn call_expr(name: &str, args: Vec<Expr>, counter: &mut u32) -> Expr {
    let callee_span = next_span(counter);
    let call_span = next_span(counter);
    Expr::new(
        ExprKind::Call {
            callee: Box::new(Expr::new(
                ExprKind::Identifier(name.to_owned()),
                callee_span,
            )),
            args,
        },
        call_span,
    )
}
