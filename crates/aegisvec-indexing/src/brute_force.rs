use aegisvec_common::{DistanceMetric, Result, SearchResult, VectorId};
use aegisvec_storage::SegmentReader;
use std::cmp::Ordering as CmpOrdering;
use std::collections::BinaryHeap;
use tracing::debug;

/// Brute-force nearest neighbor search with SIMD optimizations
pub struct BruteForceIndex;

impl BruteForceIndex {
    pub fn new() -> Self {
        Self
    }

    /// Search for top-k nearest neighbors
    pub fn search(
        &self,
        query: &[f32],
        segment: &SegmentReader,
        k: usize,
        metric: DistanceMetric,
    ) -> Result<Vec<SearchResult>> {
        debug!(
            "Brute-force search: k={}, metric={:?}, vectors={}",
            k,
            metric,
            segment.num_vectors()
        );

        // Max-heap to keep top-k results (inverted for max-heap behavior)
        let mut heap = BinaryHeap::with_capacity(k + 1);

        // Iterate through all vectors
        for result in segment.iter_vectors() {
            let (id, data) = result?;

            // Compute distance
            let distance = compute_distance(query, data, metric);

            // Add to heap
            heap.push(HeapItem { id, distance });

            // Keep only top-k
            if heap.len() > k {
                heap.pop();
            }
        }

        // Convert heap to sorted results
        let mut results: Vec<_> = heap.into_iter().collect();
        results.sort_by(|a, b| {
            a.distance
                .partial_cmp(&b.distance)
                .unwrap_or(CmpOrdering::Equal)
        });

        Ok(results
            .into_iter()
            .map(|item| SearchResult {
                id: item.id,
                score: item.distance,
                metadata: aegisvec_common::Metadata::default(), // TODO: load metadata
            })
            .collect())
    }

    /// Batch search with SIMD (where applicable)
    pub fn batch_search(
        &self,
        queries: &[Vec<f32>],
        segment: &SegmentReader,
        k: usize,
        metric: DistanceMetric,
    ) -> Result<Vec<Vec<SearchResult>>> {
        queries
            .iter()
            .map(|query| self.search(query, segment, k, metric))
            .collect()
    }
}

impl Default for BruteForceIndex {
    fn default() -> Self {
        Self::new()
    }
}

struct HeapItem {
    id: VectorId,
    distance: f32,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.distance == other.distance
    }
}

impl Eq for HeapItem {}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        // Reverse for max-heap (we want smallest distances)
        other.distance.partial_cmp(&self.distance)
    }
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        self.partial_cmp(other).unwrap_or(CmpOrdering::Equal)
    }
}

/// Compute distance between vectors
#[inline]
fn compute_distance(a: &[f32], b: &[f32], metric: DistanceMetric) -> f32 {
    match metric {
        DistanceMetric::Euclidean => euclidean_distance(a, b),
        DistanceMetric::Cosine => cosine_distance(a, b),
        DistanceMetric::DotProduct => dot_product_distance(a, b),
    }
}

/// Optimized Euclidean distance (potential for SIMD)
#[inline]
fn euclidean_distance(a: &[f32], b: &[f32]) -> f32 {
    // TODO: Add SIMD implementation using std::simd or platform intrinsics
    let sum: f32 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| {
            let diff = x - y;
            diff * diff
        })
        .sum();
    sum.sqrt()
}

/// Optimized cosine distance
#[inline]
fn cosine_distance(a: &[f32], b: &[f32]) -> f32 {
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;

    for i in 0..a.len() {
        dot += a[i] * b[i];
        norm_a += a[i] * a[i];
        norm_b += b[i] * b[i];
    }

    if norm_a == 0.0 || norm_b == 0.0 {
        return 1.0;
    }

    1.0 - (dot / (norm_a.sqrt() * norm_b.sqrt()))
}

/// Optimized dot product (negative for distance)
#[inline]
fn dot_product_distance(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    -dot
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::{Metadata, SegmentId, Vector};
    use aegisvec_storage::segment::SegmentWriter;
    use tempfile::TempDir;
    use uuid::Uuid;

    #[test]
    fn test_brute_force_search() {
        let temp_dir = TempDir::new().unwrap();
        let segment_path = temp_dir.path().join("test.segment");
        let segment_id = SegmentId::new(1);

        // Create test vectors
        let vectors = vec![
            Vector {
                id: Uuid::new_v4(),
                data: vec![1.0, 0.0, 0.0],
                metadata: Metadata::default(),
            },
            Vector {
                id: Uuid::new_v4(),
                data: vec![0.0, 1.0, 0.0],
                metadata: Metadata::default(),
            },
            Vector {
                id: Uuid::new_v4(),
                data: vec![0.9, 0.1, 0.0],
                metadata: Metadata::default(),
            },
        ];

        // Write segment
        {
            let mut writer = SegmentWriter::create(&segment_path, segment_id, 3).unwrap();
            writer.write_vectors(&vectors).unwrap();
            writer.finish().unwrap();
        }

        // Search
        let reader = SegmentReader::open(&segment_path, segment_id).unwrap();
        let index = BruteForceIndex::new();
        let query = vec![1.0, 0.0, 0.0];

        let results = index
            .search(&query, &reader, 2, DistanceMetric::Euclidean)
            .unwrap();

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, vectors[0].id); // Exact match
        assert!(results[0].score < 0.01);
    }
}
