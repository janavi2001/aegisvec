use aegisvec_common::{Result, Vector, VectorId};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::debug;

/// In-memory buffer for incoming writes
pub struct Memtable {
    vectors: Arc<RwLock<HashMap<VectorId, Vector>>>,
    tombstones: Arc<RwLock<std::collections::HashSet<VectorId>>>,
    size_bytes: Arc<parking_lot::Mutex<usize>>,
    max_size_bytes: usize,
}

impl Memtable {
    pub fn new(max_size_mb: usize) -> Self {
        Self {
            vectors: Arc::new(RwLock::new(HashMap::new())),
            tombstones: Arc::new(RwLock::new(std::collections::HashSet::new())),
            size_bytes: Arc::new(parking_lot::Mutex::new(0)),
            max_size_bytes: max_size_mb * 1024 * 1024,
        }
    }

    /// Insert a vector into the memtable
    pub fn insert(&self, vector: Vector) -> Result<()> {
        let vector_size = self.estimate_size(&vector);
        
        let mut vectors = self.vectors.write();
        let mut size = self.size_bytes.lock();

        // Remove from tombstones if it was deleted
        {
            let mut tombstones = self.tombstones.write();
            tombstones.remove(&vector.id);
        }

        // Check if we're replacing an existing vector
        if let Some(old_vector) = vectors.get(&vector.id) {
            let old_size = self.estimate_size(old_vector);
            *size = size.saturating_sub(old_size);
        }

        vectors.insert(vector.id, vector);
        *size += vector_size;

        debug!("Memtable size: {} / {} bytes", *size, self.max_size_bytes);

        Ok(())
    }

    /// Mark a vector as deleted
    pub fn delete(&self, id: VectorId) -> Result<()> {
        let mut vectors = self.vectors.write();
        let mut tombstones = self.tombstones.write();
        let mut size = self.size_bytes.lock();

        if let Some(vector) = vectors.remove(&id) {
            let vector_size = self.estimate_size(&vector);
            *size = size.saturating_sub(vector_size);
        }

        tombstones.insert(id);
        *size += std::mem::size_of::<VectorId>();

        Ok(())
    }

    /// Get a vector from the memtable
    pub fn get(&self, id: &VectorId) -> Option<Vector> {
        let vectors = self.vectors.read();
        vectors.get(id).cloned()
    }

    /// Check if a vector is deleted
    pub fn is_deleted(&self, id: &VectorId) -> bool {
        let tombstones = self.tombstones.read();
        tombstones.contains(id)
    }

    /// Check if memtable should be flushed
    pub fn should_flush(&self) -> bool {
        let size = *self.size_bytes.lock();
        size >= self.max_size_bytes
    }

    /// Get current size in bytes
    pub fn size_bytes(&self) -> usize {
        *self.size_bytes.lock()
    }

    /// Get number of vectors
    pub fn len(&self) -> usize {
        self.vectors.read().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Get all vectors (for flushing)
    pub fn get_all(&self) -> Vec<Vector> {
        let vectors = self.vectors.read();
        vectors.values().cloned().collect()
    }

    /// Get all tombstones (for flushing)
    pub fn get_tombstones(&self) -> Vec<VectorId> {
        let tombstones = self.tombstones.read();
        tombstones.iter().copied().collect()
    }

    /// Clear the memtable (after flush)
    pub fn clear(&self) {
        let mut vectors = self.vectors.write();
        let mut tombstones = self.tombstones.write();
        let mut size = self.size_bytes.lock();

        vectors.clear();
        tombstones.clear();
        *size = 0;
    }

    fn estimate_size(&self, vector: &Vector) -> usize {
        std::mem::size_of::<VectorId>()
            + vector.data.len() * std::mem::size_of::<f32>()
            + 128 // Rough estimate for metadata
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::Metadata;
    use uuid::Uuid;

    #[test]
    fn test_memtable_insert_and_get() {
        let memtable = Memtable::new(64);

        let vector = Vector {
            id: Uuid::new_v4(),
            data: vec![1.0, 2.0, 3.0],
            metadata: Metadata::default(),
        };

        memtable.insert(vector.clone()).unwrap();
        
        let retrieved = memtable.get(&vector.id).unwrap();
        assert_eq!(retrieved.id, vector.id);
        assert_eq!(retrieved.data, vector.data);
    }

    #[test]
    fn test_memtable_delete() {
        let memtable = Memtable::new(64);

        let vector = Vector {
            id: Uuid::new_v4(),
            data: vec![1.0, 2.0, 3.0],
            metadata: Metadata::default(),
        };

        memtable.insert(vector.clone()).unwrap();
        assert!(memtable.get(&vector.id).is_some());

        memtable.delete(vector.id).unwrap();
        assert!(memtable.get(&vector.id).is_none());
        assert!(memtable.is_deleted(&vector.id));
    }

    #[test]
    fn test_memtable_flush_threshold() {
        let memtable = Memtable::new(1); // 1 MB

        let mut vectors = Vec::new();
        for _ in 0..1000 {
            let vector = Vector {
                id: Uuid::new_v4(),
                data: vec![0.0; 256], // ~1KB per vector
                metadata: Metadata::default(),
            };
            vectors.push(vector);
        }

        for vector in &vectors {
            memtable.insert(vector.clone()).unwrap();
            if memtable.should_flush() {
                break;
            }
        }

        assert!(memtable.should_flush());
    }
}
