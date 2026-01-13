use aegisvec_common::{Query, QueryConfig, Result};
use serde::{Deserialize, Serialize};
use tracing::debug;

/// Query execution plan
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryPlan {
    pub strategy: ExecutionStrategy,
    pub use_index: bool,
    pub filter_first: bool,
    pub estimated_cost: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionStrategy {
    BruteForce,
    HnswIndex,
    HybridFilterFirst,
    HybridVectorFirst,
}

/// Query planner - generates execution plans
pub struct QueryPlanner {
    config: QueryConfig,
}

impl QueryPlanner {
    pub fn new(config: QueryConfig) -> Self {
        Self { config }
    }

    /// Generate candidate execution plans
    pub fn generate_plans(&self, query: &Query, num_vectors: usize) -> Vec<QueryPlan> {
        let mut plans = Vec::new();

        // Plan 1: Brute force (baseline)
        plans.push(QueryPlan {
            strategy: ExecutionStrategy::BruteForce,
            use_index: false,
            filter_first: false,
            estimated_cost: self.estimate_brute_force_cost(num_vectors, query.top_k),
        });

        // Plan 2: HNSW index (if available)
        if num_vectors > 1000 {
            plans.push(QueryPlan {
                strategy: ExecutionStrategy::HnswIndex,
                use_index: true,
                filter_first: false,
                estimated_cost: self.estimate_hnsw_cost(query.top_k),
            });
        }

        // Plan 3: Hybrid filter-first
        if query.filter.is_some() {
            let estimated_selectivity = self.estimate_filter_selectivity(num_vectors);
            plans.push(QueryPlan {
                strategy: ExecutionStrategy::HybridFilterFirst,
                use_index: false,
                filter_first: true,
                estimated_cost: self.estimate_filter_first_cost(
                    num_vectors,
                    estimated_selectivity,
                    query.top_k,
                ),
            });

            // Plan 4: Hybrid vector-first
            plans.push(QueryPlan {
                strategy: ExecutionStrategy::HybridVectorFirst,
                use_index: true,
                filter_first: false,
                estimated_cost: self.estimate_vector_first_cost(query.top_k, estimated_selectivity),
            });
        }

        debug!("Generated {} query plans", plans.len());
        plans
    }

    /// Select best plan using simple heuristics
    pub fn select_plan_heuristic(&self, plans: &[QueryPlan]) -> QueryPlan {
        plans
            .iter()
            .min_by(|a, b| {
                a.estimated_cost
                    .partial_cmp(&b.estimated_cost)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
            .unwrap_or_else(|| QueryPlan {
                strategy: ExecutionStrategy::BruteForce,
                use_index: false,
                filter_first: false,
                estimated_cost: f64::MAX,
            })
    }

    fn estimate_brute_force_cost(&self, num_vectors: usize, k: usize) -> f64 {
        // Cost model: linear scan + top-k maintenance
        (num_vectors as f64) * 1.0 + (k as f64 * num_vectors as f64).log2()
    }

    fn estimate_hnsw_cost(&self, k: usize) -> f64 {
        // Cost model: logarithmic search
        (k as f64) * 10.0 // HNSW is ~10x cost per comparison but fewer comparisons
    }

    fn estimate_filter_first_cost(
        &self,
        num_vectors: usize,
        selectivity: f64,
        k: usize,
    ) -> f64 {
        let filtered_vectors = (num_vectors as f64 * selectivity) as usize;
        self.estimate_brute_force_cost(filtered_vectors, k) + (num_vectors as f64 * 0.1)
    }

    fn estimate_vector_first_cost(&self, k: usize, selectivity: f64) -> f64 {
        self.estimate_hnsw_cost(k) + (k as f64 / selectivity)
    }

    fn estimate_filter_selectivity(&self, _num_vectors: usize) -> f64 {
        // Conservative estimate: assume 10% selectivity
        // In production, use statistics from metadata indexes
        0.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::{DistanceMetric, Filter, MetadataValue};

    #[test]
    fn test_plan_generation() {
        let config = QueryConfig::default();
        let planner = QueryPlanner::new(config);

        let query = Query {
            vector: vec![1.0, 2.0, 3.0],
            top_k: 10,
            filter: Some(Filter::Eq {
                field: "country".to_string(),
                value: MetadataValue::String("US".to_string()),
            }),
            metric: DistanceMetric::Euclidean,
        };

        let plans = planner.generate_plans(&query, 10000);
        assert!(!plans.is_empty());

        let best_plan = planner.select_plan_heuristic(&plans);
        assert!(best_plan.estimated_cost < f64::MAX);
    }
}
