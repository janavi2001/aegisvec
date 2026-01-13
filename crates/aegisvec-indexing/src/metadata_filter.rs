use aegisvec_common::{Filter, Metadata, MetadataValue, Result, VectorId};
use roaring::RoaringBitmap;
use std::collections::HashMap;
use tracing::debug;

/// Metadata filtering engine with bitmap indexes
pub struct MetadataFilterEngine {
    // Field name -> value -> bitmap of vector indices
    indexes: HashMap<String, HashMap<String, RoaringBitmap>>,
}

impl MetadataFilterEngine {
    pub fn new() -> Self {
        Self {
            indexes: HashMap::new(),
        }
    }

    /// Build indexes for a set of vectors
    pub fn build_indexes(&mut self, vectors: &[(VectorId, Metadata)]) {
        self.indexes.clear();

        for (idx, (_id, metadata)) in vectors.iter().enumerate() {
            for (field, value) in &metadata.fields {
                let value_str = metadata_value_to_string(value);
                
                let field_index = self.indexes.entry(field.clone()).or_insert_with(HashMap::new);
                let bitmap = field_index.entry(value_str).or_insert_with(RoaringBitmap::new);
                bitmap.insert(idx as u32);
            }
        }

        debug!("Built metadata indexes for {} vectors", vectors.len());
    }

    /// Evaluate filter and return matching vector indices
    pub fn evaluate(&self, filter: &Filter) -> Result<RoaringBitmap> {
        match filter {
            Filter::Eq { field, value } => {
                let value_str = metadata_value_to_string(value);
                Ok(self
                    .indexes
                    .get(field)
                    .and_then(|idx| idx.get(&value_str))
                    .cloned()
                    .unwrap_or_else(RoaringBitmap::new))
            }

            Filter::Ne { field, value } => {
                // NOT equal: all vectors minus those that equal
                let eq_bitmap = self.evaluate(&Filter::Eq {
                    field: field.clone(),
                    value: value.clone(),
                })?;
                
                // Get all indices
                let all_indices: RoaringBitmap = self
                    .indexes
                    .values()
                    .flat_map(|idx| idx.values())
                    .fold(RoaringBitmap::new(), |mut acc, bm| {
                        acc |= bm;
                        acc
                    });

                Ok(&all_indices - &eq_bitmap)
            }

            Filter::In { field, values } => {
                let mut result = RoaringBitmap::new();
                
                if let Some(field_index) = self.indexes.get(field) {
                    for value in values {
                        let value_str = metadata_value_to_string(value);
                        if let Some(bitmap) = field_index.get(&value_str) {
                            result |= bitmap;
                        }
                    }
                }
                
                Ok(result)
            }

            Filter::Gt { field, value } | Filter::Gte { field, value } | 
            Filter::Lt { field, value } | Filter::Lte { field, value } => {
                // For range queries, we need to scan
                // In a production system, you'd use sorted arrays or range trees
                let mut result = RoaringBitmap::new();
                
                if let Some(field_index) = self.indexes.get(field) {
                    for (key, bitmap) in field_index {
                        if self.compare_range(key, value, filter) {
                            result |= bitmap;
                        }
                    }
                }
                
                Ok(result)
            }

            Filter::And(filters) => {
                if filters.is_empty() {
                    return Ok(RoaringBitmap::new());
                }

                let mut result = self.evaluate(&filters[0])?;
                for filter in &filters[1..] {
                    let bitmap = self.evaluate(filter)?;
                    result &= bitmap;
                }
                
                Ok(result)
            }

            Filter::Or(filters) => {
                let mut result = RoaringBitmap::new();
                
                for filter in filters {
                    let bitmap = self.evaluate(filter)?;
                    result |= bitmap;
                }
                
                Ok(result)
            }

            Filter::Not(filter) => {
                let bitmap = self.evaluate(filter)?;
                
                // Get all indices
                let all_indices: RoaringBitmap = self
                    .indexes
                    .values()
                    .flat_map(|idx| idx.values())
                    .fold(RoaringBitmap::new(), |mut acc, bm| {
                        acc |= bm;
                        acc
                    });

                Ok(&all_indices - &bitmap)
            }
        }
    }

    fn compare_range(&self, key: &str, value: &MetadataValue, filter: &Filter) -> bool {
        match (key.parse::<f64>(), value) {
            (Ok(key_num), MetadataValue::Integer(val)) => {
                let val_num = *val as f64;
                match filter {
                    Filter::Gt { .. } => key_num > val_num,
                    Filter::Gte { .. } => key_num >= val_num,
                    Filter::Lt { .. } => key_num < val_num,
                    Filter::Lte { .. } => key_num <= val_num,
                    _ => false,
                }
            }
            (Ok(key_num), MetadataValue::Float(val)) => {
                match filter {
                    Filter::Gt { .. } => key_num > *val,
                    Filter::Gte { .. } => key_num >= *val,
                    Filter::Lt { .. } => key_num < *val,
                    Filter::Lte { .. } => key_num <= *val,
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl Default for MetadataFilterEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn metadata_value_to_string(value: &MetadataValue) -> String {
    match value {
        MetadataValue::String(s) => s.clone(),
        MetadataValue::Integer(i) => i.to_string(),
        MetadataValue::Float(f) => f.to_string(),
        MetadataValue::Boolean(b) => b.to_string(),
        MetadataValue::Array(arr) => arr.join(","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_metadata_filter_eq() {
        let mut engine = MetadataFilterEngine::new();

        let vectors = vec![
            (
                Uuid::new_v4(),
                Metadata {
                    fields: [
                        ("country".to_string(), MetadataValue::String("US".to_string())),
                        ("age".to_string(), MetadataValue::Integer(25)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ),
            (
                Uuid::new_v4(),
                Metadata {
                    fields: [
                        ("country".to_string(), MetadataValue::String("UK".to_string())),
                        ("age".to_string(), MetadataValue::Integer(30)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ),
        ];

        engine.build_indexes(&vectors);

        let filter = Filter::Eq {
            field: "country".to_string(),
            value: MetadataValue::String("US".to_string()),
        };

        let result = engine.evaluate(&filter).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result.contains(0));
    }

    #[test]
    fn test_metadata_filter_and() {
        let mut engine = MetadataFilterEngine::new();

        let vectors = vec![
            (
                Uuid::new_v4(),
                Metadata {
                    fields: [
                        ("country".to_string(), MetadataValue::String("US".to_string())),
                        ("premium".to_string(), MetadataValue::Boolean(true)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ),
            (
                Uuid::new_v4(),
                Metadata {
                    fields: [
                        ("country".to_string(), MetadataValue::String("US".to_string())),
                        ("premium".to_string(), MetadataValue::Boolean(false)),
                    ]
                    .into_iter()
                    .collect(),
                },
            ),
        ];

        engine.build_indexes(&vectors);

        let filter = Filter::And(vec![
            Filter::Eq {
                field: "country".to_string(),
                value: MetadataValue::String("US".to_string()),
            },
            Filter::Eq {
                field: "premium".to_string(),
                value: MetadataValue::Boolean(true),
            },
        ]);

        let result = engine.evaluate(&filter).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result.contains(0));
    }
}
