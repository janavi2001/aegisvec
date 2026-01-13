use aegisvec_common::{AegisError, Result, Vector, VectorId};
use bytes::{Buf, BufMut, Bytes, BytesMut};
use crc32fast::Hasher;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use parking_lot::Mutex;
use tracing::{debug, error, info, warn};

const WAL_MAGIC: u32 = 0x57414C00; // "WAL\0"
const WAL_VERSION: u16 = 1;

/// Write-Ahead Log entry types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum EntryType {
    Insert = 1,
    Delete = 2,
    Checkpoint = 3,
}

impl TryFrom<u8> for EntryType {
    type Error = AegisError;

    fn try_from(value: u8) -> Result<Self> {
        match value {
            1 => Ok(EntryType::Insert),
            2 => Ok(EntryType::Delete),
            3 => Ok(EntryType::Checkpoint),
            _ => Err(AegisError::Corruption(format!("Invalid entry type: {}", value))),
        }
    }
}

/// WAL entry
#[derive(Debug, Clone)]
pub enum WalEntry {
    Insert(Vector),
    Delete(VectorId),
    Checkpoint(u64),
}

/// WAL record format:
/// [len: u32][type: u8][data: bytes][crc: u32]
struct WalRecord {
    entry_type: EntryType,
    data: Bytes,
}

/// Write-Ahead Log for durability
pub struct Wal {
    file: Mutex<File>,
    path: PathBuf,
    position: AtomicU64,
    fsync_policy: aegisvec_common::FsyncPolicy,
}

impl Wal {
    /// Create a new WAL file
    pub fn create<P: AsRef<Path>>(path: P, fsync_policy: aegisvec_common::FsyncPolicy) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        // Ensure directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .read(true)
            .open(&path)?;

        // Write header
        let mut header = BytesMut::with_capacity(8);
        header.put_u32_le(WAL_MAGIC);
        header.put_u16_le(WAL_VERSION);
        header.put_u16_le(0); // reserved
        file.write_all(&header)?;

        if matches!(fsync_policy, aegisvec_common::FsyncPolicy::Always) {
            file.sync_all()?;
        }

        info!("Created WAL at {:?}", path);

