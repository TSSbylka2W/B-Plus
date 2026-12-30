use crate::braid::BraidMatrix;
use crate::brain_header::BrainEntry;
use crate::checksum::checksum64;
use crate::sparse_tile::{ActiveTile, SparseTernaryMatrix, SparseTileMask, TILE_WEIGHTS};
use crate::spike7d::{AXES, BitPlane256, PLANE_WORDS, SpikeState7D};
use crate::ternary::PackedTernary;
use crate::transplant::TransplantedMatrix;
use crate::tropical::Tropical;
use crate::{NeuroError, Result};

const MAX_PAYLOAD_BYTES: usize = 1 << 31;

fn push_u32(out: &mut Vec<u8>, value: usize) -> Result<()> {
    let small = u32::try_from(value)
        .map_err(|_| NeuroError::Model("payload value exceeds u32".to_owned()))?;
    out.extend_from_slice(&small.to_le_bytes());
    Ok(())
}

fn push_plane(out: &mut Vec<u8>, plane: BitPlane256) {
    for word in plane.words() {
        out.extend_from_slice(&word.to_le_bytes());
    }
}

fn push_planes(out: &mut Vec<u8>, planes: &[BitPlane256]) {
    for plane in planes {
        push_plane(out, *plane);
    }
}

fn push_spikes(out: &mut Vec<u8>, spikes: &SpikeState7D) {
    push_planes(out, &spikes.planes);
}

fn push_braid(out: &mut Vec<u8>, braid: &BraidMatrix) {
    push_planes(out, &braid.entries);
}

pub fn encode_matrix_payload(matrix: &TransplantedMatrix) -> Result<Vec<u8>> {
    let sparse = &matrix.matrix;
    let total_tiles = sparse.tiles.total_tiles;
    let planes = sparse.tiles.planes();
    let mut out = Vec::new();
    push_u32(&mut out, total_tiles)?;
    push_u32(&mut out, planes.len())?;
    push_planes(&mut out, planes);
    push_u32(&mut out, sparse.active.len())?;
    for entry in &sparse.active {
        push_u32(&mut out, entry.tile)?;
        push_u32(&mut out, entry.packed.bytes.len())?;
        out.extend_from_slice(&entry.packed.bytes);
    }
    push_spikes(&mut out, &matrix.spikes);
    push_braid(&mut out, &matrix.braid);
    push_u32(&mut out, matrix.tropical.len())?;
    for value in &matrix.tropical {
        out.extend_from_slice(&value.value().to_le_bytes());
    }
    Ok(out)
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(length)
            .ok_or_else(|| NeuroError::Format("payload offset overflow".to_owned()))?;
        let slice = self
            .bytes
            .get(self.position..end)
            .ok_or_else(|| NeuroError::Format("payload is truncated".to_owned()))?;
        self.position = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<usize> {
        let (chunk, _) = self.take(4)?.as_chunks::<4>();
        let value = u32::from_le_bytes(chunk[0]);
        usize::try_from(value).map_err(|_| NeuroError::Format("payload count overflow".to_owned()))
    }

    fn u64(&mut self) -> Result<u64> {
        let (chunk, _) = self.take(8)?.as_chunks::<8>();
        Ok(u64::from_le_bytes(chunk[0]))
    }

    fn i64(&mut self) -> Result<i64> {
        let raw = self.u64()?;
        Ok(i64::from_le_bytes(raw.to_le_bytes()))
    }

    fn plane(&mut self) -> Result<BitPlane256> {
        let mut words = [0_u64; PLANE_WORDS];
        for word in &mut words {
            *word = self.u64()?;
        }
        Ok(BitPlane256::from_words(words))
    }

    fn planes(&mut self, count: usize) -> Result<Vec<BitPlane256>> {
        let mut planes = Vec::with_capacity(count);
        for _ in 0..count {
            planes.push(self.plane()?);
        }
        Ok(planes)
    }

    fn finish(&self) -> Result<()> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(NeuroError::Format("payload has trailing bytes".to_owned()))
        }
    }
}

fn tile_weights(total_weights: usize, tile: usize) -> usize {
    let start = tile.saturating_mul(TILE_WEIGHTS);
    TILE_WEIGHTS.min(total_weights.saturating_sub(start))
}

