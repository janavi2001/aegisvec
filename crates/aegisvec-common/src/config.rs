use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub data_dir: String,
    pub wal_dir: String,
    pub segment_size_mb: usize,
    pub memtable_size_mb: usize,
    pub fsync_policy: FsyncPolicy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum FsyncPolicy {
    /// Fsync on every write (slowest, most durable)
    Always,
    /// Fsync every N milliseconds
    Interval(u64),
    /// No explicit fsync (fastest, least durable)
    Never,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexConfig {
    pub hnsw_m: usize,
    pub hnsw_ef_construction: usize,
    pub hnsw_ef_search: usize,
    pub enable_quantization: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryConfig {
    pub default_top_k: usize,
    pub max_top_k: usize,
    pub enable_laqe: bool,
    pub query_timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplicationConfig {
    pub enabled: bool,
    pub replication_factor: usize,
    pub raft_heartbeat_ms: u64,
    pub raft_election_timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AegisConfig {
    pub storage: StorageConfig,
    pub indexing: IndexConfig,
    pub query: QueryConfig,
    pub replication: ReplicationConfig,
    pub server_address: String,
    pub metrics_port: u16,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            data_dir: "./data".to_string(),
            wal_dir: "./wal".to_string(),
            segment_size_mb: 128,
            memtable_size_mb: 64,
            fsync_policy: FsyncPolicy::Interval(100),
        }
    }
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            hnsw_m: 16,
            hnsw_ef_construction: 200,
            hnsw_ef_search: 100,
            enable_quantization: false,
        }
    }
}

impl Default for QueryConfig {
    fn default() -> Self {
        Self {
            default_top_k: 10,
            max_top_k: 1000,
            enable_laqe: true,
            query_timeout_ms: 5000,
        }
    }
}

impl Default for ReplicationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            replication_factor: 3,
            raft_heartbeat_ms: 100,
            raft_election_timeout_ms: 1000,
        }
    }
}

impl Default for AegisConfig {
    fn default() -> Self {
        Self {
            storage: StorageConfig::default(),
            indexing: IndexConfig::default(),
            query: QueryConfig::default(),
            replication: ReplicationConfig::default(),
            server_address: "127.0.0.1:50051".to_string(),
            metrics_port: 9090,
        }
    }
}