        Ok(Self {
            file: Mutex::new(file),
            path,
            position: AtomicU64::new(8),
            fsync_policy,
        })
    }

    /// Open an existing WAL file
    pub fn open<P: AsRef<Path>>(path: P, fsync_policy: aegisvec_common::FsyncPolicy) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)?;

        // Verify header
        let mut header = [0u8; 8];
        file.read_exact(&mut header)?;

        let magic = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let version = u16::from_le_bytes([header[4], header[5]]);

        if magic != WAL_MAGIC {
            return Err(AegisError::Corruption(format!(
                "Invalid WAL magic: {:x}",
                magic
            )));
        }

        if version != WAL_VERSION {
            return Err(AegisError::Corruption(format!(
                "Unsupported WAL version: {}",
                version
            )));
        }

        // Seek to end
        let position = file.seek(SeekFrom::End(0))?;

        info!("Opened WAL at {:?}, position: {}", path, position);

        Ok(Self {
            file: Mutex::new(file),
            path,
            position: AtomicU64::new(position),
            fsync_policy,
        })
    }

    /// Append an entry to the WAL
    pub fn append(&self, entry: &WalEntry) -> Result<u64> {
        let record = self.encode_entry(entry)?;
        let mut file = self.file.lock();

        // Write record
        file.write_all(&record)?;

        // Fsync based on policy
        match self.fsync_policy {
            aegisvec_common::FsyncPolicy::Always => {
                file.sync_all()?;
            }
            _ => {
                // Will be handled by background thread
            }
        }

        let new_position = self.position.fetch_add(record.len() as u64, Ordering::SeqCst) + record.len() as u64;
        
        Ok(new_position)
    }

    /// Read all entries from the WAL
    pub fn read_all(&self) -> Result<Vec<WalEntry>> {
        let mut file = self.file.lock();
        file.seek(SeekFrom::Start(8))?; // Skip header

        let mut entries = Vec::new();
        let mut buffer = Vec::new();

        loop {
            // Read length
            let mut len_buf = [0u8; 4];
            match file.read_exact(&mut len_buf) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e.into()),
            }

            let len = u32::from_le_bytes(len_buf) as usize;
            if len == 0 || len > 100 * 1024 * 1024 {
                // Sanity check
                warn!("Invalid record length: {}, stopping WAL replay", len);
                break;
            }

            // Read type + data + crc
            buffer.resize(len + 5, 0);
            file.read_exact(&mut buffer)?;

            let entry_type = EntryType::try_from(buffer[0])?;
            let data = &buffer[1..len + 1];
            let stored_crc = u32::from_le_bytes([
                buffer[len + 1],
                buffer[len + 2],
                buffer[len + 3],
                buffer[len + 4],
            ]);

            // Verify CRC
            let mut hasher = Hasher::new();
            hasher.update(&buffer[0..len + 1]);
            let computed_crc = hasher.finalize();

            if computed_crc != stored_crc {
                error!("CRC mismatch in WAL entry, stopping replay");
                break;
            }

            // Decode entry
            let entry = self.decode_entry(entry_type, data)?;
            entries.push(entry);
        }

        info!("Replayed {} entries from WAL", entries.len());
        Ok(entries)
    }

    /// Truncate WAL (after checkpoint)
    pub fn truncate(&self) -> Result<()> {
        let mut file = self.file.lock();
        file.set_len(8)?; // Keep header only
        file.seek(SeekFrom::Start(8))?;
        file.sync_all()?;
        self.position.store(8, Ordering::SeqCst);
        info!("Truncated WAL at {:?}", self.path);
        Ok(())
    }

    fn encode_entry(&self, entry: &WalEntry) -> Result<Vec<u8>> {
        let (entry_type, data) = match entry {
            WalEntry::Insert(vector) => {
                let data = bincode::serialize(vector)
                    .map_err(|e| AegisError::Serialization(e.to_string()))?;
                (EntryType::Insert, data)
            }
            WalEntry::Delete(id) => {
                let data = bincode::serialize(id)
                    .map_err(|e| AegisError::Serialization(e.to_string()))?;
                (EntryType::Delete, data)
            }
            WalEntry::Checkpoint(seq) => {
                let data = bincode::serialize(seq)
                    .map_err(|e| AegisError::Serialization(e.to_string()))?;
                (EntryType::Checkpoint, data)
            }
        };

        let mut record = BytesMut::new();
        record.put_u32_le(data.len() as u32);
        record.put_u8(entry_type as u8);
        record.put_slice(&data);

        // Compute CRC over type + data
        let mut hasher = Hasher::new();
        hasher.update(&record[4..]);
        let crc = hasher.finalize();
        record.put_u32_le(crc);

        Ok(record.to_vec())
    }

    fn decode_entry(&self, entry_type: EntryType, data: &[u8]) -> Result<WalEntry> {
        match entry_type {
            EntryType::Insert => {
                let vector: Vector = bincode::deserialize(data)
                    .map_err(|e| AegisError::Serialization(e.to_string()))?;
                Ok(WalEntry::Insert(vector))
            }
            EntryType::Delete => {
                let id: VectorId = bincode::deserialize(data)
                    .map_err(|e| AegisError::Serialization(e.to_string()))?;
                Ok(WalEntry::Delete(id))
            }
            EntryType::Checkpoint => {
                let seq: u64 = bincode::deserialize(data)
                    .map_err(|e| AegisError::Serialization(e.to_string()))?;
                Ok(WalEntry::Checkpoint(seq))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::{Metadata, Vector};
    use tempfile::TempDir;
    use uuid::Uuid;

    #[test]
    fn test_wal_create_and_append() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("test.wal");

        let wal = Wal::create(&wal_path, aegisvec_common::FsyncPolicy::Always).unwrap();

        let vector = Vector {
            id: Uuid::new_v4(),
            data: vec![1.0, 2.0, 3.0],
            metadata: Metadata::default(),
        };

        wal.append(&WalEntry::Insert(vector.clone())).unwrap();
        wal.append(&WalEntry::Delete(vector.id)).unwrap();

        let entries = wal.read_all().unwrap();
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn test_wal_recovery() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("test.wal");

        let vector1 = Vector {
            id: Uuid::new_v4(),
            data: vec![1.0, 2.0, 3.0],
            metadata: Metadata::default(),
        };

        let vector2 = Vector {
            id: Uuid::new_v4(),
            data: vec![4.0, 5.0, 6.0],
            metadata: Metadata::default(),
        };

        {
            let wal = Wal::create(&wal_path, aegisvec_common::FsyncPolicy::Always).unwrap();
            wal.append(&WalEntry::Insert(vector1.clone())).unwrap();
            wal.append(&WalEntry::Insert(vector2.clone())).unwrap();
        }

        // Reopen and verify
        let wal = Wal::open(&wal_path, aegisvec_common::FsyncPolicy::Always).unwrap();
        let entries = wal.read_all().unwrap();
        assert_eq!(entries.len(), 2);
    }
}
