use crate::error::BackendError;
use crate::ptx::uni::Uni;
use bpc_hir::BuiltinFunction;
use bpc_mir::MirVReg;
use std::fmt::Write;

impl Uni<'_> {
    pub fn emit_builtin(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        match kind {
            BuiltinFunction::GpuGlobalId => self.emit_global_id(dest),
            BuiltinFunction::GpuThreadX => self.emit_special_x(dest, "%tid.x"),
            BuiltinFunction::GpuThreadY => self.emit_special_x(dest, "%tid.y"),
            BuiltinFunction::GpuThreadZ => self.emit_special_x(dest, "%tid.z"),
            BuiltinFunction::GpuBlockX => self.emit_special_x(dest, "%ctaid.x"),
            BuiltinFunction::GpuBlockY => self.emit_special_x(dest, "%ctaid.y"),
            BuiltinFunction::GpuBlockZ => self.emit_special_x(dest, "%ctaid.z"),
            BuiltinFunction::GpuBlockDimX => self.emit_special_x(dest, "%ntid.x"),
            BuiltinFunction::GpuBlockDimY => self.emit_special_x(dest, "%ntid.y"),
            BuiltinFunction::GpuBlockDimZ => self.emit_special_x(dest, "%ntid.z"),
            BuiltinFunction::GpuGridDimX => self.emit_special_x(dest, "%nctaid.x"),
            BuiltinFunction::GpuGridDimY => self.emit_special_x(dest, "%nctaid.y"),
            BuiltinFunction::GpuGridDimZ => self.emit_special_x(dest, "%nctaid.z"),
            BuiltinFunction::GpuBarrier => {
                self.out.push_str("    bar.sync 0;\n");
                Ok(())
            }
            BuiltinFunction::GpuSharedBase => self.emit_shared_base(dest),
            BuiltinFunction::GpuClock => {
                let target = self.dest_reg(dest)?;
                let _ = writeln!(self.out, "    mov.u64 {target}, %clock64;");
                Ok(())
            }
            BuiltinFunction::GpuSqrt
            | BuiltinFunction::GpuRsqrt
            | BuiltinFunction::GpuExp2
            | BuiltinFunction::GpuLog2
            | BuiltinFunction::GpuSin
            | BuiltinFunction::GpuCos
            | BuiltinFunction::GpuTanh
            | BuiltinFunction::GpuRcp
            | BuiltinFunction::GpuFloor
            | BuiltinFunction::GpuAbs => self.emit_unary_math(kind, dest, args),
            BuiltinFunction::GpuMin | BuiltinFunction::GpuMax => {
                self.emit_binary_math(kind, dest, args)
            }
            BuiltinFunction::GpuFma => self.emit_fma(dest, args),
            BuiltinFunction::GpuPopc => {
                let target = self.dest_reg(dest)?;
                let value = self.arg(args, 0)?;
                let low = self.new_r();
                let high = self.new_r();
                let total = self.new_r();
                let shifted = self.new_rd();
                let _ = writeln!(self.out, "    cvt.u32.u64 {low}, {value};");
                let _ = writeln!(self.out, "    popc.b32 {low}, {low};");
                let _ = writeln!(self.out, "    shr.u64 {shifted}, {value}, 32;");
                let _ = writeln!(self.out, "    cvt.u32.u64 {high}, {shifted};");
                let _ = writeln!(self.out, "    popc.b32 {high}, {high};");
                let _ = writeln!(self.out, "    add.u32 {total}, {low}, {high};");
                let _ = writeln!(self.out, "    cvt.u64.u32 {target}, {total};");
                Ok(())
            }
            BuiltinFunction::GpuDp4a => self.emit_dp4a(dest, args),
            BuiltinFunction::GpuAtomicAddI64 => self.emit_atomic_add_u64(dest, args),
            BuiltinFunction::GpuAtomicAddF32 => self.emit_atomic_add_f32(dest, args),
            BuiltinFunction::GpuAtomicCasI64 | BuiltinFunction::AtomicCas => {
                self.emit_atomic_cas(dest, args)
            }
            BuiltinFunction::AtomicAdd => self.emit_legacy_atomic_add(dest, args),
            BuiltinFunction::AtomicLoad => self.emit_atomic_load(dest, args),
            BuiltinFunction::AtomicStore => self.emit_atomic_store(args),
            BuiltinFunction::AtomicFence => {
                self.out.push_str("    membar.gl;\n");
                Ok(())
            }
            BuiltinFunction::ParallelBatch => self.emit_parallel_batch(dest, args),
            other => Err(BackendError::new(format!(
                "kernel `{}`: builtin {other:?} is not supported on GPU",
                self.function.name
            ))),
        }
    }

    fn emit_global_id(&mut self, dest: Option<MirVReg>) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let block = self.new_r();
        let dim = self.new_r();
        let thread = self.new_r();
        let _ = writeln!(self.out, "    mov.u32 {block}, %ctaid.x;");
        let _ = writeln!(self.out, "    mov.u32 {dim}, %ntid.x;");
        let _ = writeln!(self.out, "    mov.u32 {thread}, %tid.x;");
        let _ = writeln!(
            self.out,
            "    mad.lo.u32 {block}, {block}, {dim}, {thread};"
        );
        let _ = writeln!(self.out, "    cvt.u64.u32 {target}, {block};");
        Ok(())
    }

    fn emit_special_x(&mut self, dest: Option<MirVReg>, special: &str) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let tmp = self.new_r();
        let _ = writeln!(self.out, "    mov.u32 {tmp}, {special};");
        let _ = writeln!(self.out, "    cvt.u64.u32 {target}, {tmp};");
        Ok(())
    }

    fn emit_shared_base(&mut self, dest: Option<MirVReg>) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let tmp = self.new_r();
        let _ = writeln!(self.out, "    mov.u32 {tmp}, __gpubuf;");
        let _ = writeln!(self.out, "    cvt.u64.u32 {target}, {tmp};");
        Ok(())
    }

    fn emit_unary_math(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let value = self.arg(args, 0)?;
        let op = match kind {
            BuiltinFunction::GpuSqrt => format!("sqrt.rn.f32 {target}, {value};"),
            BuiltinFunction::GpuRsqrt => format!("rsqrt.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuExp2 => format!("ex2.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuLog2 => format!("lg2.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuSin => format!("sin.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuCos => format!("cos.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuTanh => format!("tanh.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuRcp => format!("rcp.approx.f32 {target}, {value};"),
            BuiltinFunction::GpuFloor => format!("cvt.rmi.f32.f32 {target}, {value};"),
            BuiltinFunction::GpuAbs => format!("abs.f32 {target}, {value};"),
            _ => return Err(BackendError::new("not a GPU unary math intrinsic")),
        };
        let _ = writeln!(self.out, "    {op}");
        Ok(())
    }

    fn emit_binary_math(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let left = self.arg(args, 0)?;
        let right = self.arg(args, 1)?;
        let op = if kind == BuiltinFunction::GpuMin {
            "min.f32"
        } else {
            "max.f32"
        };
        let _ = writeln!(self.out, "    {op} {target}, {left}, {right};");
        Ok(())
    }

    fn emit_fma(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let a = self.arg(args, 0)?;
        let b = self.arg(args, 1)?;
        let c = self.arg(args, 2)?;
        let _ = writeln!(self.out, "    fma.rn.f32 {target}, {a}, {b}, {c};");
        Ok(())
    }

    fn emit_dp4a(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let a64 = self.arg(args, 0)?;
        let b64 = self.arg(args, 1)?;
        let c64 = self.arg(args, 2)?;
        let a = self.new_r();
        let b = self.new_r();
        let c = self.new_r();
        let result = self.new_r();
        let _ = writeln!(self.out, "    cvt.u32.u64 {a}, {a64};");
        let _ = writeln!(self.out, "    cvt.u32.u64 {b}, {b64};");
        let _ = writeln!(self.out, "    cvt.u32.u64 {c}, {c64};");
        let _ = writeln!(self.out, "    dp4a.s32.s32 {result}, {a}, {b}, {c};");
        let _ = writeln!(self.out, "    cvt.s64.s32 {target}, {result};");
        Ok(())
    }

    fn emit_atomic_add_u64(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let address = self.arg(args, 0)?;
        let value = self.arg(args, 1)?;
        let space = self.space_of(args[0]).name();
        let _ = writeln!(
            self.out,
            "    atom.{space}.add.u64 {target}, [{address}], {value};"
        );
        Ok(())
    }

    fn emit_atomic_add_f32(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let address = self.arg(args, 0)?;
        let value = self.arg(args, 1)?;
        let space = self.space_of(args[0]).name();
        let _ = writeln!(
            self.out,
            "    atom.{space}.add.f32 {target}, [{address}], {value};"
        );
        Ok(())
    }

    fn emit_atomic_cas(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let address = self.arg(args, 0)?;
        let compare = self.arg(args, 1)?;
        let value = self.arg(args, 2)?;
        let space = self.space_of(args[0]).name();
        let _ = writeln!(
            self.out,
            "    atom.{space}.cas.b64 {target}, [{address}], {compare}, {value};"
        );
        Ok(())
    }

    fn emit_legacy_atomic_add(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        self.emit_atomic_add_u64(dest, args)
    }

    fn emit_atomic_load(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let address = self.arg(args, 0)?;
        let space = self.space_of(args[0]).name();
        let _ = writeln!(self.out, "    ld.{space}.u64 {target}, [{address}];");
        Ok(())
    }

    fn emit_atomic_store(&mut self, args: &[MirVReg]) -> Result<(), BackendError> {
        let address = self.arg(args, 0)?;
        let value = self.arg(args, 1)?;
        let space = self.space_of(args[0]).name();
        let _ = writeln!(self.out, "    st.{space}.u64 [{address}], {value};");
        Ok(())
    }
}
