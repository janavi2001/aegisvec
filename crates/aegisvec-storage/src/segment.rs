use aegisvec_common::{AegisError, Result, SegmentId, Vector, VectorId, SegmentStats};
use bytes::{Buf, BufMut, BytesMut};
use memmap2::Mmap;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use tracing::{debug, info};

const SEGMENT_MAGIC: u32 = 0x53454700; // "SEG\0"
const SEGMENT_VERSION: u16 = 1;
const ALIGN: usize = 64; // Cache line alignment

/// Segment file format:
/// 
/// [Header]
///   magic: u32
///   version: u16
///   dimension: u16
///   num_vectors: u32
///   vector_offset: u64
///   metadata_offset: u64
///   index_offset: u64
///   footer_offset: u64
///   reserved: [u8; 32]
/// 
/// [Vector Block] (aligned to 64 bytes)
///   For each vector:
///     id: [u8; 16] (UUID)
///     data: [f32; dimension]
/// 
/// [Metadata Block]
///   serialized metadata (bincode)
/// 
/// [Index Block] (optional)
///   HNSW graph or other index structure
/// 
/// [Footer]
///   crc32: u32

#[derive(Debug, Clone)]
pub struct SegmentHeader {
    pub magic: u32,
    pub version: u16,
    pub dimension: u16,
    pub num_vectors: u32,
    pub vector_offset: u64,
    pub metadata_offset: u64,
    pub index_offset: u64,
    pub footer_offset: u64,
}

impl SegmentHeader {
    const SIZE: usize = 64;

    fn encode(&self) -> Vec<u8> {
        let mut buf = BytesMut::with_capacity(Self::SIZE);
        buf.put_u32_le(self.magic);
        buf.put_u16_le(self.version);
        buf.put_u16_le(self.dimension);
        buf.put_u32_le(self.num_vectors);
        buf.put_u64_le(self.vector_offset);
        buf.put_u64_le(self.metadata_offset);
        buf.put_u64_le(self.index_offset);
        buf.put_u64_le(self.footer_offset);
        
        // Pad to 64 bytes
        buf.resize(Self::SIZE, 0);
        buf.to_vec()
    }

    fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < Self::SIZE {
            return Err(AegisError::Corruption("Segment header too small".to_string()));
        }

        let mut buf = &data[..];
        let magic = buf.get_u32_le();
        let version = buf.get_u16_le();
        let dimension = buf.get_u16_le();
        let num_vectors = buf.get_u32_le();
        let vector_offset = buf.get_u64_le();
        let metadata_offset = buf.get_u64_le();
        let index_offset = buf.get_u64_le();
        let footer_offset = buf.get_u64_le();

        if magic != SEGMENT_MAGIC {
            return Err(AegisError::Corruption(format!("Invalid segment magic: {:x}", magic)));
        }

        if version != SEGMENT_VERSION {
            return Err(AegisError::Corruption(format!("Unsupported segment version: {}", version)));
        }

        Ok(Self {
            magic,
            version,
            dimension,
            num_vectors,
            vector_offset,
            metadata_offset,
            index_offset,
            footer_offset,
        })
    }
}

/// Segment writer - creates immutable segment files
pub struct SegmentWriter {
    file: File,
    path: PathBuf,
    segment_id: SegmentId,
    dimension: usize,
    vectors_written: u32,
}

impl SegmentWriter {
    pub fn create<P: AsRef<Path>>(path: P, segment_id: SegmentId, dimension: usize) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)?;

        info!("Creating segment {:?} at {:?}", segment_id, path);

        Ok(Self {
            file,
            path,
            segment_id,
            dimension,
            vectors_written: 0,
        })
    }

    pub fn write_vectors(&mut self, vectors: &[Vector]) -> Result<()> {
        if vectors.is_empty() {
            return Ok(());
        }

        // Verify dimension
        if vectors[0].data.len() != self.dimension {
            return Err(AegisError::InvalidArgument(format!(
                "Vector dimension mismatch: expected {}, got {}",
                self.dimension,
                vectors[0].data.len()
            )));
        }

        // Write placeholder header (will be updated later)
        let header = SegmentHeader {
            magic: SEGMENT_MAGIC,
            version: SEGMENT_VERSION,
            dimension: self.dimension as u16,
            num_vectors: vectors.len() as u32,
            vector_offset: 0,
            metadata_offset: 0,
            index_offset: 0,
            footer_offset: 0,
        };
        self.file.write_all(&header.encode())?;

        // Write vector block
        let vector_offset = self.file.stream_position()?;
        
        for vector in vectors {
            // Write UUID (16 bytes)
            self.file.write_all(vector.id.as_bytes())?;
            
            // Write vector data (aligned)
            for &val in &vector.data {
                self.file.write_all(&val.to_le_bytes())?;
            }
            
            self.vectors_written += 1;
        }

        // Align to next cache line
        let current_pos = self.file.stream_position()?;
        let aligned_pos = aegisvec_common::utils::align_up(current_pos as usize, ALIGN);
        let padding = aligned_pos - current_pos as usize;
        if padding > 0 {
            self.file.write_all(&vec![0u8; padding])?;
        }

        // Write metadata block
        let metadata_offset = self.file.stream_position()?;
        let metadata_data = bincode::serialize(&vectors.iter().map(|v| &v.metadata).collect::<Vec<_>>())
            .map_err(|e| AegisError::Serialization(e.to_string()))?;
        self.file.write_all(&metadata_data)?;

        // Index offset (no index yet)
        let index_offset = self.file.stream_position()?;

        // Write footer with CRC
        let footer_offset = self.file.stream_position()?;
        let crc = 0u32; // TODO: Compute actual CRC
        self.file.write_all(&crc.to_le_bytes())?;

        // Update header with correct offsets
        self.file.seek(SeekFrom::Start(0))?;
        let final_header = SegmentHeader {
            magic: SEGMENT_MAGIC,
            version: SEGMENT_VERSION,
            dimension: self.dimension as u16,
            num_vectors: self.vectors_written,
            vector_offset,
            metadata_offset,
            index_offset,
            footer_offset,
        };
        self.file.write_all(&final_header.encode())?;
        self.file.sync_all()?;

        info!("Wrote {} vectors to segment {:?}", self.vectors_written, self.segment_id);

        Ok(())
    }

    pub fn finish(self) -> Result<SegmentId> {
        Ok(self.segment_id)
    }
}

