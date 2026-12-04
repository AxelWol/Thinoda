//! Data-bound canvas object references and their bounded binding metadata.

use std::collections::BTreeMap;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::data_table::{ColumnId, DataTableId};

pub const MAX_SMART_VIEW_ID_BYTES: usize = 128;
pub const MAX_SMART_BINDING_ROLES: usize = 32;
pub const MAX_SMART_BINDING_COLUMNS: usize = 64;
pub const MAX_SMART_OPTIONS_BYTES: usize = 16 * 1024;
pub const MAX_SMART_ELEMENTS: usize = 32;
pub const MAX_SMART_OBJECTS_PER_SHEET: usize = 256;
pub const MAX_SMART_DATA_BYTES_PER_SHEET: usize = 8 * 1024 * 1024;

/// Versioned, hash-pinned view definition selected by a Smart Object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmartViewRef {
    pub package: String,
    pub definition: String,
    pub definition_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_resource: Option<String>,
}

impl SmartViewRef {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.package) || !valid_id(&self.definition) {
            return Err("invalid smart view identifier".into());
        }
        if !valid_hash(&self.definition_hash) {
            return Err("invalid smart view definition hash".into());
        }
        if self.package_resource.as_ref().is_some_and(|resource| {
            resource
                .strip_prefix(crate::resources::RESOURCE_PREFIX)
                .is_none_or(|id| !valid_hash(id))
        }) {
            return Err("invalid smart view package resource".into());
        }
        Ok(())
    }
}

/// How chart series are selected from the bound table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesOrientation {
    #[default]
    Columns,
    Rows,
}

/// The table and stable-ID bindings used by one chart or timeline instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmartObjectRef {
    pub table: DataTableId,
    pub view: SmartViewRef,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub edit_revision: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<String, Vec<ColumnId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub elements: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "is_default_orientation")]
    pub series_orientation: SeriesOrientation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartObjectRevision {
    pub object_edit_revision: u64,
    pub data_table_revision: Option<u64>,
    pub data_table_hash: String,
    pub definition_hash: String,
    pub options_hash: String,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

fn is_default_orientation(value: &SeriesOrientation) -> bool {
    *value == SeriesOrientation::Columns
}

impl SmartObjectRef {
    pub(crate) fn remap_ids(
        &mut self,
        table_ids: &HashMap<DataTableId, DataTableId>,
        column_ids: &HashMap<ColumnId, ColumnId>,
    ) -> Result<(), String> {
        self.table = table_ids
            .get(&self.table)
            .copied()
            .ok_or("Smart Object table is not included in the clipboard fragment")?;
        for column in self.bindings.values_mut().flatten() {
            *column = column_ids
                .get(column)
                .copied()
                .ok_or("Smart Object binding column is not remapped")?;
        }
        self.edit_revision = 0;
        Ok(())
    }

    pub fn options_hash(&self) -> Result<String, String> {
        let bytes = serde_json::to_vec(&self.options)
            .map_err(|error| format!("invalid smart object options: {error}"))?;
        let digest = sha2::Sha256::digest(&bytes);
        Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub fn validate(&self) -> Result<(), String> {
        self.view.validate()?;
        if self.bindings.len() > MAX_SMART_BINDING_ROLES {
            return Err(format!(
                "smart object exceeds {MAX_SMART_BINDING_ROLES} binding roles"
            ));
        }
        let mut total_columns = 0usize;
        for (role, columns) in &self.bindings {
            if !valid_id(role) {
                return Err("invalid smart object binding role".into());
            }
            if columns.is_empty() || columns.len() > MAX_SMART_BINDING_COLUMNS {
                return Err(format!(
                    "smart object binding {role} must contain 1 to {MAX_SMART_BINDING_COLUMNS} columns"
                ));
            }
            total_columns = total_columns.saturating_add(columns.len());
        }
        if total_columns > MAX_SMART_BINDING_COLUMNS {
            return Err(format!(
                "smart object exceeds {MAX_SMART_BINDING_COLUMNS} bound columns"
            ));
        }
        if self.elements.len() > MAX_SMART_ELEMENTS
            || self.elements.keys().any(|key| !valid_id(key))
        {
            return Err("invalid smart object elements".into());
        }
        let options = serde_json::to_vec(&self.options)
            .map_err(|error| format!("invalid smart object options: {error}"))?;
        if options.len() > MAX_SMART_OPTIONS_BYTES {
            return Err(format!(
                "smart object options exceed {MAX_SMART_OPTIONS_BYTES} bytes"
            ));
        }
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_SMART_VIEW_ID_BYTES
        && id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'/' | b':')
        })
}

fn valid_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference() -> SmartObjectRef {
        SmartObjectRef {
            table: DataTableId(1),
            view: SmartViewRef {
                package: "thinoda.smart".into(),
                definition: "chart.column".into(),
                definition_hash: "a".repeat(64),
                package_resource: None,
            },
            edit_revision: 0,
            bindings: BTreeMap::from([("values".into(), vec![ColumnId(2)])]),
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: SeriesOrientation::Columns,
        }
    }

    #[test]
    fn validates_stable_id_bindings_and_pinned_definition() {
        assert!(reference().validate().is_ok());
        let mut invalid = reference();
        invalid.view.definition_hash = "bad".into();
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn rejects_excessive_or_empty_bindings_and_options() {
        let mut invalid = reference();
        invalid.bindings.insert("empty".into(), Vec::new());
        assert!(invalid.validate().is_err());

        let mut invalid = reference();
        invalid.options.insert(
            "payload".into(),
            serde_json::Value::String("x".repeat(MAX_SMART_OPTIONS_BYTES)),
        );
        assert!(invalid.validate().is_err());
    }
}
