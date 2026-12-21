use crate::emit_fn::FnEmitter;
use crate::support::{DOUBLE, I64, PTR, pointer_type};
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};

const BSWAP_I16: &str = "declare i16 @llvm.bswap.i16(i16)";
const BSWAP_I32: &str = "declare i32 @llvm.bswap.i32(i32)";
const BSWAP_I64: &str = "declare i64 @llvm.bswap.i64(i64)";
const PREFETCH_DECL: &str = "declare void @llvm.prefetch.p0(ptr, i32, i32, i32)";

impl FnEmitter<'_> {
    pub fn emit_prefetch(&mut self, address: MirVReg, locality: u8) {
        self.module
            .require_intrinsic("llvm.prefetch.p0", PREFETCH_DECL);
        let pointer = self.load_ptr(address);
        self.push(format!(
            "  call void @llvm.prefetch.p0(ptr {pointer}, i32 0, i32 {locality}, i32 1)"
        ));
    }

    pub fn emit_load_typed(&mut self, dest: MirVReg, address: MirVReg, ty: &Ty, allow_range: bool) {
        let pointer = self.load_ptr(address);
        let alias = self.alias_metadata(address);
        match ty {
            Ty::Bool => {
                let range = self.module.bool_range_node();
                let raw = self.fresh();
                self.push(format!(
                    "  {raw} = load i8, ptr {pointer}, align 1{alias}, !range !{range}"
                ));
                let wide = self.fresh();
                self.push(format!("  {wide} = zext i8 {raw} to i64"));
                self.store_reg_typed(dest, wide, I64);
            }
            Ty::Int(IntKind::I8) => {
                self.load_extended(dest, &pointer, &alias, "i8", "sext");
            }
            Ty::Int(IntKind::U8) => {
                self.load_extended(dest, &pointer, &alias, "i8", "zext");
            }
            Ty::Int(IntKind::I16) => {
                self.load_extended(dest, &pointer, &alias, "i16", "sext");
            }
            Ty::Int(IntKind::U16) => {
                self.load_extended(dest, &pointer, &alias, "i16", "zext");
            }
            Ty::Int(IntKind::I32) => {
                self.load_extended(dest, &pointer, &alias, "i32", "sext");
            }
            Ty::Int(IntKind::U32) => {
                self.load_extended(dest, &pointer, &alias, "i32", "zext");
            }
            Ty::Int(IntKind::BeU16) => {
                self.load_big(dest, &pointer, &alias, "i16");
            }
            Ty::Int(IntKind::BeU32) => {
                self.load_big(dest, &pointer, &alias, "i32");
            }
            Ty::Int(IntKind::BeU64) => {
                self.module.require_intrinsic("llvm.bswap.i64", BSWAP_I64);
                let raw = self.fresh();
                self.push(format!("  {raw} = load i64, ptr {pointer}, align 1{alias}"));
                let swapped = self.fresh();
                self.push(format!("  {swapped} = call i64 @llvm.bswap.i64(i64 {raw})"));
                self.store_reg_typed(dest, swapped, I64);
            }
            Ty::Int(IntKind::I64 | IntKind::U64) => {
                let range = if allow_range {
                    self.dest_range_meta(dest)
                } else {
                    String::new()
                };
                let raw = self.fresh();
                self.push(format!(
                    "  {raw} = load i64, ptr {pointer}, align 1{alias}{range}"
                ));
                self.store_reg_typed(dest, raw, I64);
            }
            Ty::F32 => {
                let raw = self.fresh();
                self.push(format!(
                    "  {raw} = load float, ptr {pointer}, align 1{alias}"
                ));
                let wide = self.fresh();
                self.push(format!("  {wide} = fpext float {raw} to double"));
                self.store_reg_typed(dest, wide, DOUBLE);
            }
            Ty::F64 => {
                let raw = self.fresh();
                self.push(format!(
                    "  {raw} = load double, ptr {pointer}, align 1{alias}"
                ));
                self.store_reg_typed(dest, raw, DOUBLE);
            }
            _ if pointer_type(ty) => {
                let raw = self.fresh();
                self.push(format!("  {raw} = load ptr, ptr {pointer}, align 1{alias}"));
                self.store_reg_typed(dest, raw, PTR);
            }
            _ => {
                let destination_type = self.vtype(dest);
                let raw = self.fresh();
                if destination_type == PTR {
                    self.push(format!("  {raw} = load ptr, ptr {pointer}, align 1{alias}"));
                    self.store_reg_typed(dest, raw, PTR);
                } else if destination_type == DOUBLE {
                    self.push(format!(
                        "  {raw} = load double, ptr {pointer}, align 1{alias}"
                    ));
                    self.store_reg_typed(dest, raw, DOUBLE);
                } else {
                    self.push(format!("  {raw} = load i64, ptr {pointer}, align 1{alias}"));
                    self.store_reg_typed(dest, raw, I64);
                }
            }
        }
    }

    fn load_extended(
        &mut self,
        dest: MirVReg,
        pointer: &str,
        alias: &str,
        width: &str,
        extension: &str,
    ) {
        let raw = self.fresh();
        self.push(format!(
            "  {raw} = load {width}, ptr {pointer}, align 1{alias}"
        ));
        let wide = self.fresh();
        self.push(format!("  {wide} = {extension} {width} {raw} to i64"));
        self.store_reg_typed(dest, wide, I64);
    }

    fn load_big(&mut self, dest: MirVReg, pointer: &str, alias: &str, width: &str) {
        if width == "i16" {
            self.module.require_intrinsic("llvm.bswap.i16", BSWAP_I16);
        } else {
            self.module.require_intrinsic("llvm.bswap.i32", BSWAP_I32);
        }
        let raw = self.fresh();
        self.push(format!(
            "  {raw} = load {width}, ptr {pointer}, align 1{alias}"
        ));
        let suffix = if width == "i16" { "i16" } else { "i32" };
        let swapped = self.fresh();
        self.push(format!(
            "  {swapped} = call {suffix} @llvm.bswap.{suffix}({suffix} {raw})"
        ));
        let wide = self.fresh();
        self.push(format!("  {wide} = zext {suffix} {swapped} to i64"));
        self.store_reg_typed(dest, wide, I64);
    }

    pub fn emit_store_typed(&mut self, address: MirVReg, value: MirVReg, ty: &Ty) {
        let pointer = self.load_ptr(address);
        let alias = self.alias_metadata(address);
        match ty {
            Ty::Bool | Ty::Int(IntKind::I8 | IntKind::U8) => {
                self.store_narrow(&pointer, &alias, value, "i8");
            }
            Ty::Int(IntKind::I16 | IntKind::U16) => {
                self.store_narrow(&pointer, &alias, value, "i16");
            }
            Ty::Int(IntKind::I32 | IntKind::U32) => {
                self.store_narrow(&pointer, &alias, value, "i32");
            }
            Ty::Int(IntKind::BeU16) => {
                self.store_big(&pointer, &alias, value, "i16", "llvm.bswap.i16", BSWAP_I16);
            }
            Ty::Int(IntKind::BeU32) => {
                self.store_big(&pointer, &alias, value, "i32", "llvm.bswap.i32", BSWAP_I32);
            }
            Ty::Int(IntKind::BeU64) => {
                self.module.require_intrinsic("llvm.bswap.i64", BSWAP_I64);
                let raw = self.load_i64(value);
                let swapped = self.fresh();
                self.push(format!("  {swapped} = call i64 @llvm.bswap.i64(i64 {raw})"));
                self.push(format!(
                    "  store i64 {swapped}, ptr {pointer}, align 1{alias}"
                ));
            }
            Ty::Int(IntKind::I64 | IntKind::U64) => {
                let raw = self.load_i64(value);
                self.push(format!("  store i64 {raw}, ptr {pointer}, align 1{alias}"));
            }
            Ty::F32 => {
                let raw = self.load_double(value);
                let narrowed = self.fresh();
                self.push(format!("  {narrowed} = fptrunc double {raw} to float"));
                self.push(format!(
                    "  store float {narrowed}, ptr {pointer}, align 1{alias}"
                ));
            }
            Ty::F64 => {
                let raw = self.load_double(value);
                self.push(format!(
                    "  store double {raw}, ptr {pointer}, align 1{alias}"
                ));
            }
            _ if pointer_type(ty) => {
                let raw = self.load_ptr(value);
                self.push(format!("  store ptr {raw}, ptr {pointer}, align 1{alias}"));
            }
            _ => {
                let value_type = self.vtype(value);
                if value_type == PTR {
                    let raw = self.load_ptr(value);
                    self.push(format!("  store ptr {raw}, ptr {pointer}, align 1{alias}"));
                } else if value_type == DOUBLE {
                    let raw = self.load_double(value);
                    self.push(format!(
                        "  store double {raw}, ptr {pointer}, align 1{alias}"
                    ));
                } else {
                    let raw = self.load_i64(value);
                    self.push(format!("  store i64 {raw}, ptr {pointer}, align 1{alias}"));
                }
            }
        }
    }

    fn store_narrow(&mut self, pointer: &str, alias: &str, value: MirVReg, width: &str) {
        let raw = self.load_i64(value);
        let narrowed = self.fresh();
        self.push(format!("  {narrowed} = trunc i64 {raw} to {width}"));
        self.push(format!(
            "  store {width} {narrowed}, ptr {pointer}, align 1{alias}"
        ));
    }

    fn store_big(
        &mut self,
        pointer: &str,
        alias: &str,
        value: MirVReg,
        width: &str,
        intrinsic: &'static str,
        declaration: &'static str,
    ) {
        self.module.require_intrinsic(intrinsic, declaration);
        let raw = self.load_i64(value);
        let narrowed = self.fresh();
        let swapped = self.fresh();
        self.push(format!("  {narrowed} = trunc i64 {raw} to {width}"));
        self.push(format!(
            "  {swapped} = call {width} @{intrinsic}({width} {narrowed})"
        ));
        self.push(format!(
            "  store {width} {swapped}, ptr {pointer}, align 1{alias}"
        ));
    }
}
