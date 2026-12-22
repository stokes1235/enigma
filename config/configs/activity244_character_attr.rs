// Auto-generated from JSON data
// Do not edit manually

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity244CharacterAttr {
    #[serde(rename = "addFieldName")]
    pub add_field_name: String,
    #[serde(rename = "baseFieldName")]
    pub base_field_name: String,
    pub icon: String,
    pub id: i32,
    pub name: String,
}
use std::collections::HashMap;

pub struct Activity244CharacterAttrTable {
    records: Vec<Activity244CharacterAttr>,
    by_id: HashMap<i32, usize>,
}

impl Activity244CharacterAttrTable {
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let records: Vec<Activity244CharacterAttr> = crate::load_rows(path)?;

        let mut by_id = HashMap::with_capacity(records.len());

        for (idx, record) in records.iter().enumerate() {
            by_id.insert(record.id, idx);
        }

        Ok(Self {
            records,
            by_id,
        })
    }

    #[inline]
    pub fn get(&self, id: i32) -> Option<&Activity244CharacterAttr> {
        self.by_id.get(&id).map(|&i| &self.records[i])
    }

    #[inline]
    pub fn all(&self) -> &[Activity244CharacterAttr] {
        &self.records
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Activity244CharacterAttr> {
        self.records.iter()
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}