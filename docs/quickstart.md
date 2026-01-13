## Quick Start

### Build and Run

```bash
# Build the project
make build

# Run the server
make run

# In another terminal, run the Python demo
make demo-python
```

### Docker

```bash
# Build and run with Docker Compose
make docker-up

# View logs
make docker-logs

# Stop services
make docker-down
```

### Usage Example

```rust
use aegisvec_storage::StorageEngine;
use aegisvec_common::{Vector, Metadata, Query, DistanceMetric};

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize storage
    let config = AegisConfig::default();
    let storage = StorageEngine::new(config.storage).await?;
    
    // Insert a vector
    let vector = Vector {
        id: Uuid::new_v4(),
        data: vec![1.0, 2.0, 3.0],
        metadata: Metadata::default(),
    };
    storage.insert(vector).await?;
    
    // Query
    let query = Query {
        vector: vec![1.0, 2.0, 3.0],
        top_k: 10,
        filter: None,
        metric: DistanceMetric::Euclidean,
    };
    
    // Execute query (simplified - use QueryExecutor in practice)
    let segments = storage.get_segments();
    // ... process segments
    
    Ok(())
}
```

### Python Client

```python
from aegisvec_client import AegisVecClient

# Connect
client = AegisVecClient("localhost:50051")

# Insert
vectors = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]
ids = client.insert(vectors)

# Query
results = client.query([1.0, 2.0, 3.0], top_k=10)
for result in results:
    print(f"ID: {result['id']}, Score: {result['score']}")
```

## Architecture Highlights

### Storage Engine

- **WAL-backed durability**: All writes go through a write-ahead log
- **Memtable + Segments**: In-memory buffer flushes to immutable segments
- **LSM-style compaction**: Background merging of segments
- **Zero-copy reads**: Memory-mapped segment files

### Indexing

- **HNSW**: Hierarchical graph for fast approximate search
- **Brute-force**: SIMD-optimized baseline for correctness
- **Metadata filters**: Bitmap indexes for efficient filtering

### Query Optimization (LAQE)

- **Adaptive**: Learns best plan per query pattern
- **Contextual Bandit**: Epsilon-greedy exploration
- **Telemetry**: SQLite-backed execution history

## Project Status

✅ **Implemented:**
- Core storage engine (WAL, memtable, segments, compaction)
- HNSW indexing
- Query execution with multiple strategies
- LAQE optimizer with contextual bandits
- Observability (Prometheus metrics, tracing)
- Docker/Kubernetes deployment
- Python client

🚧 **In Progress:**
- gRPC API
- Distributed replication (Raft)

📋 **Planned:**
- Product Quantization
- GPU acceleration
- Chaos testing
- Advanced SIMD optimizations

## Performance

**Single Node (Preliminary):**
- Insert: ~10K vectors/sec
- Query (brute-force): 50ms p99 @ 100K vectors
- Query (HNSW): 10ms p99 @ 100K vectors
- Storage: ~1.5 GB per 1M vectors (384D)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

## License

Apache-2.0
