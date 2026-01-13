use aegisvec_common::{Query, Result};
use crate::planner::{QueryPlan, QueryPlanner, ExecutionStrategy};
use parking_lot::RwLock;
use rand::Rng;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tracing::{debug, info, warn};

/// Query features for cost model
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryFeatures {
    pub dimension: usize,
    pub top_k: usize,
    pub has_filter: bool,
    pub num_segments: usize,
    pub total_vectors: usize,
}

/// Query execution telemetry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryTelemetry {
    pub features: QueryFeatures,
    pub plan: QueryPlan,
    pub latency_ms: f64,
    pub num_results: usize,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

/// Learned Adaptive Query Execution optimizer
/// 
/// Uses contextual bandits (epsilon-greedy) to learn which plan is best
/// Stores telemetry in SQLite for analysis
pub struct LaqeOptimizer {
    planner: QueryPlanner,
    telemetry_db: Arc<RwLock<Connection>>,
    
    // Bandit state: strategy -> (total_reward, count)
    bandit_stats: Arc<RwLock<HashMap<ExecutionStrategy, (f64, usize)>>>,
    
    epsilon: f64, // Exploration rate
    enabled: bool,
}

impl LaqeOptimizer {
    pub fn new<P: AsRef<Path>>(
        planner: QueryPlanner,
        telemetry_path: P,
        enabled: bool,
    ) -> Result<Self> {
        let conn = Connection::open(telemetry_path.as_ref())
            .map_err(|e| aegisvec_common::AegisError::Internal(format!("Failed to open telemetry DB: {}", e)))?;

        // Create telemetry table
        conn.execute(
            "CREATE TABLE IF NOT EXISTS query_telemetry (
                id INTEGER PRIMARY KEY,
                dimension INTEGER,
                top_k INTEGER,
                has_filter INTEGER,
                num_segments INTEGER,
                total_vectors INTEGER,
                strategy TEXT,
                use_index INTEGER,
                filter_first INTEGER,
                latency_ms REAL,
                num_results INTEGER,
                timestamp TEXT
            )",
            [],
        )
        .map_err(|e| aegisvec_common::AegisError::Internal(format!("Failed to create table: {}", e)))?;

        info!("LAQE optimizer initialized (enabled: {})", enabled);

