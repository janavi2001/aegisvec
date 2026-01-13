use aegisvec_common::{AegisConfig, Metadata, Query, Vector};
use aegisvec_observability::{init_tracing, MetricsExporter};
use aegisvec_query::{LaqeOptimizer, QueryExecutor, QueryPlanner};
use aegisvec_storage::StorageEngine;
use anyhow::Result;
use clap::Parser;
use std::sync::Arc;
use tokio::signal;
use tracing::{error, info};

#[derive(Parser, Debug)]
#[command(name = "aegisvec-server")]
#[command(about = "AegisVec Vector Segment Engine Server", long_about = None)]
struct Args {
    /// Configuration file path
    #[arg(short, long, default_value = "config.json")]
    config: String,

    /// Server address
    #[arg(short, long, default_value = "127.0.0.1:50051")]
    addr: String,

    /// Metrics port
    #[arg(short, long, default_value = "9090")]
    metrics_port: u16,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Parse arguments
    let args = Args::parse();

    // Initialize tracing
    init_tracing();

    info!("Starting AegisVec Server...");

    // Load configuration
    let config = load_config(&args.config)?;

    // Initialize metrics exporter
    MetricsExporter::init(args.metrics_port)?;

    // Initialize storage engine
    let storage = Arc::new(StorageEngine::new(config.storage.clone()).await?);
    info!("Storage engine initialized");

    // Initialize query executor
    let executor = Arc::new(QueryExecutor::new(config.query.clone()));
    info!("Query executor initialized");

    // Initialize LAQE optimizer
    let planner = QueryPlanner::new(config.query.clone());
    let laqe = Arc::new(
        LaqeOptimizer::new(planner, "./telemetry.db", config.query.enable_laqe)?
    );
    info!("LAQE optimizer initialized");

    // Create server instance
    let server = AegisVecServer {
        storage,
        executor,
        laqe,
        config: config.clone(),
    };

    info!("AegisVec Server ready on {}", args.addr);
    info!("Metrics available at http://localhost:{}/metrics", args.metrics_port);

    // Run demo workload
    run_demo_workload(&server).await?;

    // Wait for shutdown signal
    signal::ctrl_c().await?;
    info!("Shutting down...");

    server.storage.shutdown().await?;
    info!("Server stopped");

    Ok(())
}

struct AegisVecServer {
    storage: Arc<StorageEngine>,
    executor: Arc<QueryExecutor>,
    laqe: Arc<LaqeOptimizer>,
    config: AegisConfig,
}

impl AegisVecServer {
    async fn insert(&self, vector: Vector) -> Result<()> {
        let start = std::time::Instant::now();
        self.storage.insert(vector).await?;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        aegisvec_observability::metrics::record_insert(elapsed);
        Ok(())
    }

    async fn query(&self, query: Query) -> Result<Vec<aegisvec_common::SearchResult>> {
        let start = std::time::Instant::now();

        // Get segments
        let segments = self.storage.get_segments();
        let num_vectors: usize = segments.iter().map(|s| s.num_vectors()).sum();

        // Select query plan using LAQE
        let plan = self.laqe.select_plan(&query, num_vectors, segments.len());
        aegisvec_observability::metrics::record_laqe_plan_selection(&format!("{:?}", plan.strategy));

        // Execute query
        let results = self.executor.execute(&query, &plan, &segments).await?;

        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        aegisvec_observability::metrics::record_query(elapsed, results.len());

        // Record telemetry for LAQE
        let features = aegisvec_query::laqe::QueryFeatures {
            dimension: query.vector.len(),
            top_k: query.top_k,
            has_filter: query.filter.is_some(),
            num_segments: segments.len(),
            total_vectors: num_vectors,
        };
        self.laqe.record_execution(features, plan, elapsed, results.len())?;

        Ok(results)
    }
}

async fn run_demo_workload(server: &AegisVecServer) -> Result<()> {
    info!("Running demo workload...");

    // Insert some test vectors
    for i in 0..100 {
        let vector = Vector {
            id: uuid::Uuid::new_v4(),
            data: vec![
                (i as f32) / 100.0,
                ((i * 2) as f32) / 100.0,
                ((i * 3) as f32) / 100.0,
            ],
            metadata: Metadata::default(),
        };

        server.insert(vector).await?;

        if (i + 1) % 10 == 0 {
            info!("Inserted {} vectors", i + 1);
        }
    }

    // Run some queries
    for i in 0..10 {
        let query = Query {
            vector: vec![0.5, 0.5, 0.5],
            top_k: 10,
            filter: None,
            metric: aegisvec_common::DistanceMetric::Euclidean,
        };

        let results = server.query(query).await?;
        info!("Query {}: found {} results", i + 1, results.len());
    }

    // Print LAQE statistics
    let stats = server.laqe.get_stats_summary();
    info!("LAQE Statistics:");
    for (strategy, (avg_reward, count)) in stats {
        info!("  {}: avg_reward={:.2}, count={}", strategy, avg_reward, count);
    }

    Ok(())
}

fn load_config(path: &str) -> Result<AegisConfig> {
    if std::path::Path::new(path).exists() {
        let contents = std::fs::read_to_string(path)?;
        let config: AegisConfig = serde_json::from_str(&contents)?;
        Ok(config)
    } else {
        info!("Config file not found, using defaults");
        Ok(AegisConfig::default())
    }
}
