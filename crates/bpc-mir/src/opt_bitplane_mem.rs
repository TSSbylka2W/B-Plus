use crate::ids::MirVReg;
use crate::ir::MirFunction;
use crate::opt_bitplane::BlockState;
use crate::opt_bitplane_sym::{Value, zero_words};
use crate::opt_bitplane_vec::slot_words;

impl BlockState {
    pub fn fresh_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    pub fn read_slot(&mut self, slot: usize) -> Value {
        if let Some(value) = self.slot_value.get(&slot) {
            return value.clone();
        }
        let value = Value::Unknown(self.fresh_id());
        self.slot_value.insert(slot, value.clone());
        self.value_slot.entry(value.clone()).or_insert(slot);
        value
    }

    pub fn forget_value(&mut self, slot: usize) {
        let Some(old) = self.slot_value.remove(&slot) else {
            return;
        };
        if self.value_slot.get(&old) != Some(&slot) {
            return;
        }
        self.value_slot.remove(&old);
        let replacement = self
            .slot_value
            .iter()
            .find_map(|(other, value)| (*value == old).then_some(*other));
        if let Some(other) = replacement {
            self.value_slot.insert(old, other);
        }
    }

    pub fn set_slot(&mut self, slot: usize, value: Value) {
        self.forget_value(slot);
        self.slot_value.insert(slot, value.clone());
        self.value_slot.entry(value).or_insert(slot);
    }

    pub fn invalidate_all(&mut self) {
        self.slot_value.clear();
        self.value_slot.clear();
    }

    pub fn redefine_pointer(&mut self, dest: MirVReg) {
        self.ptr_slot.remove(&dest);
        let stale: Vec<usize> = self
            .slot_ptr
            .iter()
            .filter_map(|(slot, &ptr)| (ptr == dest).then_some(*slot))
            .collect();
        for slot in stale {
            self.slot_ptr.remove(&slot);
            self.forget_value(slot);
        }
    }

    pub fn record_write(&mut self, address: MirVReg) {
        if let Some(&slot) = self.ptr_slot.get(&address) {
            self.forget_value(slot);
        } else {
            self.invalidate_all();
        }
    }

    pub fn record_zero(&mut self, function: &MirFunction, address: MirVReg, bytes: u64) {
        let Some(&slot) = self.ptr_slot.get(&address) else {
            self.invalidate_all();
            return;
        };
        let size = slot_bytes(function, slot);
        if size == bytes
            && let Some(words) = slot_words(size)
        {
            self.set_slot(slot, zero_words(words));
        } else {
            self.forget_value(slot);
        }
    }

    pub fn record_copy(
        &mut self,
        function: &MirFunction,
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    ) {
        let Some(&dest_slot) = self.ptr_slot.get(&dest) else {
            self.invalidate_all();
            return;
        };
        let Some(source_slot) = self.ptr_slot.get(&source).copied() else {
            self.forget_value(dest_slot);
            return;
        };
        let size = slot_bytes(function, dest_slot);
        let valid = source_slot == dest_slot
            || (slot_bytes(function, source_slot) == size && size == bytes);
        if valid {
            let value = self.read_slot(source_slot);
            self.set_slot(dest_slot, value);
        } else {
            self.forget_value(dest_slot);
        }
    }
}

fn slot_bytes(function: &MirFunction, slot: usize) -> u64 {
    function
        .slots
        .get(slot)
        .map_or(0, |entry| u64::from(entry.bytes))
}
