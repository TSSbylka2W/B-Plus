use crate::x64::Assembler;

pub const DESCRIPTOR_SIZE: u32 = 40;

pub fn emit(asm: &mut Assembler, entries: &[(String, usize)], module: &str) -> (usize, u32) {
    let mut sorted: Vec<&(String, usize)> = entries.iter().collect();
    sorted.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
    let descriptor = asm.label();
    let functions = asm.label();
    let names = asm.label();
    let ordinals = asm.label();
    let module_name = asm.label();
    let name_labels: Vec<usize> = sorted.iter().map(|_| asm.label()).collect();
    let count = u32::try_from(sorted.len()).unwrap_or(0);
    asm.bind(descriptor);
    asm.data(&[0; 12]);
    asm.address32(module_name);
    asm.data(&1_u32.to_le_bytes());
    asm.data(&count.to_le_bytes());
    asm.data(&count.to_le_bytes());
    asm.address32(functions);
    asm.address32(names);
    asm.address32(ordinals);
    asm.bind(functions);
    for (_, label) in &sorted {
        asm.address32(*label);
    }
    asm.bind(names);
    for label in &name_labels {
        asm.address32(*label);
    }
    asm.bind(ordinals);
    for index in 0..sorted.len() {
        let ordinal = u16::try_from(index).unwrap_or(0);
        asm.data(&ordinal.to_le_bytes());
    }
    for (label, (name, _)) in name_labels.iter().zip(sorted.iter()) {
        asm.bind(*label);
        asm.data(name.as_bytes());
        asm.data(&[0]);
    }
    asm.bind(module_name);
    asm.data(module.as_bytes());
    asm.data(&[0]);
    (descriptor, DESCRIPTOR_SIZE)
}
