use aegisvec_common::{DistanceMetric, IndexConfig, Result, SearchResult, VectorId};
use parking_lot::RwLock;
use rand::Rng;
use std::cmp::Ordering as CmpOrdering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use tracing::{debug, info};

/// Hierarchical Navigable Small World (HNSW) index
pub struct HnswIndex {
    config: IndexConfig,
    dimension: usize,
    metric: DistanceMetric,
    
    // HNSW graph structure
    layers: RwLock<Vec<HashMap<VectorId, Node>>>,
    vectors: RwLock<HashMap<VectorId, Vec<f32>>>,
    entry_point: RwLock<Option<VectorId>>,
}

struct Node {
    neighbors: Vec<VectorId>,
}

impl HnswIndex {
    pub fn new(dimension: usize, metric: DistanceMetric, config: IndexConfig) -> Self {
        info!(
            "Creating HNSW index: dim={}, M={}, ef_construction={}",
            dimension, config.hnsw_m, config.hnsw_ef_construction
        );

        Self {
            config,
            dimension,
            metric,
            layers: RwLock::new(vec![HashMap::new()]),
            vectors: RwLock::new(HashMap::new()),
            entry_point: RwLock::new(None),
        }
    }

    /// Insert a vector into the index
    pub fn insert(&self, id: VectorId, vector: Vec<f32>) -> Result<()> {
        if vector.len() != self.dimension {
            return Err(aegisvec_common::AegisError::InvalidArgument(format!(
                "Vector dimension mismatch: expected {}, got {}",
                self.dimension,
                vector.len()
            )));
        }

        // Store vector
        self.vectors.write().insert(id, vector.clone());

        // Determine layer for this node
        let level = self.random_level();

        // Ensure we have enough layers
        {
            let mut layers = self.layers.write();
            while layers.len() <= level {
                layers.push(HashMap::new());
            }
        }

        // Get entry point
        let entry = *self.entry_point.read();

        if entry.is_none() {
            // First node
            *self.entry_point.write() = Some(id);
            
            let mut layers = self.layers.write();
            for layer in 0..=level {
                layers[layer].insert(id, Node { neighbors: Vec::new() });
            }
            
            return Ok(());
        }

        let entry = entry.unwrap();

        // Search for nearest neighbors at each layer
        let mut current = entry;
        let layers_read = self.layers.read();
        let max_layer = layers_read.len() - 1;
        drop(layers_read);

        // Top layers: greedy search
        for layer in (level + 1..=max_layer).rev() {
            current = self.search_layer(&vector, current, 1, layer)[0].id;
        }

        // Insert at relevant layers
        for layer in (0..=level).rev() {
            let candidates = self.search_layer(&vector, current, self.config.hnsw_ef_construction, layer);
            
            let m = if layer == 0 {
                self.config.hnsw_m * 2
            } else {
                self.config.hnsw_m
            };

            // Select M nearest neighbors
            let neighbors: Vec<VectorId> = candidates
                .into_iter()
                .take(m)
                .map(|item| item.id)
                .collect();

            // Add bidirectional links
            let mut layers_write = self.layers.write();
            
            layers_write[layer].insert(id, Node {
                neighbors: neighbors.clone(),
            });

            // Add reverse links
            for neighbor_id in neighbors {
                if let Some(neighbor_node) = layers_write[layer].get_mut(&neighbor_id) {
                    if !neighbor_node.neighbors.contains(&id) {
                        neighbor_node.neighbors.push(id);
                        
                        // Prune if too many connections
                        if neighbor_node.neighbors.len() > m {
                            self.prune_connections(&mut neighbor_node.neighbors, &vector, m);
                        }
                    }
                }
            }
            
            drop(layers_write);

            if !candidates.is_empty() {
                current = candidates[0].id;
            }
        }

        Ok(())
    }

    /// Search for k nearest neighbors
    pub fn search(&self, query: &[f32], k: usize) -> Result<Vec<SearchResult>> {
        if query.len() != self.dimension {
            return Err(aegisvec_common::AegisError::InvalidArgument(format!(
                "Query dimension mismatch: expected {}, got {}",
                self.dimension,
                query.len()
            )));
        }

        let entry = *self.entry_point.read();
        
        if entry.is_none() {
            return Ok(Vec::new());
        }

        let entry = entry.unwrap();
        let layers = self.layers.read();
        let max_layer = layers.len() - 1;
        drop(layers);

        // Greedy search through top layers
        let mut current = entry;
        for layer in (1..=max_layer).rev() {
            let candidates = self.search_layer(query, current, 1, layer);
            if !candidates.is_empty() {
                current = candidates[0].id;
            }
        }

        // Search at layer 0 with ef_search
        let ef = self.config.hnsw_ef_search.max(k);
        let candidates = self.search_layer(query, current, ef, 0);

        // Convert to search results
        Ok(candidates
            .into_iter()
            .take(k)
            .map(|item| SearchResult {
                id: item.id,
                score: item.distance,
                metadata: aegisvec_common::Metadata::default(),
            })
            .collect())
    }

