use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use crate::opt_synth_facts::slice_op;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};
use bpc_synth::render_expr;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const MAX_EXPR_CHARS: usize = 4_096;

pub fn mangle_op(op: BinaryOp) -> Option<BinaryOp> {
    match op {
        BinaryOp::Add
        | BinaryOp::Subtract
        | BinaryOp::Multiply
        | BinaryOp::BitAnd
        | BinaryOp::BitOr
        | BinaryOp::BitXor
        | BinaryOp::ShiftLeft
        | BinaryOp::ShiftRight => Some(op),
        _ => None,
    }
}

pub fn slice_cost(instrs: &[MirInstr]) -> u64 {
    instrs
        .iter()
        .map(|instr| match instr {
            MirInstr::Binary {
                op: BinaryOp::Multiply,
                ..
            } => 2,
            MirInstr::Binary { .. } | MirInstr::Unary { .. } | MirInstr::Copy { .. } => 1,
            _ => 0,
        })
        .sum()
}

pub struct Emitter<'a> {
    pub variables: &'a HashMap<String, MirVReg>,
    pub memo: HashMap<String, MirVReg>,
    pub instrs: Vec<MirInstr>,
    pub extras: Vec<MirVRegInfo>,
    pub base: usize,
}

impl Emitter<'_> {
    fn temp(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extras.len()));
        self.extras.push(MirVRegInfo::plain(Ty::Int(IntKind::I64)));
        reg
    }

    fn finish(&mut self, key: String, target: Option<MirVReg>, value: MirVReg) -> MirVReg {
        if let Some(output) = target
            && output != value
        {
            self.instrs.push(MirInstr::Copy {
                dest: output,
                source: value,
            });
            self.memo.insert(key, output);
            return output;
        }
        self.memo.insert(key, value);
        value
    }

    pub fn emit(&mut self, expr: &Expr, target: Option<MirVReg>, depth: usize) -> Option<MirVReg> {
        if depth > 64 {
            return None;
        }
        let expr = strip(expr);
        let key = render_expr(expr);
        if key.len() > MAX_EXPR_CHARS {
            return None;
        }
        if let Some(existing) = self.memo.get(&key).copied() {
            return Some(self.finish(key, target, existing));
        }
        let result = match &expr.kind {
            ExprKind::Literal(Literal::Int(text)) => {
                let value = text.parse::<i64>().ok()?;
                let dest = target.unwrap_or_else(|| self.temp());
                self.instrs.push(MirInstr::Const {
                    dest,
                    value: MirConst::Int(value.cast_unsigned()),
                });
                dest
            }
            ExprKind::Identifier(name) => {
                let reg = *self.variables.get(name)?;
                return Some(self.finish(key, target, reg));
            }
            ExprKind::Binary { op, left, right } => {
                let mapped = mangle_op(*op)?;
                let left_reg = self.emit(left, None, depth + 1)?;
                let right_reg = self.emit(right, None, depth + 1)?;
                let dest = target.unwrap_or_else(|| self.temp());
                self.instrs.push(MirInstr::Binary {
                    dest,
                    op: mapped,
                    left: left_reg,
                    right: right_reg,
                });
                dest
            }
            ExprKind::Unary {
                op: UnaryOp::Negate,
                operand,
            } => {
                let zero = self.temp();
                self.instrs.push(MirInstr::Const {
                    dest: zero,
                    value: MirConst::Int(0),
                });
                let inner = self.emit(operand, None, depth + 1)?;
                let dest = target.unwrap_or_else(|| self.temp());
                self.instrs.push(MirInstr::Binary {
                    dest,
                    op: BinaryOp::Subtract,
                    left: zero,
                    right: inner,
                });
                dest
            }
            _ => return None,
        };
        Some(self.finish(key, target, result))
    }
}

fn strip(mut expr: &Expr) -> &Expr {
    while let ExprKind::Paren(inner) = &expr.kind {
        expr = inner;
    }
    expr
}

fn expression_text(
    instr: &MirInstr,
    reverse: &HashMap<MirVReg, String>,
) -> Option<(MirVReg, String)> {
    match instr {
        MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        } => {
            let value = bits.cast_signed();
            if value == i64::MIN {
                return None;
            }
            let text = if value >= 0 {
                value.to_string()
            } else {
                format!("(0 - {})", value.unsigned_abs())
            };
            Some((*dest, text))
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let symbol = slice_op(*op)?;
            let left_text = reverse.get(left)?.clone();
            let right_text = reverse.get(right)?.clone();
            Some((*dest, format!("({left_text} {symbol} {right_text})")))
        }
        _ => None,
    }
}

pub fn build_expressions(
    block_instrs: &[MirInstr],
    start: usize,
    end: usize,
    variables: &HashMap<String, MirVReg>,
) -> Option<HashMap<MirVReg, String>> {
    let mut reverse: HashMap<MirVReg, String> = variables
        .iter()
        .map(|(name, reg)| (*reg, name.clone()))
        .collect();
    let mut expressions: HashMap<MirVReg, String> = HashMap::new();
    for instr in block_instrs.get(start..end)? {
        let (dest, text) = expression_text(instr, &reverse)?;
        if text.len() > MAX_EXPR_CHARS {
            return None;
        }
        reverse.insert(dest, text.clone());
        expressions.insert(dest, text);
    }
    Some(expressions)
}