/// Segment reader - reads immutable segment files
pub struct SegmentReader {
    mmap: Mmap,
    header: SegmentHeader,
    segment_id: SegmentId,
    path: PathBuf,
}

impl SegmentReader {
    pub fn open<P: AsRef<Path>>(path: P, segment_id: SegmentId) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        
        // Memory-map the file for zero-copy reads
        let mmap = unsafe { Mmap::map(&file)? };

        // Parse header
        let header = SegmentHeader::decode(&mmap[..])?;

        debug!("Opened segment {:?} with {} vectors", segment_id, header.num_vectors);

        Ok(Self {
            mmap,
            header,
            segment_id,
            path,
        })
    }

    pub fn segment_id(&self) -> SegmentId {
        self.segment_id
    }

    pub fn num_vectors(&self) -> usize {
        self.header.num_vectors as usize
    }

    pub fn dimension(&self) -> usize {
        self.header.dimension as usize
    }

    /// Get a vector by index (zero-copy where possible)
    pub fn get_vector(&self, index: usize) -> Result<(VectorId, &[f32])> {
        if index >= self.num_vectors() {
            return Err(AegisError::InvalidArgument(format!(
                "Index {} out of bounds (max {})",
                index,
                self.num_vectors()
            )));
        }

        let vector_size = 16 + self.dimension() * 4; // UUID + floats
        let offset = self.header.vector_offset as usize + index * vector_size;

        // Read UUID
        let uuid_bytes = &self.mmap[offset..offset + 16];
        let id = VectorId::from_slice(uuid_bytes)
            .map_err(|e| AegisError::Corruption(format!("Invalid UUID: {}", e)))?;

        // Read vector data (zero-copy as slice)
        let data_offset = offset + 16;
        let data_bytes = &self.mmap[data_offset..data_offset + self.dimension() * 4];
        
        // SAFETY: We know the data is properly aligned and sized
        let data_ptr = data_bytes.as_ptr() as *const f32;
        let data_slice = unsafe {
            std::slice::from_raw_parts(data_ptr, self.dimension())
        };

        Ok((id, data_slice))
    }

    /// Iterate over all vectors
    pub fn iter_vectors(&self) -> SegmentIterator {
        SegmentIterator {
            reader: self,
            current_index: 0,
        }
    }

    pub fn stats(&self) -> SegmentStats {
        SegmentStats {
            segment_id: self.segment_id,
            num_vectors: self.num_vectors(),
            size_bytes: self.mmap.len() as u64,
            created_at: chrono::Utc::now(), // TODO: Store in header
            has_index: self.header.index_offset != self.header.footer_offset,
        }
    }
}

pub struct SegmentIterator<'a> {
    reader: &'a SegmentReader,
    current_index: usize,
}

impl<'a> Iterator for SegmentIterator<'a> {
    type Item = Result<(VectorId, &'a [f32])>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.current_index >= self.reader.num_vectors() {
            return None;
        }

        let result = self.reader.get_vector(self.current_index);
        self.current_index += 1;
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::Metadata;
    use tempfile::TempDir;
    use uuid::Uuid;

    #[test]
    fn test_segment_write_and_read() {
        let temp_dir = TempDir::new().unwrap();
        let segment_path = temp_dir.path().join("test.segment");
        let segment_id = SegmentId::new(1);

        let vectors = vec![
            Vector {
                id: Uuid::new_v4(),
                data: vec![1.0, 2.0, 3.0],
                metadata: Metadata::default(),
            },
            Vector {
                id: Uuid::new_v4(),
                data: vec![4.0, 5.0, 6.0],
                metadata: Metadata::default(),
            },
        ];

        // Write segment
        {
            let mut writer = SegmentWriter::create(&segment_path, segment_id, 3).unwrap();
            writer.write_vectors(&vectors).unwrap();
            writer.finish().unwrap();
        }

        // Read segment
        let reader = SegmentReader::open(&segment_path, segment_id).unwrap();
        assert_eq!(reader.num_vectors(), 2);
        assert_eq!(reader.dimension(), 3);

        let (id0, data0) = reader.get_vector(0).unwrap();
        assert_eq!(id0, vectors[0].id);
        assert_eq!(data0, vectors[0].data.as_slice());
    }
}
