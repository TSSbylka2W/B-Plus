use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::{
    CAP_FLOAT16, CAP_FLOAT64, CAP_INT8, CAP_INT16, CAP_INT64, CAP_STORAGE_BUFFER_8,
    CAP_STORAGE_BUFFER_16, DECORATION_ARRAY_STRIDE, DECORATION_BLOCK, DECORATION_OFFSET,
    OP_CONSTANT, OP_CONSTANT_NULL, OP_EXT_INST, OP_TYPE_ARRAY, OP_TYPE_BOOL, OP_TYPE_FLOAT,
    OP_TYPE_FUNCTION, OP_TYPE_INT, OP_TYPE_POINTER, OP_TYPE_RUNTIME_ARRAY, OP_TYPE_STRUCT,
    OP_TYPE_VECTOR, OP_TYPE_VOID,
};
use std::collections::HashMap;

pub struct TypeTable {
    void: Option<u32>,
    bool_ty: Option<u32>,
    ints: HashMap<(u32, bool), u32>,
    floats: HashMap<u32, u32>,
    vectors: HashMap<(u32, u32), u32>,
    pointers: HashMap<(u32, u32), u32>,
    arrays: HashMap<(u32, u32), u32>,
    fixed_arrays: HashMap<(u32, u32), u32>,
    fn_ty: Option<u32>,
    const_ints: HashMap<(u32, u64), u32>,
    const_floats: HashMap<(u32, u64), u32>,
    glsl: Option<u32>,
}

impl Default for TypeTable {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeTable {
    pub fn new() -> Self {
        Self {
            void: None,
            bool_ty: None,
            ints: HashMap::new(),
            floats: HashMap::new(),
            vectors: HashMap::new(),
            pointers: HashMap::new(),
            arrays: HashMap::new(),
            fixed_arrays: HashMap::new(),
            fn_ty: None,
            const_ints: HashMap::new(),
            const_floats: HashMap::new(),
            glsl: None,
        }
    }

    pub fn void(&mut self, em: &mut Emitter) -> u32 {
        if let Some(id) = self.void {
            return id;
        }
        let id = em.id();
        em.type_inst(OP_TYPE_VOID, &[id]);
        self.void = Some(id);
        id
    }

    pub fn bool_ty(&mut self, em: &mut Emitter) -> u32 {
        if let Some(id) = self.bool_ty {
            return id;
        }
        let id = em.id();
        em.type_inst(OP_TYPE_BOOL, &[id]);
        self.bool_ty = Some(id);
        id
    }

    pub fn int(&mut self, em: &mut Emitter, width: u32, signed: bool) -> u32 {
        if let Some(id) = self.ints.get(&(width, signed)) {
            return *id;
        }
        match width {
            8 => em.capability(CAP_INT8),
            16 => em.capability(CAP_INT16),
            64 => em.capability(CAP_INT64),
            _ => {}
        }
        let id = em.id();
        let signed_flag = u32::from(signed);
        em.type_inst(OP_TYPE_INT, &[id, width, signed_flag]);
        self.ints.insert((width, signed), id);
        id
    }

    pub fn float(&mut self, em: &mut Emitter, width: u32) -> u32 {
        if let Some(id) = self.floats.get(&width) {
            return *id;
        }
        match width {
            16 => em.capability(CAP_FLOAT16),
            64 => em.capability(CAP_FLOAT64),
            _ => {}
        }
        let id = em.id();
        em.type_inst(OP_TYPE_FLOAT, &[id, width]);
        self.floats.insert(width, id);
        id
    }

    pub fn vector(&mut self, em: &mut Emitter, component: u32, count: u32) -> u32 {
        if let Some(id) = self.vectors.get(&(component, count)) {
            return *id;
        }
        let id = em.id();
        em.type_inst(OP_TYPE_VECTOR, &[id, component, count]);
        self.vectors.insert((component, count), id);
        id
    }

    pub fn pointer(&mut self, em: &mut Emitter, storage: u32, pointee: u32) -> u32 {
        if let Some(id) = self.pointers.get(&(storage, pointee)) {
            return *id;
        }
        let id = em.id();
        em.type_inst(OP_TYPE_POINTER, &[id, storage, pointee]);
        self.pointers.insert((storage, pointee), id);
        id
    }

