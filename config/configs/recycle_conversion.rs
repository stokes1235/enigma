// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecycleConversion {
    #[serde(rename = "conversionId")]
    pub conversion_id: i32,
    #[serde(rename = "conversionType")]
    pub conversion_type: i32,
    #[serde(rename = "recycleId")]
    pub recycle_id: i32,
    #[serde(rename = "recycleType")]
    pub recycle_type: i32,
}
pub struct RecycleConversionTable {
    records: Vec<RecycleConversion>,
}

impl RecycleConversionTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<RecycleConversion> = crate::load_rows(path)?;

        Ok(Self {
            records,
        })
    }

    #[inline]
    pub fn all(&self) -> &[RecycleConversion] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, RecycleConversion> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}