        Ok(Self {
            planner,
            telemetry_db: Arc::new(RwLock::new(conn)),
            bandit_stats: Arc::new(RwLock::new(HashMap::new())),
            epsilon: 0.1, // 10% exploration
            enabled,
        })
    }

    /// Select best plan using learned model + bandit
    pub fn select_plan(&self, query: &Query, num_vectors: usize, num_segments: usize) -> QueryPlan {
        if !self.enabled {
            // Fallback to heuristic
            let plans = self.planner.generate_plans(query, num_vectors);
            return self.planner.select_plan_heuristic(&plans);
        }

        let features = QueryFeatures {
            dimension: query.vector.len(),
            top_k: query.top_k,
            has_filter: query.filter.is_some(),
            num_segments,
            total_vectors: num_vectors,
        };

        // Generate candidate plans
        let plans = self.planner.generate_plans(query, num_vectors);

        if plans.is_empty() {
            warn!("No plans generated, using brute force");
            return QueryPlan {
                strategy: ExecutionStrategy::BruteForce,
                use_index: false,
                filter_first: false,
                estimated_cost: f64::MAX,
            };
        }

        // Epsilon-greedy selection
        let mut rng = rand::thread_rng();
        let explore = rng.gen::<f64>() < self.epsilon;

        let selected_plan = if explore {
            // Exploration: random plan
            let idx = rng.gen_range(0..plans.len());
            debug!("LAQE: Exploring with plan {}", idx);
            plans[idx].clone()
        } else {
            // Exploitation: best known plan
            self.select_best_plan(&plans, &features)
        };

        debug!("LAQE selected strategy: {:?}", selected_plan.strategy);
        selected_plan
    }

    /// Select best plan based on bandit statistics
    fn select_best_plan(&self, plans: &[QueryPlan], _features: &QueryFeatures) -> QueryPlan {
        let stats = self.bandit_stats.read();

        let mut best_plan = plans[0].clone();
        let mut best_score = f64::MIN;

        for plan in plans {
            let score = if let Some((total_reward, count)) = stats.get(&plan.strategy) {
                if *count == 0 {
                    0.0
                } else {
                    // Average reward (negative latency)
                    total_reward / (*count as f64)
                }
            } else {
                // Unknown strategy, give it a chance
                0.0
            };

            if score > best_score {
                best_score = score;
                best_plan = plan.clone();
            }
        }

        debug!("LAQE: Best plan score: {}", best_score);
        best_plan
    }

    /// Record query execution telemetry
    pub fn record_execution(
        &self,
        features: QueryFeatures,
        plan: QueryPlan,
        latency_ms: f64,
        num_results: usize,
    ) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }

        let telemetry = QueryTelemetry {
            features: features.clone(),
            plan: plan.clone(),
            latency_ms,
            num_results,
            timestamp: chrono::Utc::now(),
        };

        // Update bandit statistics
        {
            let mut stats = self.bandit_stats.write();
            let entry = stats.entry(plan.strategy).or_insert((0.0, 0));
            
            // Reward is negative latency (we want to minimize latency)
            let reward = -latency_ms;
            entry.0 += reward;
            entry.1 += 1;

            debug!(
                "LAQE: Updated stats for {:?}: avg_reward={:.2}, count={}",
                plan.strategy,
                entry.0 / (entry.1 as f64),
                entry.1
            );
        }

        // Store in database
        let db = self.telemetry_db.write();
        db.execute(
            "INSERT INTO query_telemetry 
             (dimension, top_k, has_filter, num_segments, total_vectors, 
              strategy, use_index, filter_first, latency_ms, num_results, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                features.dimension,
                features.top_k,
                features.has_filter as i32,
                features.num_segments,
                features.total_vectors,
                format!("{:?}", plan.strategy),
                plan.use_index as i32,
                plan.filter_first as i32,
                latency_ms,
                num_results,
                telemetry.timestamp.to_rfc3339(),
            ],
        )
        .map_err(|e| aegisvec_common::AegisError::Internal(format!("Failed to insert telemetry: {}", e)))?;

        Ok(())
    }

    /// Get statistics summary
    pub fn get_stats_summary(&self) -> HashMap<String, (f64, usize)> {
        let stats = self.bandit_stats.read();
        stats
            .iter()
            .map(|(strategy, (reward, count))| {
                (
                    format!("{:?}", strategy),
                    (*reward / (*count as f64), *count),
                )
            })
            .collect()
    }

    /// Export telemetry for offline analysis
    pub fn export_telemetry(&self, limit: usize) -> Result<Vec<QueryTelemetry>> {
        let db = self.telemetry_db.read();
        
        let mut stmt = db
            .prepare(
                "SELECT dimension, top_k, has_filter, num_segments, total_vectors,
                        strategy, use_index, filter_first, latency_ms, num_results, timestamp
                 FROM query_telemetry
                 ORDER BY id DESC
                 LIMIT ?1",
            )
            .map_err(|e| aegisvec_common::AegisError::Internal(e.to_string()))?;

        let telemetry_iter = stmt
            .query_map(params![limit], |row| {
                Ok(QueryTelemetry {
                    features: QueryFeatures {
                        dimension: row.get(0)?,
                        top_k: row.get(1)?,
                        has_filter: row.get::<_, i32>(2)? != 0,
                        num_segments: row.get(3)?,
                        total_vectors: row.get(4)?,
                    },
                    plan: QueryPlan {
                        strategy: parse_strategy(&row.get::<_, String>(5)?),
                        use_index: row.get::<_, i32>(6)? != 0,
                        filter_first: row.get::<_, i32>(7)? != 0,
                        estimated_cost: 0.0,
                    },
                    latency_ms: row.get(8)?,
                    num_results: row.get(9)?,
                    timestamp: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(10)?)
                        .unwrap()
                        .with_timezone(&chrono::Utc),
                })
            })
            .map_err(|e| aegisvec_common::AegisError::Internal(e.to_string()))?;

        let mut results = Vec::new();
        for item in telemetry_iter {
            results.push(item.map_err(|e| aegisvec_common::AegisError::Internal(e.to_string()))?);
        }

        Ok(results)
    }
}

fn parse_strategy(s: &str) -> ExecutionStrategy {
    match s {
        "BruteForce" => ExecutionStrategy::BruteForce,
        "HnswIndex" => ExecutionStrategy::HnswIndex,
        "HybridFilterFirst" => ExecutionStrategy::HybridFilterFirst,
        "HybridVectorFirst" => ExecutionStrategy::HybridVectorFirst,
        _ => ExecutionStrategy::BruteForce,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::{DistanceMetric, QueryConfig};
    use tempfile::TempDir;

    #[test]
    fn test_laqe_optimizer() {
        let temp_dir = TempDir::new().unwrap();
        let telemetry_path = temp_dir.path().join("telemetry.db");

        let config = QueryConfig::default();
        let planner = QueryPlanner::new(config);
        let optimizer = LaqeOptimizer::new(planner, &telemetry_path, true).unwrap();

        let query = Query {
            vector: vec![1.0, 2.0, 3.0],
            top_k: 10,
            filter: None,
            metric: DistanceMetric::Euclidean,
        };

        // Select a plan
        let plan = optimizer.select_plan(&query, 10000, 3);
        assert!(matches!(
            plan.strategy,
            ExecutionStrategy::BruteForce | ExecutionStrategy::HnswIndex
        ));

        // Record execution
        let features = QueryFeatures {
            dimension: 3,
            top_k: 10,
            has_filter: false,
            num_segments: 3,
            total_vectors: 10000,
        };

        optimizer
            .record_execution(features, plan, 5.5, 10)
            .unwrap();

        // Check stats
        let stats = optimizer.get_stats_summary();
        assert!(!stats.is_empty());
    }
}