fn decode_active(
    reader: &mut Reader<'_>,
    total_weights: usize,
    total_tiles: usize,
) -> Result<Vec<ActiveTile>> {
    let count = reader.u32()?;
    let mut active = Vec::with_capacity(count);
    let mut previous: Option<usize> = None;
    for _ in 0..count {
        let tile = reader.u32()?;
        if tile >= total_tiles {
            return Err(NeuroError::Format("active tile out of range".to_owned()));
        }
        if previous.is_some_and(|last| tile <= last) {
            return Err(NeuroError::Format(
                "active tiles are not ordered".to_owned(),
            ));
        }
        let packed_len = reader.u32()?;
        let weights = tile_weights(total_weights, tile);
        let expected = weights.div_ceil(crate::ternary::TRITS_PER_BYTE);
        if packed_len != expected {
            return Err(NeuroError::Format("packed tile length mismatch".to_owned()));
        }
        let bytes = reader.take(packed_len)?.to_vec();
        active.push(ActiveTile {
            tile,
            packed: PackedTernary {
                bytes,
                len: weights,
            },
        });
        previous = Some(tile);
    }
    Ok(active)
}

fn decode_tropical(reader: &mut Reader<'_>, rows: usize) -> Result<Vec<Tropical>> {
    let count = reader.u32()?;
    if count != rows {
        return Err(NeuroError::Format(
            "tropical profile length mismatch".to_owned(),
        ));
    }
    let mut profile = Vec::with_capacity(rows);
    for _ in 0..rows {
        profile.push(Tropical::new(reader.i64()?));
    }
    Ok(profile)
}

fn decode_payload(entry: &BrainEntry, bytes: &[u8]) -> Result<TransplantedMatrix> {
    let rows = usize::try_from(entry.rows)
        .map_err(|_| NeuroError::Format("brain rows overflow".to_owned()))?;
    let cols = usize::try_from(entry.cols)
        .map_err(|_| NeuroError::Format("brain cols overflow".to_owned()))?;
    let total_weights = rows
        .checked_mul(cols)
        .ok_or_else(|| NeuroError::Format("brain matrix size overflow".to_owned()))?;
    if rows == 0 || cols == 0 || crate::usize_to_u64(total_weights) != entry.total_weights {
        return Err(NeuroError::Format("brain entry shape mismatch".to_owned()));
    }
    let mut reader = Reader::new(bytes);
    let total_tiles = reader.u32()?;
    let expected_tiles = total_weights.div_ceil(TILE_WEIGHTS);
    if total_tiles != expected_tiles {
        return Err(NeuroError::Format("tile count mismatch".to_owned()));
    }
    let plane_count = reader.u32()?;
    if plane_count != total_tiles.div_ceil(256) {
        return Err(NeuroError::Format("tile plane count mismatch".to_owned()));
    }
    let planes = reader.planes(plane_count)?;
    let active = decode_active(&mut reader, total_weights, total_tiles)?;
    let spike_planes = reader.planes(AXES)?;
    let mut spike_array = [BitPlane256::empty(); AXES];
    spike_array.copy_from_slice(&spike_planes);
    let spikes = SpikeState7D {
        planes: spike_array,
    };
    let braid_planes = reader.planes(4)?;
    let mut braid_array = [BitPlane256::empty(); 4];
    braid_array.copy_from_slice(&braid_planes);
    let braid = BraidMatrix::from_entries(braid_array);
    let tropical = decode_tropical(&mut reader, rows)?;
    reader.finish()?;
    let tiles = SparseTileMask::from_planes(total_weights, planes);
    if tiles.active_tiles() != active.len() {
        return Err(NeuroError::Format(
            "tile mask disagrees with active tiles".to_owned(),
        ));
    }
    let stored_bytes = tiles.plane_bytes()
        + active
            .iter()
            .map(|item| item.packed.bytes.len())
            .sum::<usize>();
    let matrix = SparseTernaryMatrix {
        rows,
        cols,
        tiles,
        active,
        stored_bytes,
    };
    Ok(TransplantedMatrix {
        name: entry.name.clone(),
        rows,
        cols,
        matrix,
        spikes,
        braid,
        tropical,
    })
}

pub fn decode_matrix_payload(entry: &BrainEntry, bytes: &[u8]) -> Result<TransplantedMatrix> {
    let length = usize::try_from(entry.data_len)
        .map_err(|_| NeuroError::Format("payload too large".to_owned()))?;
    if length > MAX_PAYLOAD_BYTES || bytes.len() != length {
        return Err(NeuroError::Format("payload size mismatch".to_owned()));
    }
    if checksum64(bytes) != entry.checksum {
        return Err(NeuroError::Format("payload checksum mismatch".to_owned()));
    }
    decode_payload(entry, bytes)
}
