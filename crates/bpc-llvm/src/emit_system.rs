use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::runtime::runtime_name;
use crate::support::I64;
use bpc_hir::BuiltinFunction;
use bpc_mir::MirVReg;

const STRLEN_DECL: &str = "declare i64 @bpc_c_strlen(ptr)";

pub fn declaration(kind: BuiltinFunction) -> &'static str {
    match kind {
        BuiltinFunction::AppendFile => "declare i32 @bpc_rt_append_file(ptr, i64, ptr, i64)",
        BuiltinFunction::MmapOpen => "declare ptr @bpc_rt_mmap_open(ptr, i64, ptr)",
        BuiltinFunction::MmapClose => "declare void @bpc_rt_mmap_close(ptr, i64)",
        BuiltinFunction::BspRun => "declare void @bpc_rt_bsp_run(i64, i64, ptr, ptr)",
        BuiltinFunction::AvailableParallelism => "declare i64 @bpc_rt_available_parallelism()",
        BuiltinFunction::ParallelBatch => {
            "declare i64 @bpc_rt_parallel_batch(i64, i64, ptr, i64, ptr)"
        }
        BuiltinFunction::HybridStart => "declare i64 @bpc_rt_hybrid_start(ptr, i64, ptr, ptr, i64)",
        BuiltinFunction::HybridFinish => "declare i64 @bpc_rt_hybrid_finish(i64, ptr)",
        _ => "",
    }
}

pub fn require(module: &mut crate::context::Module, kind: BuiltinFunction) {
    module.require_extern(kind.name(), declaration(kind));
}

