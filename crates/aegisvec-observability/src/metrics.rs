use metrics::{counter, gauge, histogram};
use metrics_exporter_prometheus::PrometheusBuilder;
use std::net::SocketAddr;
use tracing::info;

pub struct MetricsExporter;

impl MetricsExporter {
    pub fn init(port: u16) -> aegisvec_common::Result<()> {
        let addr: SocketAddr = format!("0.0.0.0:{}", port)
            .parse()
            .map_err(|e| aegisvec_common::AegisError::Config(format!("Invalid metrics port: {}", e)))?;

        PrometheusBuilder::new()
            .with_http_listener(addr)
            .install()
            .map_err(|e| aegisvec_common::AegisError::Internal(format!("Failed to install metrics: {}", e)))?;

        info!("Metrics server listening on {}", addr);
        Ok(())
    }
}

// Metric recording functions

pub fn record_insert(duration_ms: f64) {
    counter!("aegisvec_inserts_total").increment(1);
    histogram!("aegisvec_insert_duration_ms").record(duration_ms);
}

pub fn record_query(duration_ms: f64, num_results: usize) {
    counter!("aegisvec_queries_total").increment(1);
    histogram!("aegisvec_query_duration_ms").record(duration_ms);
    histogram!("aegisvec_query_results").record(num_results as f64);
}

pub fn record_flush(duration_ms: f64, num_vectors: usize) {
    counter!("aegisvec_flushes_total").increment(1);
    histogram!("aegisvec_flush_duration_ms").record(duration_ms);
    gauge!("aegisvec_vectors_flushed").set(num_vectors as f64);
}

pub fn record_compaction(duration_ms: f64, segments_compacted: usize) {
    counter!("aegisvec_compactions_total").increment(1);
    histogram!("aegisvec_compaction_duration_ms").record(duration_ms);
    gauge!("aegisvec_segments_compacted").set(segments_compacted as f64);
}

pub fn record_wal_sync(duration_ms: f64) {
    counter!("aegisvec_wal_syncs_total").increment(1);
    histogram!("aegisvec_wal_sync_duration_ms").record(duration_ms);
}

pub fn record_segment_count(count: usize) {
    gauge!("aegisvec_segments_total").set(count as f64);
}

pub fn record_memtable_size(size_bytes: usize) {
    gauge!("aegisvec_memtable_size_bytes").set(size_bytes as f64);
}

pub fn record_laqe_plan_selection(strategy: &str) {
    counter!("aegisvec_laqe_plan_selections_total", "strategy" => strategy.to_string()).increment(1);
}
