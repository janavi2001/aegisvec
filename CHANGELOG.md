# Changelog

All notable changes to AegisVec will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initial implementation of core storage engine
- WAL (Write-Ahead Log) with crash recovery
- LSM-inspired segmented storage with compaction
- HNSW indexing for approximate nearest neighbor search
- Brute-force search baseline with SIMD potential
- Metadata filtering engine with bitmap indexes
- Query planner with multiple execution strategies
- LAQE (Learned Adaptive Query Execution) optimizer
- Contextual bandit for plan selection
- Prometheus metrics exporter
- Structured logging with tracing
- Docker and Kubernetes deployment configurations
- Python client library
- RAG pipeline example

### Planned
- gRPC API implementation
- Raft-based replication
- Sharding and horizontal scaling
- Product Quantization (PQ)
- GPU-accelerated distance computation
- Chaos testing framework

## [0.1.0] - 2024-01-13

### Added
- Initial release with core functionality
- Basic storage, indexing, and query capabilities
- Demo workload and examples

[Unreleased]: https://github.com/yourusername/aegisvec/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/yourusername/aegisvec/releases/tag/v0.1.0
