use aegisvec_common::{Result, SegmentId, Vector, VectorId};
use crate::segment::{SegmentReader, SegmentWriter};
use std::collections::HashSet;
use std::path::Path;
use tokio::task;
use tracing::{info, warn};

/// LSM-style compactor that merges segments and removes tombstones
pub struct Compactor {
    data_dir: String,
}

impl Compactor {
    pub fn new(data_dir: String) -> Self {
        Self { data_dir }
    }

    /// Compact multiple segments into one
    pub async fn compact_segments(
        &self,
        segments: Vec<(SegmentId, String)>, // (id, path)
        tombstones: &HashSet<VectorId>,
        output_segment_id: SegmentId,
    ) -> Result<SegmentId> {
        if segments.is_empty() {
            return Err(aegisvec_common::AegisError::InvalidArgument(
                "No segments to compact".to_string(),
            ));
        }

        let data_dir = self.data_dir.clone();
        let tombstones = tombstones.clone();

        task::spawn_blocking(move || {
            info!("Starting compaction of {} segments into {:?}", segments.len(), output_segment_id);

            // Open all input segments
            let mut readers = Vec::new();
            let mut dimension = None;
            
            for (seg_id, path) in &segments {
                let reader = SegmentReader::open(path, *seg_id)?;
                
                if let Some(dim) = dimension {
                    if reader.dimension() != dim {
                        return Err(aegisvec_common::AegisError::InvalidArgument(
                            "Segment dimension mismatch during compaction".to_string(),
                        ));
                    }
                } else {
                    dimension = Some(reader.dimension());
                }
                
                readers.push(reader);
            }

            let dimension = dimension.unwrap();

            // Collect all vectors, skipping tombstones and duplicates
            let mut vectors = Vec::new();
            let mut seen_ids = HashSet::new();

            for reader in &readers {
                for result in reader.iter_vectors() {
                    let (id, data) = result?;
                    
                    // Skip tombstones
                    if tombstones.contains(&id) {
                        continue;
                    }

                    // Skip duplicates (keep first occurrence)
                    if seen_ids.contains(&id) {
                        continue;
                    }

                    seen_ids.insert(id);
                    
                    // Convert to owned Vector
                    let vector = Vector {
                        id,
                        data: data.to_vec(),
                        metadata: aegisvec_common::Metadata::default(), // TODO: Read metadata
                    };
                    
                    vectors.push(vector);
                }
            }

            info!("Compaction collected {} unique vectors (removed {} tombstones)", 
                  vectors.len(), tombstones.len());

            // Write compacted segment
            let output_path = format!("{}/segment_{:016x}.seg", data_dir, output_segment_id.as_u64());
            let mut writer = SegmentWriter::create(&output_path, output_segment_id, dimension)?;
            writer.write_vectors(&vectors)?;
            writer.finish()?;

            info!("Compaction complete: {:?}", output_segment_id);

            Ok(output_segment_id)
        })
        .await
        .map_err(|e| aegisvec_common::AegisError::Internal(format!("Compaction task failed: {}", e)))?
    }

    /// Determine which segments should be compacted
    pub fn select_segments_for_compaction(
        &self,
        segment_stats: &[aegisvec_common::SegmentStats],
        max_segments_per_level: usize,
    ) -> Vec<SegmentId> {
        // Simple size-tiered compaction strategy
        // Compact when we have too many small segments
        
        if segment_stats.len() < max_segments_per_level {
            return Vec::new();
        }

        // Find smallest segments to compact
        let mut sorted_stats = segment_stats.to_vec();
        sorted_stats.sort_by_key(|s| s.size_bytes);

        sorted_stats
            .iter()
            .take(max_segments_per_level / 2)
            .map(|s| s.segment_id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aegisvec_common::{Metadata, SegmentStats};
    use crate::segment::SegmentWriter;
    use tempfile::TempDir;
    use uuid::Uuid;

    #[tokio::test]
    async fn test_compaction() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = temp_dir.path().to_str().unwrap().to_string();

        // Create two segments
        let seg1_id = SegmentId::new(1);
        let seg1_path = format!("{}/segment_1.seg", data_dir);
        let vectors1 = vec![
            Vector {
                id: Uuid::new_v4(),
                data: vec![1.0, 2.0, 3.0],
                metadata: Metadata::default(),
            },
        ];

        {
            let mut writer = SegmentWriter::create(&seg1_path, seg1_id, 3).unwrap();
            writer.write_vectors(&vectors1).unwrap();
            writer.finish().unwrap();
        }

        let seg2_id = SegmentId::new(2);
        let seg2_path = format!("{}/segment_2.seg", data_dir);
        let vectors2 = vec![
            Vector {
                id: Uuid::new_v4(),
                data: vec![4.0, 5.0, 6.0],
                metadata: Metadata::default(),
            },
        ];

        {
            let mut writer = SegmentWriter::create(&seg2_path, seg2_id, 3).unwrap();
            writer.write_vectors(&vectors2).unwrap();
            writer.finish().unwrap();
        }

        // Compact
        let compactor = Compactor::new(data_dir.clone());
        let tombstones = HashSet::new();
        let output_id = SegmentId::new(3);

        let result = compactor
            .compact_segments(
                vec![(seg1_id, seg1_path), (seg2_id, seg2_path)],
                &tombstones,
                output_id,
            )
            .await
            .unwrap();

        assert_eq!(result, output_id);

        // Verify compacted segment
        let compacted_path = format!("{}/segment_{:016x}.seg", data_dir, output_id.as_u64());
        let reader = SegmentReader::open(&compacted_path, output_id).unwrap();
        assert_eq!(reader.num_vectors(), 2);
    }
}