    /// Search within a single layer
    fn search_layer(
        &self,
        query: &[f32],
        entry_point: VectorId,
        ef: usize,
        layer: usize,
    ) -> Vec<HeapItem> {
        let mut visited = HashSet::new();
        let mut candidates = BinaryHeap::new();
        let mut results = BinaryHeap::new();

        let entry_dist = self.distance(query, entry_point);
        
        candidates.push(HeapItem {
            id: entry_point,
            distance: -entry_dist, // Negative for min-heap behavior in max-heap
        });
        
        results.push(HeapItem {
            id: entry_point,
            distance: entry_dist,
        });
        
        visited.insert(entry_point);

        while let Some(current) = candidates.pop() {
            let current_id = current.id;
            let current_dist = -current.distance;

            // Stop if we've found enough good candidates
            if let Some(furthest) = results.peek() {
                if current_dist > furthest.distance {
                    break;
                }
            }

            // Explore neighbors
            let layers_read = self.layers.read();
            if let Some(node) = layers_read.get(layer).and_then(|l| l.get(&current_id)) {
                let neighbors = node.neighbors.clone();
                drop(layers_read);

                for neighbor_id in neighbors {
                    if visited.contains(&neighbor_id) {
                        continue;
                    }
                    visited.insert(neighbor_id);

                    let dist = self.distance(query, neighbor_id);

                    if results.len() < ef || dist < results.peek().unwrap().distance {
                        candidates.push(HeapItem {
                            id: neighbor_id,
                            distance: -dist,
                        });
                        
                        results.push(HeapItem {
                            id: neighbor_id,
                            distance: dist,
                        });

                        if results.len() > ef {
                            results.pop();
                        }
                    }
                }
            }
        }

        // Convert to sorted vector
        let mut sorted_results: Vec<_> = results.into_iter().collect();
        sorted_results.sort_by(|a, b| {
            a.distance
                .partial_cmp(&b.distance)
                .unwrap_or(CmpOrdering::Equal)
        });

        sorted_results
    }

    /// Compute distance between query and stored vector
    fn distance(&self, query: &[f32], id: VectorId) -> f32 {
        let vectors = self.vectors.read();
        if let Some(vector) = vectors.get(&id) {
            compute_distance(query, vector, self.metric)
        } else {
            f32::INFINITY
        }
    }

    /// Determine random level for new node
    fn random_level(&self) -> usize {
        let mut rng = rand::thread_rng();
        let mut level = 0;
        let ml = 1.0 / (self.config.hnsw_m as f64).ln();
        
        while rng.gen::<f64>() < ml && level < 16 {
            level += 1;
        }
        
        level
    }

    /// Prune connections to keep best M neighbors
    fn prune_connections(&self, neighbors: &mut Vec<VectorId>, _query: &[f32], m: usize) {
        if neighbors.len() <= m {
            return;
        }

        // Simple pruning: keep first M
        // TODO: Implement smarter heuristic (e.g., diversity-aware)
        neighbors.truncate(m);
    }

    pub fn size(&self) -> usize {
        self.vectors.read().len()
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
        other.distance.partial_cmp(&self.distance)
    }
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        self.partial_cmp(other).unwrap_or(CmpOrdering::Equal)
    }
}

#[inline]
fn compute_distance(a: &[f32], b: &[f32], metric: DistanceMetric) -> f32 {
    match metric {
        DistanceMetric::Euclidean => {
            a.iter()
                .zip(b.iter())
                .map(|(x, y)| (x - y).powi(2))
                .sum::<f32>()
                .sqrt()
        }
        DistanceMetric::Cosine => {
            let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
            let norm_a: f32 = a.iter().map(|x| x.powi(2)).sum::<f32>().sqrt();
            let norm_b: f32 = b.iter().map(|x| x.powi(2)).sum::<f32>().sqrt();
            1.0 - (dot / (norm_a * norm_b))
        }
        DistanceMetric::DotProduct => -a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f32>(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_hnsw_insert_and_search() {
        let config = IndexConfig {
            hnsw_m: 16,
            hnsw_ef_construction: 200,
            hnsw_ef_search: 100,
            enable_quantization: false,
        };

        let index = HnswIndex::new(3, DistanceMetric::Euclidean, config);

        // Insert vectors
        let vectors = vec![
            (Uuid::new_v4(), vec![1.0, 0.0, 0.0]),
            (Uuid::new_v4(), vec![0.0, 1.0, 0.0]),
            (Uuid::new_v4(), vec![0.0, 0.0, 1.0]),
            (Uuid::new_v4(), vec![0.9, 0.1, 0.0]),
        ];

        for (id, vector) in &vectors {
            index.insert(*id, vector.clone()).unwrap();
        }

        // Search
        let query = vec![1.0, 0.0, 0.0];
        let results = index.search(&query, 2).unwrap();

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, vectors[0].0);
    }
}