    pub fn runtime_array(&mut self, em: &mut Emitter, element: u32, stride: u32) -> u32 {
        if let Some(id) = self.arrays.get(&(element, stride)) {
            return *id;
        }
        let id = em.id();
        em.type_inst(OP_TYPE_RUNTIME_ARRAY, &[id, element]);
        em.decorate(id, DECORATION_ARRAY_STRIDE, &[stride]);
        self.arrays.insert((element, stride), id);
        id
    }

    pub fn fixed_array(&mut self, em: &mut Emitter, element: u32, length: u32) -> u32 {
        if let Some(id) = self.fixed_arrays.get(&(element, length)) {
            return *id;
        }
        let id = em.id();
        em.type_inst(OP_TYPE_ARRAY, &[id, element, length]);
        self.fixed_arrays.insert((element, length), id);
        id
    }

    pub fn block_struct(&mut self, em: &mut Emitter, members: &[(u32, u32)]) -> u32 {
        let id = em.id();
        let mut operands = Vec::with_capacity(members.len() + 1);
        operands.push(id);
        for (ty, _) in members {
            operands.push(*ty);
        }
        em.type_inst(OP_TYPE_STRUCT, &operands);
        em.decorate(id, DECORATION_BLOCK, &[]);
        for (index, (_, offset)) in members.iter().enumerate() {
            let member = u32::try_from(index).unwrap_or(u32::MAX);
            em.member_decorate(id, member, DECORATION_OFFSET, &[*offset]);
        }
        id
    }

    pub fn ensure_storage_bits(&self, em: &mut Emitter, width: u32) {
        match width {
            8 => em.capability(CAP_STORAGE_BUFFER_8),
            16 => em.capability(CAP_STORAGE_BUFFER_16),
            _ => {}
        }
    }

    pub fn function_void(&mut self, em: &mut Emitter) -> u32 {
        if let Some(id) = self.fn_ty {
            return id;
        }
        let void = self.void(em);
        let id = em.id();
        em.type_inst(OP_TYPE_FUNCTION, &[id, void]);
        self.fn_ty = Some(id);
        id
    }

    pub fn const_int(&mut self, em: &mut Emitter, ty: u32, width: u32, bits: u64) -> u32 {
        if let Some(id) = self.const_ints.get(&(ty, bits)) {
            return *id;
        }
        let id = em.id();
        let low = u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0);
        if width > 32 {
            let high = (bits >> 32) as u32;
            em.const_inst(OP_CONSTANT, &[ty, id, low, high]);
        } else {
            em.const_inst(OP_CONSTANT, &[ty, id, low]);
        }
        self.const_ints.insert((ty, bits), id);
        id
    }

    pub fn const_u32(&mut self, em: &mut Emitter, value: u32) -> u32 {
        let ty = self.int(em, 32, false);
        self.const_int(em, ty, 32, u64::from(value))
    }

    pub fn const_f32(&mut self, em: &mut Emitter, bits: u32) -> u32 {
        let key = (32, u64::from(bits));
        if let Some(id) = self.const_floats.get(&key) {
            return *id;
        }
        let ty = self.float(em, 32);
        let id = em.id();
        em.const_inst(OP_CONSTANT, &[ty, id, bits]);
        self.const_floats.insert(key, id);
        id
    }

    pub fn const_f64(&mut self, em: &mut Emitter, bits: u64) -> u32 {
        let key = (64, bits);
        if let Some(id) = self.const_floats.get(&key) {
            return *id;
        }
        let ty = self.float(em, 64);
        let id = em.id();
        let low = u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0);
        let high = u32::try_from(bits >> 32).unwrap_or(0);
        em.const_inst(OP_CONSTANT, &[ty, id, low, high]);
        self.const_floats.insert(key, id);
        id
    }

    pub fn const_null(&mut self, em: &mut Emitter, ty: u32) -> u32 {
        let id = em.id();
        em.const_inst(OP_CONSTANT_NULL, &[ty, id]);
        id
    }

    pub fn glsl(&mut self, em: &mut Emitter) -> u32 {
        if let Some(id) = self.glsl {
            return id;
        }
        let id = em.ext_inst_import("GLSL.std.450");
        self.glsl = Some(id);
        id
    }

    pub fn ext_inst(
        &mut self,
        em: &mut Emitter,
        result_ty: u32,
        set: u32,
        instruction: u32,
        args: &[u32],
    ) -> u32 {
        let id = em.id();
        let mut operands = Vec::with_capacity(args.len() + 4);
        operands.push(result_ty);
        operands.push(id);
        operands.push(set);
        operands.push(instruction);
        operands.extend_from_slice(args);
        em.fn_inst(OP_EXT_INST, &operands);
        id
    }
}
