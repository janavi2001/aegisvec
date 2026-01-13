use aegisvec_common::{Query, QueryConfig, Result, SearchResult};
use aegisvec_indexing::{BruteForceIndex, HnswIndex, MetadataFilterEngine};
use aegisvec_storage::SegmentReader;
use crate::planner::{ExecutionStrategy, QueryPlan};
use parking_lot::RwLock;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;
use tracing::{debug, info};

/// Query executor - runs query plans
pub struct QueryExecutor {
    config: QueryConfig,
    brute_force: BruteForceIndex,
    hnsw_indexes: Arc<RwLock<std::collections::HashMap<aegisvec_common::SegmentId, Arc<HnswIndex>>>>,
}

impl QueryExecutor {
    pub fn new(config: QueryConfig) -> Self {
        Self {
            config,
            brute_force: BruteForceIndex::new(),
            hnsw_indexes: Arc::new(RwLock::new(std::collections::HashMap::new())),
        }
    }

    /// Execute a query with the given plan
    pub async fn execute(
        &self,
        query: &Query,
        plan: &QueryPlan,
        segments: &[Arc<SegmentReader>],
    ) -> Result<Vec<SearchResult>> {
        debug!("Executing query with strategy: {:?}", plan.strategy);

        let start = std::time::Instant::now();

        let results = match plan.strategy {
            ExecutionStrategy::BruteForce => self.execute_brute_force(query, segments).await?,
            ExecutionStrategy::HnswIndex => self.execute_hnsw(query, segments).await?,
            ExecutionStrategy::HybridFilterFirst => {
                self.execute_hybrid_filter_first(query, segments).await?
            }
            ExecutionStrategy::HybridVectorFirst => {
                self.execute_hybrid_vector_first(query, segments).await?
            }
        };

        let elapsed = start.elapsed();
        info!(
            "Query executed in {:?}, returned {} results",
            elapsed,
            results.len()
        );

        Ok(results)
    }

    /// Execute brute-force search across all segments
    async fn execute_brute_force(
        &self,
        query: &Query,
        segments: &[Arc<SegmentReader>],
    ) -> Result<Vec<SearchResult>> {
        let mut all_results = Vec::new();

        for segment in segments {
            let segment_results = self.brute_force.search(
                &query.vector,
                segment,
                query.top_k * 2, // Over-fetch for merging
                query.metric,
            )?;
            all_results.extend(segment_results);
        }

        // Apply filter if present
        if let Some(ref filter) = query.filter {
            all_results = self.apply_filter(all_results, filter)?;
        }

        // Merge and select top-k
        Ok(self.merge_topk(all_results, query.top_k))
    }

    /// Execute HNSW index search (if available, fallback to brute force)
    async fn execute_hnsw(
        &self,
        query: &Query,
        segments: &[Arc<SegmentReader>],
    ) -> Result<Vec<SearchResult>> {
        let hnsw_indexes = self.hnsw_indexes.read();
        let mut all_results = Vec::new();

        for segment in segments {
            if let Some(index) = hnsw_indexes.get(&segment.segment_id()) {
                // Use HNSW index
                let results = index.search(&query.vector, query.top_k * 2)?;
                all_results.extend(results);
            } else {
                // Fallback to brute force
                let results = self.brute_force.search(
                    &query.vector,
                    segment,
                    query.top_k * 2,
                    query.metric,
                )?;
                all_results.extend(results);
            }
        }

        // Apply filter if present
        if let Some(ref filter) = query.filter {
            all_results = self.apply_filter(all_results, filter)?;
        }

        Ok(self.merge_topk(all_results, query.top_k))
    }

    /// Execute hybrid query: filter first, then vector search
    async fn execute_hybrid_filter_first(
        &self,
        query: &Query,
        segments: &[Arc<SegmentReader>],
    ) -> Result<Vec<SearchResult>> {
        let filter = query.filter.as_ref().ok_or_else(|| {
            aegisvec_common::AegisError::InvalidArgument("Filter required for hybrid query".to_string())
        })?;

        let mut all_results = Vec::new();

        for segment in segments {
            // Build metadata filter engine for this segment
            let mut filter_engine = MetadataFilterEngine::new();
            
            // TODO: Load metadata from segment
            // For now, we'll do post-filtering
            
            let segment_results = self.brute_force.search(
                &query.vector,
                segment,
                query.top_k * 2,
                query.metric,
            )?;
            
            all_results.extend(segment_results);
        }

        // Apply filter
        let filtered_results = self.apply_filter(all_results, filter)?;

        Ok(self.merge_topk(filtered_results, query.top_k))
    }

    /// Execute hybrid query: vector search first, then filter
    async fn execute_hybrid_vector_first(
        &self,
        query: &Query,
        segments: &[Arc<SegmentReader>],
    ) -> Result<Vec<SearchResult>> {
        let filter = query.filter.as_ref().ok_or_else(|| {
            aegisvec_common::AegisError::InvalidArgument("Filter required for hybrid query".to_string())
        })?;

        // First, do vector search with larger k
        let large_k = query.top_k * 10;
        let mut vector_results = Vec::new();

        for segment in segments {
            let results = self.brute_force.search(
                &query.vector,
                segment,
                large_k,
                query.metric,
            )?;
            vector_results.extend(results);
        }

        // Merge candidates
        let candidates = self.merge_topk(vector_results, large_k);

        // Apply filter to candidates
        let filtered = self.apply_filter(candidates, filter)?;

        Ok(self.merge_topk(filtered, query.top_k))
    }

    /// Apply metadata filter to results (simplified post-filtering)
    fn apply_filter(
        &self,
        results: Vec<SearchResult>,
        _filter: &aegisvec_common::Filter,
    ) -> Result<Vec<SearchResult>> {
        // TODO: Implement actual filter evaluation
        // For now, return all results (filter evaluation needs metadata)
        Ok(results)
    }

    /// Merge results from multiple segments and select top-k
    fn merge_topk(&self, mut results: Vec<SearchResult>, k: usize) -> Vec<SearchResult> {
        if results.is_empty() {
            return results;
        }

        // Use min-heap to maintain top-k (smallest scores)
        let mut heap: BinaryHeap<Reverse<OrderedResult>> = BinaryHeap::with_capacity(k + 1);

        for result in results.drain(..) {
            heap.push(Reverse(OrderedResult(result)));

            if heap.len() > k {
                heap.pop();
            }
        }

        // Extract and sort
        let mut top_k: Vec<_> = heap.into_iter().map(|Reverse(r)| r.0).collect();
        top_k.sort_by(|a, b| {
            a.score
                .partial_cmp(&b.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        top_k
    }
}

// Wrapper for ordering SearchResult by score
struct OrderedResult(SearchResult);

impl PartialEq for OrderedResult {
    fn eq(&self, other: &Self) -> bool {
        self.0.score == other.0.score
    }
}

impl Eq for OrderedResult {}

impl PartialOrd for OrderedResult {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.0.score.partial_cmp(&other.0.score)
    }
}

impl Ord for OrderedResult {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.partial_cmp(other).unwrap_or(std::cmp::Ordering::Equal)
    }
}
