# AegisVec Architecture

## System Overview

AegisVec is a high-performance vector retrieval engine designed for production workloads requiring durability, scalability, and adaptive query optimization.

## Core Components

### 1. Storage Engine (`aegisvec-storage`)

**Responsibilities:**
- Durable persistence of vectors and metadata
- Write-ahead logging (WAL) for crash recovery
- LSM-inspired segmented storage with compaction
- In-memory memtable with configurable flush policies

**Key Design Decisions:**

- **Append-only segments**: Immutable segment files enable zero-copy reads via mmap
- **WAL with configurable fsync**: Trade-off between durability and throughput
- **Background compaction**: Merges small segments and removes tombstones
- **Cache-aligned layout**: 64-byte alignment for CPU cache efficiency

**Data Flow:**

```
Write Path:
  Insert → WAL.append() → Memtable.insert() → [flush trigger] → Segment.write()

Read Path:
  Get → Memtable.get() OR Segment.scan() → Return
```

### 2. Indexing Layer (`aegisvec-indexing`)

**Responsibilities:**
- HNSW graph construction and search
- Brute-force baseline with SIMD optimizations
- Metadata filtering with bitmap indexes

**HNSW Implementation:**

- Hierarchical layers with exponentially decreasing probability
- M connections per node (configurable)
- ef_construction parameter controls build-time accuracy
- ef_search parameter controls query-time accuracy

**Metadata Filtering:**

- Roaring bitmaps for low-cardinality fields
- Binary search for range queries
- Boolean algebra for complex filter expressions

### 3. Query Engine (`aegisvec-query`)

**Responsibilities:**
- Query plan generation
- Multi-segment query execution
- Top-k merging across segments
- LAQE (Learned Adaptive Query Execution)

**Query Execution Strategies:**

1. **BruteForce**: Linear scan with SIMD distance computation
2. **HnswIndex**: Graph-based approximate search
3. **HybridFilterFirst**: Apply metadata filter, then vector search
4. **HybridVectorFirst**: Vector search with large k, then filter

**LAQE Optimizer:**

- Contextual bandit (epsilon-greedy) for plan selection
- Records telemetry: query features → plan → latency
- Learns optimal strategy per query pattern
- SQLite-backed telemetry for offline analysis

### 4. Distributed Layer (`aegisvec-distributed`)

**Design (Planned):**

- Hash-based sharding by vector ID or tenant
- Raft consensus per shard group
- Leader handles writes; followers replicate
- Query fan-out/fan-in with global top-k merge

### 5. Observability (`aegisvec-observability`)

**Metrics (Prometheus):**
- `aegisvec_inserts_total`
- `aegisvec_queries_total`
- `aegisvec_query_duration_ms` (histogram)
- `aegisvec_segments_total`
- `aegisvec_laqe_plan_selections_total`

**Tracing:**
- OpenTelemetry-compatible
- Structured JSON logs
- Distributed trace propagation (future)

## Key Algorithms

### HNSW Graph Construction

```
INSERT(vector):
  level = random_level()
  entry = find_entry_point()
  
  for layer in (max_level...level+1):
    entry = search_layer(vector, entry, ef=1, layer)
  
  for layer in (level...0):
    candidates = search_layer(vector, entry, ef_construction, layer)
    neighbors = select_m_neighbors(candidates)
    add_bidirectional_links(vector, neighbors, layer)
    prune_connections(neighbors, M)
```

### LSM-Style Compaction

```
COMPACT():
  segments = select_segments_for_compaction()
  
  vectors = []
  for segment in segments:
    for vector in segment:
      if not tombstone(vector.id):
        vectors.append(vector)
  
  new_segment = write_segment(vectors)
  atomic_swap_manifest(new_segment, segments)
  delete_old_segments(segments)
```

### LAQE Bandit Selection

```
SELECT_PLAN(query):
  if random() < epsilon:
    plan = random_plan()  # Explore
  else:
    plan = best_plan()     # Exploit
  
  result = execute(plan, query)
  
  reward = -result.latency_ms
  update_stats(plan, reward)
  
  return result
```

## Performance Characteristics

| Operation | Complexity | Latency (p99) |
|-----------|-----------|---------------|
| Insert (with WAL) | O(1) | <5ms |
| Brute-force search | O(N·D) | ~50ms (100K vectors) |
| HNSW search | O(log N·M) | <10ms (100K vectors) |
| Compaction | O(N·log N) | ~1s (background) |

## Scalability Limits

- **Single node**: 1M+ vectors, 1K+ QPS
- **Cluster (3 nodes)**: 10M+ vectors, 10K+ QPS
- **Storage**: Limited by disk (segments are mmap'd)

## Trade-offs

| Decision | Benefit | Cost |
|----------|---------|------|
| Append-only segments | Fast writes, zero-copy reads | Compaction overhead |
| HNSW index | Fast approximate search | Memory overhead, build time |
| LAQE optimizer | Adaptive performance | Exploration overhead |
| WAL fsync policy | Configurable durability/latency | Complexity |

## Future Optimizations

1. **SIMD acceleration**: AVX2/NEON for distance computation
2. **Quantization**: Product Quantization (PQ) for compression
3. **GPU support**: CUDA kernels for batch queries
4. **Streaming replication**: Lower latency than Raft snapshots
5. **Query compilation**: JIT for filter expressions
