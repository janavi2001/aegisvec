use aegisvec_common::{Result, SegmentId, Vector, VectorId, StorageConfig, SegmentStats};
use crate::compactor::Compactor;
use crate::memtable::Memtable;
use crate::segment::{SegmentReader, SegmentWriter};
use crate::wal::{Wal, WalEntry};
use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Notify;
use tokio::time::{interval, Duration};
use tracing::{error, info, warn};

/// Main storage engine coordinator
pub struct StorageEngine {
    config: StorageConfig,
    wal: Arc<Wal>,
    memtable: Arc<Memtable>,
    segments: Arc<RwLock<HashMap<SegmentId, Arc<SegmentReader>>>>,
    tombstones: Arc<RwLock<HashSet<VectorId>>>,
    next_segment_id: AtomicU64,
    compactor: Arc<Compactor>,
    flush_notify: Arc<Notify>,
    shutdown: Arc<AtomicBool>,
}

impl StorageEngine {
    /// Create a new storage engine
    pub async fn new(config: StorageConfig) -> Result<Self> {
        // Ensure directories exist
        std::fs::create_dir_all(&config.data_dir)?;
        std::fs::create_dir_all(&config.wal_dir)?;

        // Open or create WAL
        let wal_path = PathBuf::from(&config.wal_dir).join("current.wal");
        let wal = if wal_path.exists() {
            Arc::new(Wal::open(&wal_path, config.fsync_policy)?)
        } else {
            Arc::new(Wal::create(&wal_path, config.fsync_policy)?)
        };

        // Create memtable
        let memtable = Arc::new(Memtable::new(config.memtable_size_mb));

        // Load existing segments
        let segments = Arc::new(RwLock::new(HashMap::new()));
        let next_segment_id = AtomicU64::new(1);
        
        // Scan data directory for existing segments
        if let Ok(entries) = std::fs::read_dir(&config.data_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("seg") {
                    if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                        if let Some(id_str) = file_stem.strip_prefix("segment_") {
                            if let Ok(id) = u64::from_str_radix(id_str, 16) {
                                let segment_id = SegmentId::new(id);
                                match SegmentReader::open(&path, segment_id) {
                                    Ok(reader) => {
                                        info!("Loaded segment {:?} with {} vectors", segment_id, reader.num_vectors());
                                        segments.write().insert(segment_id, Arc::new(reader));
                                        next_segment_id.fetch_max(id + 1, Ordering::SeqCst);
                                    }
                                    Err(e) => {
                                        warn!("Failed to load segment {:?}: {}", segment_id, e);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let compactor = Arc::new(Compactor::new(config.data_dir.clone()));
        let tombstones = Arc::new(RwLock::new(HashSet::new()));

        let engine = Self {
            config,
            wal,
            memtable,
            segments,
            tombstones,
            next_segment_id,
            compactor,
            flush_notify: Arc::new(Notify::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
        };

        // Recover from WAL
        engine.recover().await?;

        // Start background tasks
        engine.start_background_tasks();

        info!("Storage engine initialized");

        Ok(engine)
    }

    /// Insert a vector
    pub async fn insert(&self, vector: Vector) -> Result<()> {
        // Write to WAL first
        self.wal.append(&WalEntry::Insert(vector.clone()))?;

        // Then to memtable
        self.memtable.insert(vector)?;

        // Check if we need to flush
        if self.memtable.should_flush() {
            self.flush_notify.notify_one();
        }

        Ok(())
    }

    /// Delete a vector
    pub async fn delete(&self, id: VectorId) -> Result<()> {
        // Write to WAL
        self.wal.append(&WalEntry::Delete(id))?;

        // Mark in memtable
        self.memtable.delete(id)?;

        // Add to global tombstones
        self.tombstones.write().insert(id);

        Ok(())
    }

    /// Get a vector by ID
    pub fn get(&self, id: &VectorId) -> Option<Vector> {
        // Check tombstones first
        if self.tombstones.read().contains(id) {
            return None;
        }

        // Check memtable
        if let Some(vector) = self.memtable.get(id) {
            return Some(vector);
        }

        // Check segments (most recent first)
        let segments = self.segments.read();
        let mut segment_ids: Vec<_> = segments.keys().copied().collect();
        segment_ids.sort_by(|a, b| b.as_u64().cmp(&a.as_u64()));

        for seg_id in segment_ids {
            if let Some(reader) = segments.get(&seg_id) {
                // Linear scan (TODO: optimize with index)
                for result in reader.iter_vectors() {
                    if let Ok((vid, data)) = result {
                        if vid == *id {
                            return Some(Vector {
                                id: vid,
                                data: data.to_vec(),
                                metadata: aegisvec_common::Metadata::default(), // TODO: read metadata
                            });
                        }
                    }
                }
            }
        }

        None
    }

    /// Get all segments for query execution
    pub fn get_segments(&self) -> Vec<Arc<SegmentReader>> {
        self.segments.read().values().cloned().collect()
    }

    /// Get segment statistics
    pub fn get_segment_stats(&self) -> Vec<SegmentStats> {
        self.segments
            .read()
            .values()
            .map(|reader| reader.stats())
            .collect()
    }

    /// Recover from WAL
    async fn recover(&self) -> Result<()> {
        info!("Starting WAL recovery");

        let entries = self.wal.read_all()?;

        for entry in entries {
            match entry {
                WalEntry::Insert(vector) => {
                    self.memtable.insert(vector)?;
                }
                WalEntry::Delete(id) => {
                    self.memtable.delete(id)?;
                    self.tombstones.write().insert(id);
                }
                WalEntry::Checkpoint(_) => {
                    // Checkpoint marker
                }
            }
        }

        info!("Recovered {} entries from WAL", entries.len());
        Ok(())
    }

    /// Flush memtable to a new segment
    async fn flush(&self) -> Result<()> {
        if self.memtable.is_empty() {
            return Ok(());
        }

        info!("Flushing memtable ({} vectors)", self.memtable.len());

        // Get all vectors from memtable
        let vectors = self.memtable.get_all();

        if vectors.is_empty() {
            return Ok(());
        }

        // Determine dimension
        let dimension = vectors[0].data.len();

        // Create new segment
        let segment_id = SegmentId::new(self.next_segment_id.fetch_add(1, Ordering::SeqCst));
        let segment_path = format!(
            "{}/segment_{:016x}.seg",
            self.config.data_dir,
            segment_id.as_u64()
        );

        // Write segment
        let mut writer = SegmentWriter::create(&segment_path, segment_id, dimension)?;
        writer.write_vectors(&vectors)?;
        writer.finish()?;

        // Open segment for reading
        let reader = Arc::new(SegmentReader::open(&segment_path, segment_id)?);
        self.segments.write().insert(segment_id, reader);

        // Clear memtable
        self.memtable.clear();

        // Truncate WAL
        self.wal.truncate()?;

        info!("Flushed segment {:?}", segment_id);

        Ok(())
    }

    /// Start background tasks (flush, compaction, fsync)
    fn start_background_tasks(&self) {
        // Flush task
        let engine = self.clone_for_background();
        tokio::spawn(async move {
            loop {
                engine.flush_notify.notified().await;
                
                if engine.shutdown.load(Ordering::Relaxed) {
                    break;
                }

                if let Err(e) = engine.flush().await {
                    error!("Flush failed: {}", e);
                }
            }
        });

        // Periodic compaction task
        let engine = self.clone_for_background();
        tokio::spawn(async move {
            let mut ticker = interval(Duration::from_secs(60));
            
            loop {
                ticker.tick().await;

                if engine.shutdown.load(Ordering::Relaxed) {
                    break;
                }

                let stats = engine.get_segment_stats();
                let segments_to_compact = engine.compactor.select_segments_for_compaction(&stats, 10);

                if !segments_to_compact.is_empty() {
                    info!("Compacting {} segments", segments_to_compact.len());
                    
                    // Prepare segment paths
                    let mut segment_paths = Vec::new();
                    for seg_id in &segments_to_compact {
                        let path = format!(
                            "{}/segment_{:016x}.seg",
                            engine.config.data_dir,
                            seg_id.as_u64()
                        );
                        segment_paths.push((*seg_id, path));
                    }

                    let output_id = SegmentId::new(engine.next_segment_id.fetch_add(1, Ordering::SeqCst));
                    let tombstones = engine.tombstones.read().clone();

                    match engine.compactor.compact_segments(segment_paths, &tombstones, output_id).await {
                        Ok(compacted_id) => {
                            // Load new segment
                            let path = format!(
                                "{}/segment_{:016x}.seg",
                                engine.config.data_dir,
                                compacted_id.as_u64()
                            );
                            
                            if let Ok(reader) = SegmentReader::open(&path, compacted_id) {
                                let mut segments = engine.segments.write();
                                segments.insert(compacted_id, Arc::new(reader));
                                
                                // Remove old segments
                                for seg_id in &segments_to_compact {
                                    segments.remove(seg_id);
                                }
                            }
                        }
                        Err(e) => {
                            error!("Compaction failed: {}", e);
                        }
                    }
                }
            }
        });
    }

    fn clone_for_background(&self) -> Self {
        Self {
            config: self.config.clone(),
            wal: self.wal.clone(),
            memtable: self.memtable.clone(),
            segments: self.segments.clone(),
            tombstones: self.tombstones.clone(),
            next_segment_id: AtomicU64::new(self.next_segment_id.load(Ordering::Relaxed)),
            compactor: self.compactor.clone(),
            flush_notify: self.flush_notify.clone(),
            shutdown: self.shutdown.clone(),
        }
    }

    /// Shutdown the storage engine gracefully
    pub async fn shutdown(&self) -> Result<()> {
        info!("Shutting down storage engine");
        self.shutdown.store(true, Ordering::Relaxed);
        
        // Final flush
        self.flush().await?;
        
        Ok(())
    }
}
