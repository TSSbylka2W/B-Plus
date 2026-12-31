use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_constraints_ir::{
    assign, byte_at, call, cast, digit_expr, eq, has_any, if_stmt, not, render, space_expr,
    string_param, var_typed,
};
use crate::neuro_agent_ir::{IrExpr, IrStmt};
use crate::neuro_agent_ir_program_util::{bin, int as lit, var};

fn parse_digit_value(byte: &str) -> IrExpr {
    cast(bin("-", var(byte), lit(48)), "i128")
}

fn parse_accumulate(byte: &str) -> IrStmt {
    assign(
        "parse_acc",
        bin(
            "+",
            bin("*", var("parse_acc"), cast(lit(10), "i128")),
            parse_digit_value(byte),
        ),
    )
}

fn parse_overflow(byte: &str) -> IrExpr {
    let limit = cast(lit(922_337_203_685_477_580), "i128");
    let above = bin(">", var("parse_acc"), limit.clone());
    let equal = bin("==", var("parse_acc"), limit);
    let last_digit = bin("+", lit(7), var("parse_neg"));
    let too_big = bin(">", bin("-", var(byte), lit(48)), last_digit);
    bin("||", above, bin("&&", equal, too_big))
}

fn parse_phase_zero(byte: &str, digit: &IrExpr, space: &IrExpr) -> Vec<IrStmt> {
    let eq45 = eq(byte, 45);
    let eq43 = eq(byte, 43);
    let known = bin(
        "||",
        bin("||", space.clone(), eq45.clone()),
        bin("||", eq43, digit.clone()),
    );
    vec![
        if_stmt(
            eq45,
            vec![assign("parse_phase", lit(1)), assign("parse_neg", lit(1))],
        ),
        if_stmt(eq(byte, 43), vec![assign("parse_phase", lit(1))]),
        if_stmt(
            digit.clone(),
            vec![assign("parse_phase", lit(2)), parse_accumulate(byte)],
        ),
        if_stmt(not(known), vec![assign("parse_phase", lit(4))]),
    ]
}

fn parse_phase_two(byte: &str, digit: &IrExpr, space: &IrExpr) -> Vec<IrStmt> {
    vec![
        if_stmt(
            digit.clone(),
            vec![
                if_stmt(parse_overflow(byte), vec![assign("parse_phase", lit(4))]),
                if_stmt(
                    bin("==", var("parse_phase"), lit(2)),
                    vec![parse_accumulate(byte)],
                ),
            ],
        ),
        if_stmt(
            bin("&&", not(digit.clone()), space.clone()),
            vec![assign("parse_phase", lit(3))],
        ),
        if_stmt(
            bin("&&", not(digit.clone()), not(space.clone())),
            vec![assign("parse_phase", lit(4))],
        ),
    ]
}

fn parse_int_program(param: &str) -> Vec<IrStmt> {
    let byte = "parse_byte";
    let digit = digit_expr(byte);
    let space = space_expr(byte);
    let signed = IrExpr::Cond(
        Box::new(bin(">", var("parse_neg"), lit(0))),
        Box::new(cast(bin("-", lit(0), var("parse_acc")), "i64")),
        Box::new(cast(var("parse_acc"), "i64")),
    );
    vec![
        var_typed("parse_phase", "i64", 0),
        var_typed("parse_acc", "i128", 0),
        var_typed("parse_neg", "i64", 0),
        IrStmt::WhileLen {
            index: "parse_index".to_owned(),
            source: param.to_owned(),
            string_source: true,
            body: vec![
                IrStmt::Let {
                    name: byte.to_owned(),
                    ty: "i64".to_owned(),
                    expr: byte_at(param, "parse_index"),
                },
                IrStmt::Let {
                    name: "parse_cur".to_owned(),
                    ty: "i64".to_owned(),
                    expr: var("parse_phase"),
                },
                if_stmt(eq("parse_cur", 0), parse_phase_zero(byte, &digit, &space)),
                if_stmt(
                    eq("parse_cur", 1),
                    vec![
                        if_stmt(
                            digit.clone(),
                            vec![assign("parse_phase", lit(2)), parse_accumulate(byte)],
                        ),
                        if_stmt(not(digit.clone()), vec![assign("parse_phase", lit(4))]),
                    ],
                ),
                if_stmt(eq("parse_cur", 2), parse_phase_two(byte, &digit, &space)),
                if_stmt(
                    eq("parse_cur", 3),
                    vec![if_stmt(not(space), vec![assign("parse_phase", lit(4))])],
                ),
            ],
        },
        IrStmt::Guard {
            cond: bin(
                "&&",
                bin("!=", var("parse_phase"), lit(2)),
                bin("!=", var("parse_phase"), lit(3)),
            ),
            ret: var("None"),
        },
        IrStmt::Return(call("Some", vec![signed])),
    ]
}

pub fn parse_int_candidate(task: &AgentTask, contract: &Contract, text: &str) -> Option<String> {
    let param = string_param(contract)?;
    let lower = text.to_lowercase();
    let wanted = contract.return_type.trim() == "Option<i64>"
        && lower.contains("parse")
        && lower.contains("integer")
        && has_any(&lower, &["overflow", "whitespace", "sign"]);
    wanted.then(|| render(task, parse_int_program(param)))
}