impl FnEmitter<'_> {
    pub fn emit_system_builtin_call(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
        kind: BuiltinFunction,
    ) -> Result<(), LlvmError> {
        self.module.require_extern(kind.name(), declaration(kind));
        match kind {
            BuiltinFunction::AppendFile => self.emit_append(dest, args),
            BuiltinFunction::MmapOpen => self.emit_mmap_open(dest, args),
            BuiltinFunction::MmapClose => self.emit_mmap_close(dest, args),
            BuiltinFunction::BspRun => self.emit_bsp_run(dest, args),
            BuiltinFunction::AvailableParallelism => {
                self.emit_available_parallelism(dest);
                Ok(())
            }
            BuiltinFunction::ParallelBatch => self.emit_parallel_batch(dest, args),
            BuiltinFunction::HybridStart => self.emit_hybrid_start(dest, args),
            BuiltinFunction::HybridFinish => self.emit_hybrid_finish(dest, args),
            _ => Err(LlvmError::new(format!(
                "LLVM backend does not support system builtin `{}`",
                kind.name()
            ))),
        }
    }

    fn system_arity(
        kind: BuiltinFunction,
        args: &[MirVReg],
        expected: usize,
    ) -> Result<(), LlvmError> {
        if args.len() == expected {
            Ok(())
        } else {
            Err(LlvmError::new(format!(
                "builtin `{}` expects {expected} arguments, got {}",
                kind.name(),
                args.len()
            )))
        }
    }

    fn strlen_value(&mut self, pointer: &str) -> String {
        self.module.require_extern("bpc_c_strlen", STRLEN_DECL);
        let length = self.fresh();
        self.push(format!(
            "  {length} = call i64 @bpc_c_strlen(ptr {pointer})"
        ));
        length
    }

    fn store_void_result(&mut self, dest: Option<MirVReg>) {
        if let Some(dest) = dest {
            self.store_reg_typed(dest, "0".to_owned(), I64);
        }
    }

    fn emit_append(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::AppendFile, args, 2)?;
        let path = self.load_ptr(args[0]);
        let data = self.load_ptr(args[1]);
        let path_len = self.strlen_value(&path);
        let data_len = self.strlen_value(&data);
        let name = runtime_name(BuiltinFunction::AppendFile);
        let result = self.fresh();
        self.push(format!(
            "  {result} = call i32 {name}(ptr {path}, i64 {path_len}, ptr {data}, i64 {data_len})"
        ));
        if let Some(dest) = dest {
            let widened = self.fresh();
            self.push(format!("  {widened} = sext i32 {result} to i64"));
            self.store_reg_typed(dest, widened, I64);
        }
        Ok(())
    }

    fn emit_mmap_open(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::MmapOpen, args, 2)?;
        let path = self.load_ptr(args[0]);
        let out_len = self.load_ptr(args[1]);
        let path_len = self.strlen_value(&path);
        let name = runtime_name(BuiltinFunction::MmapOpen);
        let mapped = self.fresh();
        self.push(format!(
            "  {mapped} = call ptr {name}(ptr {path}, i64 {path_len}, ptr {out_len})"
        ));
        if let Some(dest) = dest {
            let integer = self.fresh();
            self.push(format!("  {integer} = ptrtoint ptr {mapped} to i64"));
            self.store_reg_typed(dest, integer, I64);
        }
        Ok(())
    }

    fn emit_mmap_close(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::MmapClose, args, 2)?;
        let pointer = self.load_ptr(args[0]);
        let length = self.load_i64(args[1]);
        let name = runtime_name(BuiltinFunction::MmapClose);
        self.push(format!("  call void {name}(ptr {pointer}, i64 {length})"));
        self.store_void_result(dest);
        Ok(())
    }

    fn emit_available_parallelism(&mut self, dest: Option<MirVReg>) {
        let name = runtime_name(BuiltinFunction::AvailableParallelism);
        let result = self.fresh();
        self.push(format!("  {result} = call i64 {name}()"));
        if let Some(dest) = dest {
            self.store_reg_typed(dest, result, I64);
        }
    }

    fn emit_parallel_batch(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::ParallelBatch, args, 5)?;
        let count = self.load_i64(args[0]);
        let workers = self.load_i64(args[1]);
        let shared = self.load_ptr(args[2]);
        let scratch_bytes = self.load_i64(args[3]);
        let step = self.load_ptr(args[4]);
        let name = runtime_name(BuiltinFunction::ParallelBatch);
        let result = self.fresh();
        self.push(format!(
            "  {result} = call i64 {name}(i64 {count}, i64 {workers}, ptr {shared}, i64 {scratch_bytes}, ptr {step})"
        ));
        if let Some(dest) = dest {
            self.store_reg_typed(dest, result, I64);
        }
        Ok(())
    }

    fn emit_hybrid_start(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::HybridStart, args, 5)?;
        let ptx = self.load_ptr(args[0]);
        let ptx_len = self.load_i64(args[1]);
        let src = self.load_ptr(args[2]);
        let dst_ptr = self.load_ptr(args[3]);
        let gpu_count = self.load_i64(args[4]);
        let name = runtime_name(BuiltinFunction::HybridStart);
        let result = self.fresh();
        self.push(format!(
            "  {result} = call i64 {name}(ptr {ptx}, i64 {ptx_len}, ptr {src}, ptr {dst_ptr}, i64 {gpu_count})"
        ));
        if let Some(dest) = dest {
            self.store_reg_typed(dest, result, I64);
        }
        Ok(())
    }

    fn emit_hybrid_finish(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::HybridFinish, args, 2)?;
        let handle = self.load_i64(args[0]);
        let dst_ptr = self.load_ptr(args[1]);
        let name = runtime_name(BuiltinFunction::HybridFinish);
        let result = self.fresh();
        self.push(format!(
            "  {result} = call i64 {name}(i64 {handle}, ptr {dst_ptr})"
        ));
        if let Some(dest) = dest {
            self.store_reg_typed(dest, result, I64);
        }
        Ok(())
    }

    fn emit_bsp_run(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), LlvmError> {
        Self::system_arity(BuiltinFunction::BspRun, args, 4)?;
        let workers = self.load_i64(args[0]);
        let ticks = self.load_i64(args[1]);
        let context = self.load_ptr(args[2]);
        let step = self.load_ptr(args[3]);
        let name = runtime_name(BuiltinFunction::BspRun);
        self.push(format!(
            "  call void {name}(i64 {workers}, i64 {ticks}, ptr {context}, ptr {step})"
        ));
        self.store_void_result(dest);
        Ok(())
    }
}
