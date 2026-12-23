use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

fn const_value(instr: &MirInstr, reg: MirVReg) -> Option<i64> {
    match instr {
        MirInstr::Const {
            dest,
            value: MirConst::Int(number),
        } if *dest == reg => i64::try_from(*number).ok(),
        _ => None,
    }
}

fn is_const_all(defs: &[&MirInstr], reg: MirVReg) -> Option<i64> {
    let mut found = None;
    for instr in defs {
        let value = const_value(instr, reg)?;
        found = Some(value);
    }
    found
}

struct LinearChecker<'a> {
    defs: HashMap<MirVReg, Vec<&'a MirInstr>>,
    active: Vec<MirVReg>,
}

impl<'a> LinearChecker<'a> {
    fn is_const(&self, reg: MirVReg) -> bool {
        self.defs
            .get(&reg)
            .is_some_and(|defs| is_const_all(defs, reg).is_some())
    }

    fn check(&mut self, reg: MirVReg) -> bool {
        if self.active.contains(&reg) {
            return true;
        }
        let Some(defs) = self.defs.get(&reg).cloned() else {
            return false;
        };
        if self.is_const(reg) {
            return true;
        }
        self.active.push(reg);
        let result = defs.iter().all(|instr| self.check_instr(reg, instr));
        self.active.pop();
        result
    }

    fn check_instr(&mut self, reg: MirVReg, instr: &'a MirInstr) -> bool {
        match instr {
            MirInstr::Const { dest, .. } if *dest == reg => true,
            MirInstr::Copy { dest, source } if *dest == reg => self.check(*source),
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } if *dest == reg => self.check_binary(reg, *op, *left, *right),
            _ => false,
        }
    }

    fn check_operand(&mut self, reg: MirVReg, operand: MirVReg) -> bool {
        if operand == reg {
            return true;
        }
        if self.is_const(operand) {
            return true;
        }
        self.check(operand)
    }

    fn check_binary(&mut self, reg: MirVReg, op: BinaryOp, left: MirVReg, right: MirVReg) -> bool {
        match op {
            BinaryOp::Add | BinaryOp::Subtract => {
                if left == right {
                    return self.check_operand(reg, left);
                }
                self.check_operand(reg, left) && self.check_operand(reg, right)
            }
            BinaryOp::Multiply | BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::BitAnd => {
                self.check_scaled(reg, left, right)
            }
            _ => false,
        }
    }

    fn check_scaled(&mut self, reg: MirVReg, left: MirVReg, right: MirVReg) -> bool {
        if self.is_const(right) {
            return self.check_operand(reg, left);
        }
        if self.is_const(left) {
            return self.check_operand(reg, right);
        }
        false
    }
}

pub fn index_is_grid_linear(function: &MirFunction, index: MirVReg) -> bool {
    let mut defs: HashMap<MirVReg, Vec<&MirInstr>> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                defs.entry(dest).or_default().push(instr);
            }
        }
    }
    let mut checker = LinearChecker {
        defs,
        active: Vec::new(),
    };
    if function.params.contains(&index) {
        return false;
    }
    checker.check(index)
}
