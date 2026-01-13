# AegisVec Operations Guide

## Installation

### From Source

```bash
git clone https://github.com/yourusername/aegisvec.git
cd aegisvec
cargo build --release
```

### Docker

```bash
docker pull aegisvec:latest
docker run -p 50051:50051 -p 9090:9090 aegisvec:latest
```

### Kubernetes

```bash
kubectl apply -f k8s/deployment.yaml
```

## Configuration

Edit `config.json`:

```json
{
  "storage": {
    "data_dir": "./data",
    "wal_dir": "./wal",
    "segment_size_mb": 128,
    "memtable_size_mb": 64,
    "fsync_policy": {"Interval": 100}
  },
  "indexing": {
    "hnsw_m": 16,
    "hnsw_ef_construction": 200,
    "hnsw_ef_search": 100
  },
  "query": {
    "enable_laqe": true,
    "query_timeout_ms": 5000
  }
}
```

### Key Parameters

- **segment_size_mb**: Target size for segment files (128-256 MB recommended)
- **memtable_size_mb**: Memory buffer size before flush (64-128 MB recommended)
- **fsync_policy**: 
  - `"Always"`: Fsync on every write (safest, slowest)
  - `{"Interval": 100}`: Fsync every 100ms (balanced)
  - `"Never"`: No explicit fsync (fastest, least durable)
- **hnsw_m**: Connections per node (16-32 typical)
- **hnsw_ef_construction**: Build-time accuracy (200-400 typical)
- **hnsw_ef_search**: Query-time accuracy (100-200 typical)

## Running the Server

```bash
# Development
cargo run --bin aegisvec-server

# Production
./target/release/aegisvec-server --config config.json
```

## Monitoring

### Metrics

Access Prometheus metrics at `http://localhost:9090/metrics`

Key metrics:
- `aegisvec_inserts_total`: Total insert operations
- `aegisvec_queries_total`: Total query operations
- `aegisvec_query_duration_ms`: Query latency histogram
- `aegisvec_segments_total`: Number of segments
- `aegisvec_memtable_size_bytes`: Current memtable size

### Grafana Dashboard

Import the dashboard from `grafana/dashboard.json`

Panels:
- Query latency (p50, p95, p99)
- Insert throughput
- Segment count over time
- LAQE plan distribution
- Memory usage

### Logs

Structured JSON logs with configurable levels:

```bash
RUST_LOG=info,aegisvec=debug ./aegisvec-server
```

## Backup and Recovery

### Backup

1. Stop writes (or accept minor inconsistency)
2. Copy data directory:
   ```bash
   tar czf backup-$(date +%Y%m%d).tar.gz data/ wal/
   ```
3. Resume writes

### Recovery

1. Stop server
2. Restore data:
   ```bash
   tar xzf backup-YYYYMMDD.tar.gz
   ```
3. Start server (WAL replay automatic)

## Performance Tuning

### Write-Heavy Workload

- Increase `memtable_size_mb` to 128-256 MB
- Use `fsync_policy: {"Interval": 500}` or higher
- Monitor `aegisvec_wal_sync_duration_ms`

### Read-Heavy Workload

- Enable HNSW indexes
- Tune `ef_search` based on recall requirements
- Consider larger `segment_size_mb` (fewer segments = fewer seeks)

### Hybrid Workload

- Use default configuration
- Monitor LAQE plan distribution
- Adjust based on telemetry

## Troubleshooting

### High Query Latency

**Check:**
- Number of segments (compaction needed?)
- HNSW index presence
- LAQE telemetry (which plans are chosen?)

**Solutions:**
- Trigger manual compaction
- Build HNSW indexes
- Increase `ef_search` if recall is low

### High Memory Usage

**Check:**
- Memtable size
- Number of segments in memory

**Solutions:**
- Reduce `memtable_size_mb`
- Trigger flush
- Increase compaction frequency

### Data Corruption

**Check:**
- WAL integrity
- Segment checksums

**Recovery:**
- Restore from backup
- Replay WAL manually

### WAL Growing Unbounded

**Cause:** Flush not triggered

**Solutions:**
- Reduce `memtable_size_mb`
- Check for errors in flush task
- Manual flush trigger

## Capacity Planning

### Storage

```
Total Storage = (Num Vectors) × (Dimension × 4 bytes) × 1.3
                + Metadata overhead
                + WAL (2× memtable_size_mb)
```

Example: 1M vectors, 384D
```
Storage = 1M × (384 × 4) × 1.3 + 128 MB
        ≈ 2 GB
```

### Memory

```
Memory = memtable_size_mb 
       + (HNSW index per segment if enabled)
       + OS page cache
```

Recommended: 4-8 GB per million vectors

### CPU

- 2-4 cores for single node
- More cores help with:
  - Compaction (background)
  - Parallel query execution
  - Multiple concurrent clients

## Scaling

### Vertical Scaling

- Add more CPU cores (parallel queries)
- Add more memory (larger memtable, more page cache)
- Use faster storage (NVMe SSD)

### Horizontal Scaling

- Deploy multiple nodes with sharding (future)
- Use load balancer for read queries
- Raft replication for HA (future)

## Security

### Network

- Use TLS for gRPC (configure in server)
- Firewall ports 50051, 9090

### Authentication

- Implement API key validation (add to gRPC interceptor)
- Use Kubernetes RBAC for cluster access

### Data

- Encrypt data at rest (filesystem-level)
- Encrypt backups

## Best Practices

1. **Monitor continuously**: Set up alerts for p99 latency, error rates
2. **Test recovery**: Regularly test backup/restore procedures
3. **Capacity planning**: Monitor growth trends, plan ahead
4. **Gradual rollout**: Test new versions in staging first
5. **Document changes**: Keep operational runbook updated
