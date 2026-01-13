# AegisVec — Rust-First Vector Segment Engine with Learned Adaptive Query Execution

A high-performance, durable, horizontally-scalable vector retrieval engine built in Rust.

## 🚀 Features

- **Streaming Ingestion**: High-throughput write path with WAL-backed durability
- **Crash-Safe Storage**: Write-ahead logging with atomic recovery
- **Segmented Storage**: Append-only segments with LSM-style compaction
- **ANN Search**: HNSW indexing with optional quantization
- **Hybrid Queries**: Vector similarity + metadata filtering
- **Learned Query Optimization**: Adaptive query execution (LAQE) picks the fastest plan per query
- **Distributed Architecture**: Raft-based replication with sharding
- **Production Ready**: Full observability with metrics, tracing, and chaos testing

## 📐 Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                      Client Applications                     │
│                    (Python, Rust, gRPC)                     │
└────────────────────────┬────────────────────────────────────┘
                         │
        ┌────────────────┴────────────────┐
        │                                  │
┌───────▼──────────┐            ┌─────────▼────────┐
│  Ingest Service  │            │  Query Service   │
│                  │            │                  │
│  • WAL          │            │  • LAQE Planner  │
│  • Memtable     │            │  • Segment Scan  │
│  • Flush        │            │  • TopK Merge    │
└────────┬─────────┘            └─────────┬────────┘
         │                                 │
         └────────────┬────────────────────┘
                      │
         ┌────────────▼─────────────┐
         │   Storage Engine         │
         │                          │
         │  • Segments (on-disk)    │
         │  • HNSW Indexes          │
         │  • Metadata Filters      │
         │  • Compactor             │
         └────────────┬─────────────┘
                      │
         ┌────────────▼─────────────┐
         │  Distributed Layer       │
         │                          │
         │  • Raft Replication      │
         │  • Sharding & Routing    │
         │  • Cluster Management    │
         └──────────────────────────┘
```

## 🏗️ Project Structure

```
aegisvec/
├── crates/
│   ├── aegisvec-common/       # Shared types, traits, utilities
│   ├── aegisvec-storage/      # WAL, segments, memtable, compaction
│   ├── aegisvec-indexing/     # HNSW, brute-force, metadata filters
│   ├── aegisvec-query/        # Query planner, LAQE optimizer, execution
│   ├── aegisvec-distributed/  # Raft, sharding, cluster management
│   ├── aegisvec-observability/ # Metrics, tracing, telemetry
│   └── aegisvec-server/       # gRPC server, main binary
├── proto/                     # Protocol buffer definitions
├── benchmarks/                # Performance benchmarks
├── tests/                     # Integration and chaos tests
├── examples/                  # Usage examples
├── docker/                    # Docker configurations
├── k8s/                       # Kubernetes manifests
└── client/                    # Python client library
```

## 🛠️ Building from Source

### Prerequisites

- Rust 1.75+ (stable)
- Protocol Buffers compiler (`protoc`)
- CMake (for some dependencies)

### Build

```bash
# Clone the repository
git clone https://github.com/yourusername/aegisvec.git
cd aegisvec

# Build all crates
cargo build --release

# Run tests
cargo test --workspace

# Run server
cargo run --bin aegisvec-server -- --config config.toml
```

## 🚀 Quick Start

### Start a single-node server

```bash
cargo run --bin aegisvec-server
```

### Python client example

```python
import grpc
from aegisvec_client import AegisVecClient

# Connect to server
client = AegisVecClient("localhost:50051")

# Insert vectors
vectors = [[0.1, 0.2, 0.3], [0.4, 0.5, 0.6]]
metadata = [{"country": "US", "age": 25}, {"country": "UK", "age": 30}]
client.insert(vectors, metadata)

# Query with hybrid search
results = client.query(
    vector=[0.15, 0.25, 0.35],
    top_k=10,
    filter={"country": "US", "age": {"$gte": 20}}
)
```

## 📊 Performance

- **Ingestion**: 100K+ vectors/sec (single node)
- **Query Latency**: p99 < 10ms (100K vectors, k=10)
- **Recall@10**: >95% with HNSW
- **Durability**: <5ms fsync overhead

## 🧪 Testing

```bash
# Unit tests
cargo test --workspace

# Property-based tests
cargo test --package aegisvec-storage --features proptest

# Fuzz tests
cargo fuzz run segment_parser

# Chaos tests
cargo test --package aegisvec-distributed chaos_tests

# Benchmarks
cargo bench
```

## 📈 Observability

- **Metrics**: Prometheus endpoint at `:9090/metrics`
- **Tracing**: OpenTelemetry export (OTLP)
- **Logs**: Structured JSON logging

## 🗺️ Roadmap

- [x] Core storage engine with WAL
- [x] HNSW indexing
- [x] Basic query execution
- [x] Learned adaptive query optimizer (LAQE)
- [x] Raft replication
- [ ] GPU-accelerated distance computation
- [ ] Quantization (PQ, SQ)
- [ ] Multi-vector queries
- [ ] Streaming replication

## 📄 License

Apache-2.0

## 🤝 Contributing

Contributions welcome! Please read CONTRIBUTING.md first.

## 📚 Documentation

Full documentation at [docs/](./docs/)

- [Architecture Guide](./docs/architecture.md)
- [Storage Format](./docs/storage.md)
- [Query Optimization](./docs/laqe.md)
- [Operations Guide](./docs/operations.md)
