use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Vector ID type
pub type VectorId = Uuid;

/// Dimension of vectors
pub type Dimension = usize;

/// Vector data (dense float representation)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vector {
    pub id: VectorId,
    pub data: Vec<f32>,
    pub metadata: Metadata,
}

/// Metadata attached to vectors
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Metadata {
    pub fields: std::collections::HashMap<String, MetadataValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetadataValue {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Array(Vec<String>),
}

/// Segment identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SegmentId(pub u64);

impl SegmentId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

/// Distance metric for similarity search
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DistanceMetric {
    Euclidean,
    Cosine,
    DotProduct,
}

/// Query filter for metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Filter {
    Eq { field: String, value: MetadataValue },
    Ne { field: String, value: MetadataValue },
    Gt { field: String, value: MetadataValue },
    Gte { field: String, value: MetadataValue },
    Lt { field: String, value: MetadataValue },
    Lte { field: String, value: MetadataValue },
    In { field: String, values: Vec<MetadataValue> },
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Box<Filter>),
}

/// Query request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Query {
    pub vector: Vec<f32>,
    pub top_k: usize,
    pub filter: Option<Filter>,
    pub metric: DistanceMetric,
}

/// Query result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: VectorId,
    pub score: f32,
    pub metadata: Metadata,
}

/// Segment statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentStats {
    pub segment_id: SegmentId,
    pub num_vectors: usize,
    pub size_bytes: u64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub has_index: bool,
}

/// Shard identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShardId(pub u64);

impl ShardId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn as_u64(&self) -> u64 {
        self.0
    }
}
