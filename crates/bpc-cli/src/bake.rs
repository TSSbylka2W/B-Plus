use crate::error::CliError;
use std::fmt::Write as _;

const MAGIC: &[u8; 4] = b"BPLW";
const HEADER: usize = 10;
const ENTRY: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Synapse {
    pub output: u8,
    pub input: u8,
    pub mask: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SparseLayer {
    pub outputs: usize,
    pub entries: Vec<Synapse>,
    pub pruned: usize,
}

pub fn parse_weights(bytes: &[u8]) -> Result<SparseLayer, CliError> {
    if bytes.len() < HEADER || &bytes[..4] != MAGIC {
        return Err(CliError::usage("weights file is not a BPLW layer"));
    }
    if bytes[4] != 1 || bytes[5] != 0 {
        return Err(CliError::usage("unsupported BPLW version"));
    }
    let outputs = usize::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    if outputs == 0 || outputs > 32 {
        return Err(CliError::usage("BPLW output lane count must be 1..=32"));
    }
    let count = usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    let expected = HEADER + count * ENTRY;
    if bytes.len() != expected {
        return Err(CliError::usage("BPLW entry table length mismatch"));
    }
    let mut entries = Vec::new();
    let mut pruned = 0;
    for index in 0..count {
        let base = HEADER + index * ENTRY;
        let output = bytes[base];
        let input = bytes[base + 1];
        let mask = bytes[base + 2];
        if usize::from(output) >= outputs || input >= 32 {
            return Err(CliError::usage("BPLW entry references an invalid lane"));
        }
        if mask == 0 {
            pruned += 1;
            continue;
        }
        entries.push(Synapse {
            output,
            input,
            mask,
        });
    }
    Ok(SparseLayer {
        outputs,
        entries,
        pruned,
    })
}

pub fn render_layer(layer: &SparseLayer) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#[plastic]");
    let _ = writeln!(
        out,
        "fn plastic_add(p: BitPlane<256>, q: BitPlane<256>) -> BitPlane<256> {{"
    );
    let _ = writeln!(out, "    return p + q");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[plastic]");
    let _ = writeln!(
        out,
        "fn layer_metal(input: BitPlane<256>) -> BitPlane<256> {{"
    );
    let _ = writeln!(out, "    let src: [32]u8 = input as [32]u8");
    let _ = writeln!(out, "    var acc_raw: [32]u8 = [0; 32]");
    let _ = writeln!(out, "    var acc: BitPlane<256> = acc_raw as BitPlane<256>");
    let _ = writeln!(out, "    var tmp: [32]u8 = [0; 32]");
    for (index, entry) in layer.entries.iter().enumerate() {
        let _ = writeln!(
            out,
            "    tmp[{}] = src[{}] & {}",
            entry.output, entry.input, entry.mask
        );
        let _ = writeln!(
            out,
            "    let part_{index}: BitPlane<256> = tmp as BitPlane<256>"
        );
        let _ = writeln!(out, "    acc = plastic_add(acc, part_{index})");
        let _ = writeln!(out, "    tmp[{}] = 0", entry.output);
    }
    let _ = writeln!(out, "    return acc");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "fn main() {{");
    let _ = writeln!(out, "    let raw: [32]u8 = [0; 32]");
    let _ = writeln!(out, "    let input: BitPlane<256> = raw as BitPlane<256>");
    let _ = writeln!(out, "    let out: [32]u8 = layer_metal(input) as [32]u8");
    let _ = writeln!(out, "    print_i64(out[0] as i64)");
    let _ = writeln!(out, "}}");
    let _ = layer.outputs;
    out
}

pub fn run_bake(input: &str, output: &str) -> Result<String, CliError> {
    let bytes = std::fs::read(input)
        .map_err(|error| CliError::io(format!("cannot read `{input}`: {error}")))?;
    let layer = parse_weights(&bytes)?;
    let source = render_layer(&layer);
    std::fs::write(output, source.as_bytes())
        .map_err(|error| CliError::io(format!("cannot write `{output}`: {error}")))?;
    Ok(format!(
        "bake: {} synapses, {} pruned zeros -> {output}\n",
        layer.entries.len(),
        layer.pruned
    ))
}

#[cfg(test)]
mod tests {
    use super::{parse_weights, render_layer};
    use crate::args::{Command, parse};

    fn sample(mask: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"BPLW");
        bytes.push(1);
        bytes.push(0);
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&[0, 1, 7, 0]);
        bytes.extend_from_slice(&[1, 2, mask, 0]);
        bytes.extend_from_slice(&[1, 3, 9, 0]);
        bytes
    }

    #[test]
    fn prunes_zero_masks_and_renders_plastic_calls() {
        let Ok(layer) = parse_weights(&sample(0)) else {
            panic!("sample must parse");
        };
        assert_eq!(layer.entries.len(), 2);
        assert_eq!(layer.pruned, 1);
        let source = render_layer(&layer);
        assert!(source.contains("plastic_add(acc, part_1)"));
        assert!(source.contains("tmp[1] = src[3] & 9"));
        assert!(!source.contains("src[2] & 0"));
    }

    #[test]
    fn rejects_bad_magic_and_length() {
        assert!(parse_weights(b"NOPE").is_err());
        let mut bytes = sample(5);
        bytes.pop();
        assert!(parse_weights(&bytes).is_err());
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn parses_bake_cli() {
        assert_eq!(
            parse(args(&["bake", "weights.bin", "-o", "layer.bplus"])),
            Ok(Command::Bake {
                input: "weights.bin".to_owned(),
                output: "layer.bplus".to_owned()
            })
        );
        assert_eq!(
            parse(args(&["bake", "weights.bin"])),
            Ok(Command::Bake {
                input: "weights.bin".to_owned(),
                output: "layer_metal.bplus".to_owned()
            })
        );
        assert!(parse(args(&["bake"])).is_err());
        assert!(parse(args(&["bake", "a.bin", "--bogus"])).is_err());
        assert!(parse(args(&["bake", "a.bin", "b.bin"])).is_err());
    }
}
