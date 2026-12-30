use crate::{NeuroError, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

pub const BRAIN_MAGIC: [u8; 8] = *b"B7DBRAIN";
pub const BRAIN_VERSION: u32 = 1;
const MAX_NAME_BYTES: usize = 4096;
const MAX_DIMS: usize = 16;
const MAX_TENSORS: usize = 1_000_000;
const MAX_VOCAB_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOKEN_BYTES: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct BrainEntry {
    pub name: String,
    pub dims: Vec<u64>,
    pub kind: u32,
    pub rows: u64,
    pub cols: u64,
    pub total_weights: u64,
    pub kept_synapses: u64,
    pub threshold: f32,
    pub checksum: u64,
    pub data_offset: u64,
    pub data_len: u64,
}

#[derive(Clone, Debug)]
pub struct BrainHeader {
    pub tensor_count: u32,
    pub vocab_tokens: u32,
    pub source_merges: u32,
    pub total_params: u64,
    pub total_kept_synapses: u64,
    pub total_active_tiles: u64,
    pub total_active_weights: u64,
    pub total_stored_bytes: u64,
    pub cal_rust_compiler: u32,
    pub cal_std_bplus: u32,
    pub cal_rust_src: u32,
    pub cal_terminal: u32,
    pub cov_windows: u32,
    pub cov_linux: u32,
    pub cov_macos: u32,
    pub cov_common: u32,
    pub vocab_offset: u64,
    pub vocab_len: u64,
    pub merges_offset: u64,
    pub merges_len: u64,
    pub entries: Vec<BrainEntry>,
}

fn io_error(error: &std::io::Error) -> NeuroError {
    NeuroError::Io(error.to_string())
}

fn write_u32(out: &mut impl Write, value: u32) -> Result<()> {
    out.write_all(&value.to_le_bytes())
        .map_err(|error| io_error(&error))
}

fn write_u64(out: &mut impl Write, value: u64) -> Result<()> {
    out.write_all(&value.to_le_bytes())
        .map_err(|error| io_error(&error))
}

fn read_u32(file: &mut impl Read) -> Result<u32> {
    let mut bytes = [0_u8; 4];
    file.read_exact(&mut bytes)
        .map_err(|error| io_error(&error))?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(file: &mut impl Read) -> Result<u64> {
    let mut bytes = [0_u8; 8];
    file.read_exact(&mut bytes)
        .map_err(|error| io_error(&error))?;
    Ok(u64::from_le_bytes(bytes))
}

fn read_f32(file: &mut impl Read) -> Result<f32> {
    let mut bytes = [0_u8; 4];
    file.read_exact(&mut bytes)
        .map_err(|error| io_error(&error))?;
    Ok(f32::from_le_bytes(bytes))
}

fn write_bytes(out: &mut impl Write, bytes: &[u8]) -> Result<()> {
    let length =
        u32::try_from(bytes.len()).map_err(|_| NeuroError::Format("blob too large".to_owned()))?;
    write_u32(out, length)?;
    out.write_all(bytes).map_err(|error| io_error(&error))
}

fn read_bytes(file: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    let length = usize::try_from(read_u32(file)?)
        .map_err(|_| NeuroError::Format("blob length overflow".to_owned()))?;
    if length > limit {
        return Err(NeuroError::Format(format!(
            "blob length {length} exceeds limit {limit}"
        )));
    }
    let mut bytes = vec![0_u8; length];
    file.read_exact(&mut bytes)
        .map_err(|error| io_error(&error))?;
    Ok(bytes)
}

fn write_entry(out: &mut impl Write, entry: &BrainEntry) -> Result<()> {
    write_bytes(out, entry.name.as_bytes())?;
    let dim_count = u32::try_from(entry.dims.len())
        .map_err(|_| NeuroError::Format("too many dims".to_owned()))?;
    write_u32(out, dim_count)?;
    for dim in &entry.dims {
        write_u64(out, *dim)?;
    }
    write_u32(out, entry.kind)?;
    write_u64(out, entry.rows)?;
    write_u64(out, entry.cols)?;
    write_u64(out, entry.total_weights)?;
    write_u64(out, entry.kept_synapses)?;
    out.write_all(&entry.threshold.to_le_bytes())
        .map_err(|error| io_error(&error))?;
    write_u64(out, entry.checksum)?;
    write_u64(out, entry.data_offset)?;
    write_u64(out, entry.data_len)
}

fn read_entry(file: &mut impl Read) -> Result<BrainEntry> {
    let name_bytes = read_bytes(file, MAX_NAME_BYTES)?;
    let name =
        String::from_utf8(name_bytes).map_err(|error| NeuroError::Format(error.to_string()))?;
    let dim_count = usize::try_from(read_u32(file)?)
        .map_err(|_| NeuroError::Format("bad dim count".to_owned()))?;
    if dim_count == 0 || dim_count > MAX_DIMS {
        return Err(NeuroError::Format(
            "dimension count out of range".to_owned(),
        ));
    }
    let mut dims = Vec::with_capacity(dim_count);
    for _ in 0..dim_count {
        dims.push(read_u64(file)?);
    }
    Ok(BrainEntry {
        name,
        dims,
        kind: read_u32(file)?,
        rows: read_u64(file)?,
        cols: read_u64(file)?,
        total_weights: read_u64(file)?,
        kept_synapses: read_u64(file)?,
        threshold: read_f32(file)?,
        checksum: read_u64(file)?,
        data_offset: read_u64(file)?,
        data_len: read_u64(file)?,
    })
}

pub fn write_header(out: &mut impl Write, header: &BrainHeader) -> Result<()> {
    out.write_all(&BRAIN_MAGIC)
        .map_err(|error| io_error(&error))?;
    write_u32(out, BRAIN_VERSION)?;
    write_u32(out, 0)?;
    write_u32(out, header.tensor_count)?;
    write_u32(out, header.vocab_tokens)?;
    write_u32(out, header.source_merges)?;
    write_u64(out, header.total_params)?;
    write_u64(out, header.total_kept_synapses)?;
    write_u64(out, header.total_active_tiles)?;
    write_u64(out, header.total_active_weights)?;
    write_u64(out, header.total_stored_bytes)?;
    for value in [
        header.cal_rust_compiler,
        header.cal_std_bplus,
        header.cal_rust_src,
        header.cal_terminal,
        header.cov_windows,
        header.cov_linux,
        header.cov_macos,
        header.cov_common,
    ] {
        write_u32(out, value)?;
    }
    write_u64(out, header.vocab_offset)?;
    write_u64(out, header.vocab_len)?;
    write_u64(out, header.merges_offset)?;
    write_u64(out, header.merges_len)?;
    for entry in &header.entries {
        write_entry(out, entry)?;
    }
    Ok(())
}

pub fn header_size(header: &BrainHeader) -> Result<u64> {
    let mut buffer = Vec::new();
    write_header(&mut buffer, header)?;
    Ok(crate::usize_to_u64(buffer.len()))
}

pub fn read_header(file: &mut File) -> Result<BrainHeader> {
    file.seek(SeekFrom::Start(0))
        .map_err(|error| io_error(&error))?;
    let mut magic = [0_u8; 8];
    file.read_exact(&mut magic)
        .map_err(|error| io_error(&error))?;
    if magic != BRAIN_MAGIC {
        return Err(NeuroError::Format("not a B7DBRAIN file".to_owned()));
    }
    if read_u32(file)? != BRAIN_VERSION {
        return Err(NeuroError::Format("unsupported brain version".to_owned()));
    }
    let _flags = read_u32(file)?;
    let tensor_count = usize::try_from(read_u32(file)?)
        .map_err(|_| NeuroError::Format("bad tensor count".to_owned()))?;
    if tensor_count > MAX_TENSORS {
        return Err(NeuroError::Format("tensor count out of range".to_owned()));
    }
    let vocab_tokens = read_u32(file)?;
    let source_merges = read_u32(file)?;
    let total_params = read_u64(file)?;
    let total_kept_synapses = read_u64(file)?;
    let total_active_tiles = read_u64(file)?;
    let total_active_weights = read_u64(file)?;
    let total_stored_bytes = read_u64(file)?;
    let mut calibration = [0_u32; 8];
    for value in &mut calibration {
        *value = read_u32(file)?;
    }
    let vocab_offset = read_u64(file)?;
    let vocab_len = read_u64(file)?;
    let merges_offset = read_u64(file)?;
    let merges_len = read_u64(file)?;
    let mut entries = Vec::with_capacity(tensor_count.min(1024));
    for _ in 0..tensor_count {
        entries.push(read_entry(file)?);
    }
    Ok(BrainHeader {
        tensor_count: u32::try_from(tensor_count).unwrap_or(u32::MAX),
        vocab_tokens,
        source_merges,
        total_params,
        total_kept_synapses,
        total_active_tiles,
        total_active_weights,
        total_stored_bytes,
        cal_rust_compiler: calibration[0],
        cal_std_bplus: calibration[1],
        cal_rust_src: calibration[2],
        cal_terminal: calibration[3],
        cov_windows: calibration[4],
        cov_linux: calibration[5],
        cov_macos: calibration[6],
        cov_common: calibration[7],
        vocab_offset,
        vocab_len,
        merges_offset,
        merges_len,
        entries,
    })
}

pub fn write_vocab(out: &mut impl Write, tokens: &[String]) -> Result<()> {
    write_u32(
        out,
        u32::try_from(tokens.len())
            .map_err(|_| NeuroError::Format("too many vocab tokens".to_owned()))?,
    )?;
    for token in tokens {
        write_bytes(out, token.as_bytes())?;
    }
    Ok(())
}
mod brain_header_ext1;
pub use self::brain_header_ext1::*;
