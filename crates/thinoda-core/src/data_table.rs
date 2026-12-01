//! Bounded, UI-independent typed data tables for Smart Objects and timelines.
//!
//! IDs are opaque and stable: callers allocate them and must never reuse them
//! within a document session. This module validates uniqueness within a table;
//! document-wide allocation and validation belong to the owning document.

use crate::model::id_type;
use crate::schedule::{LocalDate, MAX_SCHEDULED_TASKS};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Write};

id_type!(DataTableId);
id_type!(ColumnId);
id_type!(RowId);

pub const DATA_TABLE_SCHEMA: u16 = 1;
pub const MAX_DATA_TABLE_COLUMNS: usize = 64;
pub const MAX_DATA_TABLE_ROWS: usize = MAX_SCHEDULED_TASKS;
pub const MAX_DATA_TABLE_CELLS: usize = 100_000;
pub const MAX_DATA_TABLE_TEXT_CHARS: usize = 4_096;
pub const MAX_DATA_TABLE_LINK_BYTES: usize = 8 * 1024;
pub const MAX_DATA_TABLE_COLUMN_NAME_CHARS: usize = 256;
pub const MAX_DATA_TABLE_SERIALIZED_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_DATA_TABLE_LOCALE_HINT_CHARS: usize = 128;
const MAX_COLUMN_METADATA_CHARS: usize = 4_096;
const SECONDS_PER_DAY: i64 = 86_400;

/// A v1 table. Unknown fields or values should be retained in a
/// [`RawJsonEnvelope`] rather than deserialized into this model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataTable {
    pub id: DataTableId,
    pub schema: u16,
    /// Monotonic revision maintained by table-editing commands.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub revision: u64,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale_hint: Option<String>,
}

impl DataTable {
    /// Construct an empty table with the current schema.
    pub fn new(id: DataTableId) -> Self {
        Self {
            id,
            schema: DATA_TABLE_SCHEMA,
            revision: 0,
            columns: Vec::new(),
            rows: Vec::new(),
            locale_hint: None,
        }
    }

    /// Atomically append a row if the complete candidate table is valid.
    pub fn try_add_row(&mut self, row: Row) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.rows.push(row);
        self.commit_edit(candidate)
    }

    pub fn insert_row(&mut self, index: usize, row: Row) -> Result<(), String> {
        if index > self.rows.len() {
            return Err("row insertion index is out of range".into());
        }
        let mut candidate = self.clone();
        candidate.rows.insert(index, row);
        self.commit_edit(candidate)
    }

    pub fn delete_row(&mut self, id: RowId) -> Result<(), String> {
        let index = self
            .rows
            .iter()
            .position(|row| row.id == id)
            .ok_or_else(|| format!("row {id} not found"))?;
        let mut candidate = self.clone();
        candidate.rows.remove(index);
        self.commit_edit(candidate)
    }

    pub fn move_row(&mut self, id: RowId, index: usize) -> Result<(), String> {
        let current = self
            .rows
            .iter()
            .position(|row| row.id == id)
            .ok_or_else(|| format!("row {id} not found"))?;
        if index >= self.rows.len() {
            return Err("row destination index is out of range".into());
        }
        if current == index {
            return Ok(());
        }
        let mut candidate = self.clone();
        let row = candidate.rows.remove(current);
        candidate.rows.insert(index, row);
        self.commit_edit(candidate)
    }

    /// Applies a complete row ordering as one atomic revision.
    pub fn reorder_rows(&mut self, ordered_ids: &[RowId]) -> Result<(), String> {
        if ordered_ids.len() != self.rows.len() {
            return Err("row ordering must include every row exactly once".into());
        }
        let current_ids = self.rows.iter().map(|row| row.id).collect::<BTreeSet<_>>();
        let requested_ids = ordered_ids.iter().copied().collect::<BTreeSet<_>>();
        if current_ids != requested_ids || requested_ids.len() != ordered_ids.len() {
            return Err("row ordering must include every row exactly once".into());
        }
        if self
            .rows
            .iter()
            .map(|row| row.id)
            .eq(ordered_ids.iter().copied())
        {
            return Ok(());
        }
        let mut candidate = self.clone();
        let mut rows = candidate
            .rows
            .drain(..)
            .map(|row| (row.id, row))
            .collect::<std::collections::BTreeMap<_, _>>();
        candidate.rows = ordered_ids
            .iter()
            .map(|id| rows.remove(id).expect("row ordering was validated"))
            .collect();
        self.commit_edit(candidate)
    }

    pub fn set_cell(
        &mut self,
        row_id: RowId,
        column_id: ColumnId,
        value: Cell,
    ) -> Result<(), String> {
        let column_index = self
            .columns
            .iter()
            .position(|column| column.id == column_id)
            .ok_or_else(|| format!("column {column_id} not found"))?;
        let mut candidate = self.clone();
        let row = candidate
            .rows
            .iter_mut()
            .find(|row| row.id == row_id)
            .ok_or_else(|| format!("row {row_id} not found"))?;
        row.cells[column_index] = value;
        self.commit_edit(candidate)
    }

    pub fn insert_column(
        &mut self,
        index: usize,
        column: Column,
        default: Cell,
    ) -> Result<(), String> {
        if index > self.columns.len() {
            return Err("column insertion index is out of range".into());
        }
        let mut candidate = self.clone();
        candidate.columns.insert(index, column);
        for row in &mut candidate.rows {
            row.cells.insert(index, default.clone());
        }
        self.commit_edit(candidate)
    }

    pub fn delete_column(&mut self, id: ColumnId) -> Result<(), String> {
        let index = self
            .columns
            .iter()
            .position(|column| column.id == id)
            .ok_or_else(|| format!("column {id} not found"))?;
        let mut candidate = self.clone();
        candidate.columns.remove(index);
        for row in &mut candidate.rows {
            row.cells.remove(index);
        }
        self.commit_edit(candidate)
    }

    pub fn move_column(&mut self, id: ColumnId, index: usize) -> Result<(), String> {
        let current = self
            .columns
            .iter()
            .position(|column| column.id == id)
            .ok_or_else(|| format!("column {id} not found"))?;
        if index >= self.columns.len() {
            return Err("column destination index is out of range".into());
        }
        if current == index {
            return Ok(());
        }
        let mut candidate = self.clone();
        let column = candidate.columns.remove(current);
        candidate.columns.insert(index, column);
        for row in &mut candidate.rows {
            let cell = row.cells.remove(current);
            row.cells.insert(index, cell);
        }
        self.commit_edit(candidate)
    }

    pub fn change_column_kind(&mut self, id: ColumnId, kind: ColumnKind) -> Result<(), String> {
        let index = self
            .columns
            .iter()
            .position(|column| column.id == id)
            .ok_or_else(|| format!("column {id} not found"))?;
        if self.columns[index].kind == kind {
            return Ok(());
        }
        let mut candidate = self.clone();
        candidate.columns[index].kind = kind;
        for row in &mut candidate.rows {
            let cell = &mut row.cells[index];
            if matches!(cell, Cell::Invalid { .. }) || cell_matches_kind(cell, kind) {
                continue;
            }
            let raw = cell_raw_value(cell);
            let reason = match (&*cell, kind) {
                (Cell::DateTime(value), ColumnKind::DateTime { zone_mode })
                    if value.offset_minutes.is_some()
                        != matches!(zone_mode, DateTimeZoneMode::Offset) =>
                {
                    InvalidReason::MixedZoneMode
                }
                (Cell::Link(value), ColumnKind::Link)
                    if crate::link_policy::parse_link(value).is_err() =>
                {
                    InvalidReason::InvalidLink
                }
                _ => InvalidReason::TypeMismatch,
            };
            *cell = Cell::Invalid { raw, reason };
        }
        self.commit_edit(candidate)
    }

    fn commit_edit(&mut self, mut candidate: Self) -> Result<(), String> {
        candidate.revision = self
            .revision
            .checked_add(1)
            .ok_or("data table revision is exhausted")?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Check schema, dimensions, cell types, IDs and bounded serialized size.
    pub fn validate(&self) -> Result<(), String> {
        if self.id.0 == 0 {
            return Err("data table ID must be nonzero".into());
        }
        if self.schema != DATA_TABLE_SCHEMA {
            return Err(format!("unsupported data table schema {}", self.schema));
        }
        if self.columns.len() > MAX_DATA_TABLE_COLUMNS {
            return Err(format!(
                "data table exceeds the {MAX_DATA_TABLE_COLUMNS}-column limit"
            ));
        }
        if self.rows.len() > MAX_DATA_TABLE_ROWS {
            return Err(format!(
                "data table exceeds the {MAX_DATA_TABLE_ROWS}-row limit"
            ));
        }
        let cell_count = self
            .columns
            .len()
            .checked_mul(self.rows.len())
            .ok_or_else(|| "data table cell count overflow".to_owned())?;
        if cell_count > MAX_DATA_TABLE_CELLS {
            return Err(format!(
                "data table exceeds the {MAX_DATA_TABLE_CELLS}-cell limit"
            ));
        }
        if self
            .locale_hint
            .as_ref()
            .is_some_and(|locale| locale.chars().count() > MAX_DATA_TABLE_LOCALE_HINT_CHARS)
        {
            return Err(format!(
                "locale hint exceeds {MAX_DATA_TABLE_LOCALE_HINT_CHARS} characters"
            ));
        }

        let mut column_ids = BTreeSet::new();
        for column in &self.columns {
            if column.id.0 == 0 {
                return Err("column ID must be nonzero".into());
            }
            if !column_ids.insert(column.id) {
                return Err(format!("duplicate column ID {}", column.id));
            }
            validate_bounded_text(
                &column.name,
                MAX_DATA_TABLE_COLUMN_NAME_CHARS,
                "column name",
                true,
            )?;
            if column.name.chars().any(char::is_control) {
                return Err("column name contains control characters".into());
            }
            if let Some(format) = &column.format {
                validate_bounded_text(format, MAX_COLUMN_METADATA_CHARS, "column format", false)?;
            }
            if let Some(unit) = &column.unit {
                validate_bounded_text(unit, MAX_COLUMN_METADATA_CHARS, "column unit", false)?;
            }
        }

        let mut row_ids = BTreeSet::new();
        for row in &self.rows {
            if row.id.0 == 0 {
                return Err("row ID must be nonzero".into());
            }
            if !row_ids.insert(row.id) {
                return Err(format!("duplicate row ID {}", row.id));
            }
            if row.cells.len() != self.columns.len() {
                return Err(format!(
                    "row {} has {} cells for {} columns",
                    row.id,
                    row.cells.len(),
                    self.columns.len()
                ));
            }
            for (column, cell) in self.columns.iter().zip(&row.cells) {
                cell.validate_for(&column.kind)?;
            }
        }

        let mut writer = BoundedSizeWriter::new(MAX_DATA_TABLE_SERIALIZED_BYTES);
        let serialized = serde_json::to_writer(&mut writer, self);
        if writer.exceeded {
            return Err(format!(
                "serialized data table exceeds the {MAX_DATA_TABLE_SERIALIZED_BYTES}-byte limit"
            ));
        }
        serialized.map_err(|_| "data table could not be serialized".to_owned())
    }
}

fn cell_matches_kind(cell: &Cell, kind: ColumnKind) -> bool {
    match (cell, kind) {
        (Cell::Empty | Cell::Invalid { .. }, _) => true,
        (Cell::Text(_), ColumnKind::Text) => true,
        (Cell::Number(_), ColumnKind::Number) => true,
        (Cell::Date(_), ColumnKind::Date) => true,
        (Cell::DateTime(value), ColumnKind::DateTime { zone_mode }) => {
            value.offset_minutes.is_some() == matches!(zone_mode, DateTimeZoneMode::Offset)
        }
        (Cell::Boolean(_), ColumnKind::Boolean) => true,
        (Cell::Link(_), ColumnKind::Link) => true,
        _ => false,
    }
}

fn cell_raw_value(cell: &Cell) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(value) | Cell::Link(value) => value.clone(),
        Cell::Number(value) => value.to_string(),
        Cell::Date(value) => value.to_string(),
        Cell::DateTime(value) => {
            let mut raw = format!(
                "{}T{:02}:{:02}:{:02}",
                value.date, value.hour, value.minute, value.second
            );
            if let Some(offset) = value.offset_minutes {
                if value.unknown_offset {
                    raw.push_str("-00:00");
                } else if offset == 0 {
                    raw.push('Z');
                } else {
                    let sign = if offset < 0 { '-' } else { '+' };
                    let minutes = i32::from(offset).abs();
                    raw.push_str(&format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60));
                }
            }
            raw
        }
        Cell::Boolean(value) => value.to_string(),
        Cell::Invalid { raw, .. } => raw.clone(),
    }
}

/// A typed column and its stable table-local identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub id: ColumnId,
    pub name: String,
    pub kind: ColumnKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

impl Column {
    pub fn new(id: ColumnId, name: impl Into<String>, kind: ColumnKind) -> Self {
        Self {
            id,
            name: name.into(),
            kind,
            format: None,
            unit: None,
        }
    }
}

/// Supported v1 column kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColumnKind {
    Text,
    Number,
    Date,
    DateTime { zone_mode: DateTimeZoneMode },
    Boolean,
    Link,
}

/// Whether date-time cells are floating civil values or fixed-offset instants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DateTimeZoneMode {
    Floating,
    Offset,
}

/// Row whose cells are ordered exactly as the table's columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: RowId,
    pub cells: Vec<Cell>,
}

impl Row {
    pub fn new(id: RowId, cells: Vec<Cell>) -> Self {
        Self { id, cells }
    }
}

/// Civil date and second-precision time, with an optional fixed UTC offset.
///
/// In `Offset` mode, `offset_minutes` is required. `unknown_offset` represents
/// RFC 3339 `-00:00`: it orders as UTC but remains distinguishable from `Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateTimeValue {
    pub date: LocalDate,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub offset_minutes: Option<i16>,
    pub unknown_offset: bool,
}

impl DateTimeValue {
    pub fn floating(date: LocalDate, hour: u8, minute: u8, second: u8) -> Self {
        Self {
            date,
            hour,
            minute,
            second,
            offset_minutes: None,
            unknown_offset: false,
        }
    }

    pub fn offset(
        date: LocalDate,
        hour: u8,
        minute: u8,
        second: u8,
        offset_minutes: i16,
        unknown_offset: bool,
    ) -> Self {
        Self {
            date,
            hour,
            minute,
            second,
            offset_minutes: Some(offset_minutes),
            unknown_offset,
        }
    }

    /// Seconds since 0001-01-01T00:00Z in offset mode.
    pub fn utc_seconds(self) -> Option<i64> {
        let offset = i64::from(self.offset_minutes?);
        let local = i64::from(self.date.ordinal()) * SECONDS_PER_DAY
            + i64::from(self.hour) * 3_600
            + i64::from(self.minute) * 60
            + i64::from(self.second);
        Some(local - offset * 60)
    }

    fn validate(self, mode: DateTimeZoneMode) -> Result<(), String> {
        if self.hour > 23 || self.minute > 59 || self.second > 59 {
            return Err("date-time has an out-of-range civil time".into());
        }
        match mode {
            DateTimeZoneMode::Floating => {
                if self.offset_minutes.is_some() || self.unknown_offset {
                    return Err("floating date-time cannot carry an offset".into());
                }
            }
            DateTimeZoneMode::Offset => {
                let offset = self
                    .offset_minutes
                    .ok_or_else(|| "offset date-time requires an offset".to_owned())?;
                if !(-1_439..=1_439).contains(&offset) {
                    return Err("date-time offset must be within ±23:59".into());
                }
                if self.unknown_offset && offset != 0 {
                    return Err("unknown date-time offset must be zero".into());
                }
                let seconds = self.utc_seconds().unwrap_or_default();
                let max_seconds =
                    i64::from(LocalDate::MAX.ordinal()) * SECONDS_PER_DAY + (SECONDS_PER_DAY - 1);
                if !(0..=max_seconds).contains(&seconds) {
                    return Err("date-time UTC instant is outside years 1 through 9999".into());
                }
            }
        }
        Ok(())
    }
}

/// Supported cell values. `Invalid` retains the exact user-entered raw text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Date(LocalDate),
    DateTime(DateTimeValue),
    Boolean(bool),
    Link(String),
    Invalid { raw: String, reason: InvalidReason },
}

impl Cell {
    fn validate_for(&self, kind: &ColumnKind) -> Result<(), String> {
        match self {
            Self::Empty => Ok(()),
            Self::Invalid { raw, .. } => validate_bounded_text(
                raw,
                MAX_DATA_TABLE_TEXT_CHARS,
                "invalid cell raw value",
                false,
            ),
            Self::Text(text) if matches!(kind, ColumnKind::Text) => {
                validate_bounded_text(text, MAX_DATA_TABLE_TEXT_CHARS, "cell text", false)
            }
            Self::Number(value) if matches!(kind, ColumnKind::Number) => {
                if value.is_finite() {
                    Ok(())
                } else {
                    Err("number cell must be finite".into())
                }
            }
            Self::Date(_) if matches!(kind, ColumnKind::Date) => Ok(()),
            Self::DateTime(value) if let ColumnKind::DateTime { zone_mode } = kind => {
                value.validate(*zone_mode)
            }
            Self::Boolean(_) if matches!(kind, ColumnKind::Boolean) => Ok(()),
            Self::Link(link) if matches!(kind, ColumnKind::Link) => {
                if link.len() > MAX_DATA_TABLE_LINK_BYTES {
                    return Err(format!(
                        "link cell exceeds {MAX_DATA_TABLE_LINK_BYTES} bytes"
                    ));
                }
                crate::link_policy::parse_link(link).map(|_| ())
            }
            _ => Err("cell value does not match its column kind".into()),
        }
    }
}

/// Stable reason codes suitable for diagnostics and later user correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InvalidReason {
    Parse,
    TypeMismatch,
    MixedZoneMode,
    Ambiguous,
    OutOfRange,
    InvalidLink,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DataDiagnosticCode {
    InvalidCell,
    Ambiguous,
    MixedZoneMode,
    OutOfRange,
    InvalidLink,
    UnknownOffset,
    UnsupportedSchema,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataDiagnostic {
    pub code: DataDiagnosticCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<RowId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<ColumnId>,
}

pub fn diagnose_data_table(record: &DataTableRecord) -> Vec<DataDiagnostic> {
    let DataTableRecord::Typed(table) = record else {
        return vec![DataDiagnostic {
            code: DataDiagnosticCode::UnsupportedSchema,
            row: None,
            column: None,
        }];
    };
    let mut diagnostics = Vec::new();
    for row in &table.rows {
        for (column, cell) in table.columns.iter().zip(&row.cells) {
            if let Cell::Invalid { reason, .. } = cell {
                diagnostics.push(DataDiagnostic {
                    code: DataDiagnosticCode::InvalidCell,
                    row: Some(row.id),
                    column: Some(column.id),
                });
                let code = match reason {
                    InvalidReason::Ambiguous => Some(DataDiagnosticCode::Ambiguous),
                    InvalidReason::MixedZoneMode => Some(DataDiagnosticCode::MixedZoneMode),
                    InvalidReason::OutOfRange => Some(DataDiagnosticCode::OutOfRange),
                    InvalidReason::InvalidLink => Some(DataDiagnosticCode::InvalidLink),
                    InvalidReason::Parse
                    | InvalidReason::TypeMismatch
                    | InvalidReason::Unsupported => None,
                };
                if let Some(code) = code {
                    diagnostics.push(DataDiagnostic {
                        code,
                        row: Some(row.id),
                        column: Some(column.id),
                    });
                }
            }
            if matches!(cell, Cell::DateTime(value) if value.unknown_offset) {
                diagnostics.push(DataDiagnostic {
                    code: DataDiagnosticCode::UnknownOffset,
                    row: Some(row.id),
                    column: Some(column.id),
                });
            }
        }
    }
    diagnostics
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumberParse {
    Value(f64),
    Ambiguous { canonical: f64, locale: f64 },
}

/// Parses canonical or locale-formatted numbers without guessing when both
/// interpretations are valid but different.
pub fn parse_number_text(
    raw: &str,
    decimal_separator: char,
    grouping_separator: Option<char>,
) -> Result<NumberParse, String> {
    if raw.chars().count() > MAX_DATA_TABLE_TEXT_CHARS
        || raw.is_empty()
        || raw.chars().any(char::is_control)
        || raw
            .chars()
            .any(|character| character.is_whitespace() && Some(character) != grouping_separator)
    {
        return Err("invalid number".into());
    }
    if decimal_separator.is_ascii_digit()
        || decimal_separator == '+'
        || decimal_separator == '-'
        || grouping_separator.is_some_and(|separator| {
            separator.is_ascii_digit()
                || separator == decimal_separator
                || matches!(separator, '+' | '-')
        })
    {
        return Err("invalid numeric separators".into());
    }

    let canonical = parse_canonical_number(raw);
    let locale = parse_locale_number(raw, decimal_separator, grouping_separator);
    match (canonical, locale) {
        (Some(canonical), Some(locale)) if canonical != locale => {
            Ok(NumberParse::Ambiguous { canonical, locale })
        }
        (Some(value), _) | (_, Some(value)) => Ok(NumberParse::Value(value)),
        (None, None) => Err("invalid number".into()),
    }
}

pub fn parse_cell_text(
    raw: &str,
    kind: ColumnKind,
    decimal_separator: char,
    grouping_separator: Option<char>,
) -> Result<Cell, String> {
    if raw.chars().count() > MAX_DATA_TABLE_TEXT_CHARS {
        return Err(format!(
            "cell text exceeds {MAX_DATA_TABLE_TEXT_CHARS} characters"
        ));
    }
    let invalid = |reason| Cell::Invalid {
        raw: raw.to_owned(),
        reason,
    };
    Ok(match kind {
        ColumnKind::Text => Cell::Text(raw.to_owned()),
        ColumnKind::Number => match parse_number_text(raw, decimal_separator, grouping_separator) {
            Ok(NumberParse::Value(value)) => Cell::Number(value),
            Ok(NumberParse::Ambiguous { .. }) => invalid(InvalidReason::Ambiguous),
            Err(_) => invalid(InvalidReason::Parse),
        },
        ColumnKind::Date => match raw.parse::<LocalDate>() {
            Ok(date) => Cell::Date(date),
            Err(
                crate::schedule::ScheduleError::InvalidDate { .. }
                | crate::schedule::ScheduleError::DateOutOfRange,
            ) => invalid(InvalidReason::OutOfRange),
            Err(_) => invalid(InvalidReason::Parse),
        },
        ColumnKind::DateTime { zone_mode } => match parse_date_time_text(raw, zone_mode) {
            Ok(value) => Cell::DateTime(value),
            Err(reason) => invalid(reason),
        },
        ColumnKind::Boolean => match raw.to_ascii_lowercase().as_str() {
            "true" => Cell::Boolean(true),
            "false" => Cell::Boolean(false),
            _ => invalid(InvalidReason::Parse),
        },
        ColumnKind::Link => {
            if raw.len() > MAX_DATA_TABLE_LINK_BYTES {
                return Err(format!(
                    "link cell exceeds {MAX_DATA_TABLE_LINK_BYTES} bytes"
                ));
            }
            if crate::link_policy::parse_link(raw).is_ok() {
                Cell::Link(raw.to_owned())
            } else {
                invalid(InvalidReason::InvalidLink)
            }
        }
    })
}

pub fn parse_date_time_text(
    raw: &str,
    zone_mode: DateTimeZoneMode,
) -> Result<DateTimeValue, InvalidReason> {
    if raw.len() > MAX_DATA_TABLE_TEXT_CHARS || raw.contains('[') || raw.contains(']') {
        return Err(InvalidReason::Unsupported);
    }
    let (date_text, time_and_zone) = raw.split_once(['T', ' ']).ok_or(InvalidReason::Parse)?;
    let date = date_text
        .parse::<LocalDate>()
        .map_err(|_| InvalidReason::Parse)?;

    let (time_text, offset_minutes, unknown_offset) =
        if let Some(time) = time_and_zone.strip_suffix('Z') {
            (time, Some(0), false)
        } else if let Some(index) = time_and_zone
            .get(1..)
            .and_then(|tail| tail.find(['+', '-']).map(|index| index + 1))
        {
            let time = &time_and_zone[..index];
            let offset = &time_and_zone[index..];
            let bytes = offset.as_bytes();
            if bytes.len() != 6
                || bytes[3] != b':'
                || !bytes[1..3]
                    .iter()
                    .chain(bytes[4..].iter())
                    .all(u8::is_ascii_digit)
            {
                return Err(InvalidReason::Parse);
            }
            let hours = offset[1..3]
                .parse::<i16>()
                .map_err(|_| InvalidReason::Parse)?;
            let minutes = offset[4..6]
                .parse::<i16>()
                .map_err(|_| InvalidReason::Parse)?;
            if hours > 23 || minutes > 59 {
                return Err(InvalidReason::OutOfRange);
            }
            let sign = if bytes[0] == b'-' { -1 } else { 1 };
            let offset = sign * (hours * 60 + minutes);
            (time, Some(offset), offset == 0 && bytes[0] == b'-')
        } else {
            (time_and_zone, None, false)
        };

    if time_text.contains('.') {
        return Err(InvalidReason::Unsupported);
    }
    match (zone_mode, offset_minutes) {
        (DateTimeZoneMode::Floating, Some(_)) | (DateTimeZoneMode::Offset, None) => {
            return Err(InvalidReason::MixedZoneMode);
        }
        _ => {}
    }

    let parts: Vec<_> = time_text.split(':').collect();
    if !(parts.len() == 2 || parts.len() == 3)
        || parts
            .iter()
            .any(|part| part.len() != 2 || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(InvalidReason::Parse);
    }
    let hour = parts[0].parse::<u8>().map_err(|_| InvalidReason::Parse)?;
    let minute = parts[1].parse::<u8>().map_err(|_| InvalidReason::Parse)?;
    let second = parts.get(2).map_or(Ok(0), |part| {
        part.parse::<u8>().map_err(|_| InvalidReason::Parse)
    })?;
    if second == 60 {
        return Err(InvalidReason::Unsupported);
    }
    let value = DateTimeValue {
        date,
        hour,
        minute,
        second,
        offset_minutes,
        unknown_offset,
    };
    value.validate(zone_mode).map_err(|error| {
        if error.contains("outside years") {
            InvalidReason::OutOfRange
        } else {
            InvalidReason::Parse
        }
    })?;
    Ok(value)
}

fn parse_canonical_number(raw: &str) -> Option<f64> {
    let (mantissa, exponent) = raw
        .split_once(['e', 'E'])
        .map_or((raw, None), |(mantissa, exponent)| {
            (mantissa, Some(exponent))
        });
    if exponent.is_some_and(|exponent| {
        exponent.is_empty()
            || !exponent
                .strip_prefix(['+', '-'])
                .unwrap_or(exponent)
                .bytes()
                .all(|byte| byte.is_ascii_digit())
    }) {
        return None;
    }
    let unsigned = mantissa.strip_prefix(['+', '-']).unwrap_or(mantissa);
    let mut parts = unsigned.split('.');
    let integer = parts.next()?;
    let fraction = parts.next();
    if parts.next().is_some()
        || integer.is_empty()
        || !integer.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.is_some_and(|digits| {
            digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return None;
    }
    finite_number(raw)
}

fn parse_locale_number(
    raw: &str,
    decimal_separator: char,
    grouping_separator: Option<char>,
) -> Option<f64> {
    let (mantissa, exponent) = raw
        .split_once(['e', 'E'])
        .map_or((raw, None), |(mantissa, exponent)| {
            (mantissa, Some(exponent))
        });
    if exponent.is_some_and(|exponent| {
        exponent.is_empty()
            || !exponent
                .strip_prefix(['+', '-'])
                .unwrap_or(exponent)
                .bytes()
                .all(|byte| byte.is_ascii_digit())
    }) {
        return None;
    }
    let (sign, unsigned) = if let Some(value) = mantissa.strip_prefix('-') {
        ("-", value)
    } else if let Some(value) = mantissa.strip_prefix('+') {
        ("+", value)
    } else {
        ("", mantissa)
    };
    let mut parts = unsigned.split(decimal_separator);
    let integer = parts.next()?;
    let fraction = parts.next();
    if parts.next().is_some()
        || integer.is_empty()
        || fraction.is_some_and(|digits| {
            digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return None;
    }
    let normalized_integer = if let Some(grouping) = grouping_separator {
        if integer.contains(grouping) {
            let groups: Vec<_> = integer.split(grouping).collect();
            if groups.first()?.is_empty()
                || groups.first()?.len() > 3
                || !groups.first()?.bytes().all(|byte| byte.is_ascii_digit())
                || groups.iter().skip(1).any(|group| {
                    group.len() != 3 || !group.bytes().all(|byte| byte.is_ascii_digit())
                })
            {
                return None;
            }
            groups.concat()
        } else {
            if !integer.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            integer.to_owned()
        }
    } else {
        if !integer.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        integer.to_owned()
    };
    let mut normalized = format!("{sign}{normalized_integer}");
    if let Some(fraction) = fraction {
        normalized.push('.');
        normalized.push_str(fraction);
    }
    if let Some(exponent) = exponent {
        normalized.push('e');
        normalized.push_str(exponent);
    }
    finite_number(&normalized)
}

fn finite_number(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Lossless UTF-8 source for one JSON value, stored as a JSON string so serde
/// round trips do not normalize unknown keys, number lexemes, or whitespace.
///
/// It validates JSON syntax but deliberately does not convert the value to a
/// typed model. Call [`RawJsonEnvelope::new`] or [`RawJson::from_bytes`] to
/// enforce the byte cap before this value is retained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawJson(String);

impl RawJson {
    pub fn from_bytes(raw: &[u8]) -> Result<Self, String> {
        if raw.len() > MAX_DATA_TABLE_SERIALIZED_BYTES {
            return Err(format!(
                "opaque JSON exceeds the {MAX_DATA_TABLE_SERIALIZED_BYTES}-byte limit"
            ));
        }
        let text =
            std::str::from_utf8(raw).map_err(|_| "opaque JSON must be valid UTF-8".to_owned())?;
        serde_json::from_slice::<de::IgnoredAny>(raw)
            .map_err(|error| format!("opaque payload is not valid JSON: {error}"))?;
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl Serialize for RawJson {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RawJson {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        RawJson::from_bytes(raw.as_bytes()).map_err(de::Error::custom)
    }
}

/// Two-step wrapper for unsupported schemas, kinds and option payloads.
/// `payload` contains the exact UTF-8 JSON text, encoded as a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawJsonEnvelope {
    pub schema: u16,
    pub payload: RawJson,
}

impl RawJsonEnvelope {
    pub fn new(schema: u16, payload: &[u8]) -> Result<Self, String> {
        Ok(Self {
            schema,
            payload: RawJson::from_bytes(payload)?,
        })
    }

    /// Parse only a fully known v1 payload; all unsupported content stays raw.
    pub fn decode(self) -> DecodedDataTable {
        if self.schema != DATA_TABLE_SCHEMA {
            return DecodedDataTable::Opaque(OpaqueDataTable {
                schema: self.schema,
                raw: self.payload,
            });
        }
        match serde_json::from_str::<DataTable>(self.payload.as_str()) {
            Ok(table) if table.validate().is_ok() => DecodedDataTable::Typed(table),
            _ => DecodedDataTable::Opaque(OpaqueDataTable {
                schema: self.schema,
                raw: self.payload,
            }),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut writer = BoundedSizeWriter::new(MAX_DATA_TABLE_SERIALIZED_BYTES);
        let serialized = serde_json::to_writer(&mut writer, self);
        if writer.exceeded {
            return Err(format!(
                "serialized data table envelope exceeds the {MAX_DATA_TABLE_SERIALIZED_BYTES}-byte limit"
            ));
        }
        serialized.map_err(|_| "data table envelope could not be serialized".to_owned())
    }
}

/// Result of decoding an envelope without discarding unsupported content.
#[derive(Debug, Clone, PartialEq)]
pub enum DecodedDataTable {
    Typed(DataTable),
    Opaque(OpaqueDataTable),
}

/// Sheet-owned table record that serializes through the bounded opaque envelope.
///
/// The payload string lets older readers preserve future schemas and fields
/// without decoding and re-encoding their contents.
#[derive(Debug, Clone, PartialEq)]
pub enum DataTableRecord {
    Typed(DataTable),
    Opaque(OpaqueDataTable),
}

impl DataTableRecord {
    pub fn from_table(table: DataTable) -> Result<Self, String> {
        table.validate()?;
        Ok(Self::Typed(table))
    }

    pub fn id(&self) -> Option<DataTableId> {
        match self {
            Self::Typed(table) => Some(table.id),
            Self::Opaque(_) => None,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Typed(table) => table.validate(),
            Self::Opaque(table) => table.validate(),
        }
    }

    fn envelope(&self) -> Result<RawJsonEnvelope, String> {
        match self {
            Self::Typed(table) => {
                let raw = serde_json::to_vec(table)
                    .map_err(|error| format!("data table could not be serialized: {error}"))?;
                RawJsonEnvelope::new(table.schema, &raw)
            }
            Self::Opaque(table) => Ok(RawJsonEnvelope {
                schema: table.schema,
                payload: table.raw.clone(),
            }),
        }
    }
}

impl Serialize for DataTableRecord {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.envelope()
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for DataTableRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let envelope = RawJsonEnvelope::deserialize(deserializer)?;
        Ok(match envelope.decode() {
            DecodedDataTable::Typed(table) => Self::Typed(table),
            DecodedDataTable::Opaque(table) => Self::Opaque(table),
        })
    }
}

/// Fully retained payload that cannot safely be interpreted by this version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpaqueDataTable {
    pub schema: u16,
    pub raw: RawJson,
}

impl OpaqueDataTable {
    pub fn validate(&self) -> Result<(), String> {
        if self.raw.as_bytes().len() > MAX_DATA_TABLE_SERIALIZED_BYTES {
            return Err(format!(
                "opaque data table exceeds the {MAX_DATA_TABLE_SERIALIZED_BYTES}-byte limit"
            ));
        }
        let mut writer = BoundedSizeWriter::new(MAX_DATA_TABLE_SERIALIZED_BYTES);
        let serialized = serde_json::to_writer(&mut writer, self);
        if writer.exceeded {
            return Err(format!(
                "serialized opaque data table exceeds the {MAX_DATA_TABLE_SERIALIZED_BYTES}-byte limit"
            ));
        }
        serialized.map_err(|_| "opaque data table could not be serialized".to_owned())
    }
}

fn validate_bounded_text(
    text: &str,
    max_chars: usize,
    description: &str,
    nonempty: bool,
) -> Result<(), String> {
    if nonempty && text.trim().is_empty() {
        return Err(format!("{description} must not be empty"));
    }
    if text.chars().count() > max_chars {
        return Err(format!("{description} exceeds {max_chars} characters"));
    }
    Ok(())
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

struct BoundedSizeWriter {
    limit: usize,
    bytes: usize,
    exceeded: bool,
}

impl BoundedSizeWriter {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            bytes: 0,
            exceeded: false,
        }
    }
}

impl Write for BoundedSizeWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let Some(next) = self.bytes.checked_add(buffer.len()) else {
            self.exceeded = true;
            return Err(io::Error::other("serialized size overflow"));
        };
        if next > self.limit {
            self.exceeded = true;
            return Err(io::Error::other("serialized size limit exceeded"));
        }
        self.bytes = next;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_table() -> DataTable {
        let mut table = DataTable::new(DataTableId(1));
        table.columns = vec![
            Column::new(ColumnId(11), "name", ColumnKind::Text),
            Column::new(ColumnId(12), "value", ColumnKind::Number),
        ];
        table.rows = vec![Row::new(
            RowId(21),
            vec![Cell::Text("sample".into()), Cell::Number(3.5)],
        )];
        table
    }

    #[test]
    fn number_parser_requires_a_choice_for_ambiguous_canonical_and_locale_values() {
        assert_eq!(
            parse_number_text("1.234,5", ',', Some('.')).unwrap(),
            NumberParse::Value(1234.5)
        );
        assert_eq!(
            parse_number_text("1.234", ',', Some('.')).unwrap(),
            NumberParse::Ambiguous {
                canonical: 1.234,
                locale: 1234.0,
            }
        );
        assert_eq!(
            parse_number_text("1,234", '.', Some(',')).unwrap(),
            NumberParse::Value(1234.0)
        );
        assert!(parse_number_text("12,34,567", '.', Some(',')).is_err());
        assert!(parse_number_text("1e9999", '.', Some(',')).is_err());
    }

    #[test]
    fn typed_cell_input_keeps_unparsed_values_instead_of_coercing_them() {
        assert_eq!(
            parse_cell_text("1.234", ColumnKind::Number, ',', Some('.')).unwrap(),
            Cell::Invalid {
                raw: "1.234".into(),
                reason: InvalidReason::Ambiguous,
            }
        );
        assert_eq!(
            parse_cell_text("45658", ColumnKind::Date, '.', Some(',')).unwrap(),
            Cell::Invalid {
                raw: "45658".into(),
                reason: InvalidReason::Parse,
            }
        );
        assert_eq!(
            parse_cell_text(
                "2025-01-02T09:15Z",
                ColumnKind::DateTime {
                    zone_mode: DateTimeZoneMode::Floating,
                },
                '.',
                Some(','),
            )
            .unwrap(),
            Cell::Invalid {
                raw: "2025-01-02T09:15Z".into(),
                reason: InvalidReason::MixedZoneMode,
            }
        );
        assert_eq!(
            parse_cell_text("javascript:alert(1)", ColumnKind::Link, '.', Some(',')).unwrap(),
            Cell::Invalid {
                raw: "javascript:alert(1)".into(),
                reason: InvalidReason::InvalidLink,
            }
        );
    }

    #[test]
    fn date_time_parser_preserves_zone_mode_unknown_offset_and_invalid_precision() {
        let floating =
            parse_date_time_text("2025-01-02 09:15", DateTimeZoneMode::Floating).unwrap();
        assert_eq!(floating.hour, 9);
        assert_eq!(floating.second, 0);
        assert!(
            parse_date_time_text("2025-01-02T09:15:30-00:00", DateTimeZoneMode::Offset)
                .unwrap()
                .unknown_offset
        );
        assert_eq!(
            parse_date_time_text("2025-01-02T09:15Z", DateTimeZoneMode::Floating),
            Err(InvalidReason::MixedZoneMode)
        );
        assert_eq!(
            parse_date_time_text("2025-01-02T09:15:30.5Z", DateTimeZoneMode::Offset),
            Err(InvalidReason::Unsupported)
        );
        assert_eq!(
            parse_date_time_text("2025-01-02T09:15:60Z", DateTimeZoneMode::Offset),
            Err(InvalidReason::Unsupported)
        );
        assert_eq!(
            parse_date_time_text("0001-01-01T00:30+01:00", DateTimeZoneMode::Offset),
            Err(InvalidReason::OutOfRange)
        );
        assert!(
            std::panic::catch_unwind(|| {
                parse_date_time_text("2025-01-02T", DateTimeZoneMode::Floating)
            })
            .unwrap()
            .is_err()
        );
    }

    #[test]
    fn data_diagnostics_identify_invalid_cells_and_unknown_offsets() {
        let date = LocalDate::new(2025, 1, 2).unwrap();
        let mut table = DataTable::new(DataTableId(1));
        table.columns = vec![
            Column::new(ColumnId(11), "amount", ColumnKind::Number),
            Column::new(
                ColumnId(12),
                "when",
                ColumnKind::DateTime {
                    zone_mode: DateTimeZoneMode::Offset,
                },
            ),
        ];
        table.rows.push(Row::new(
            RowId(21),
            vec![
                Cell::Invalid {
                    raw: "1.234".into(),
                    reason: InvalidReason::Ambiguous,
                },
                Cell::DateTime(DateTimeValue::offset(date, 9, 0, 0, 0, true)),
            ],
        ));
        let diagnostics = diagnose_data_table(&DataTableRecord::Typed(table));
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code)
                .collect::<Vec<_>>(),
            vec![
                DataDiagnosticCode::InvalidCell,
                DataDiagnosticCode::Ambiguous,
                DataDiagnosticCode::UnknownOffset,
            ]
        );
    }

    #[test]
    fn table_commands_preserve_cell_identity_and_increment_revision_atomically() {
        let mut table = sample_table();
        table.move_column(ColumnId(12), 0).unwrap();
        assert_eq!(table.columns[0].id, ColumnId(12));
        assert_eq!(
            table.rows[0].cells,
            vec![Cell::Number(3.5), Cell::Text("sample".into())]
        );
        assert_eq!(table.revision, 1);

        table
            .change_column_kind(ColumnId(11), ColumnKind::Number)
            .unwrap();
        assert_eq!(
            table.rows[0].cells[1],
            Cell::Invalid {
                raw: "sample".into(),
                reason: InvalidReason::TypeMismatch,
            }
        );
        assert_eq!(table.revision, 2);

        let before = table.clone();
        assert!(
            table
                .insert_row(0, Row::new(RowId(21), vec![Cell::Empty, Cell::Empty]))
                .is_err()
        );
        assert_eq!(table, before);
    }

    #[test]
    fn validates_limits_alignment_and_atomic_row_rejection() {
        let mut table = DataTable::new(DataTableId(1));
        table.columns = (1..=MAX_DATA_TABLE_COLUMNS as u64 + 1)
            .map(|id| Column::new(ColumnId(id), format!("c{id}"), ColumnKind::Text))
            .collect();
        assert!(table.validate().unwrap_err().contains("column"));

        let mut table = sample_table();
        table.validate().unwrap();
        let before = table.clone();
        assert!(
            table
                .try_add_row(Row::new(RowId(22), vec![Cell::Text("short".into())]))
                .is_err()
        );
        assert_eq!(table, before);

        let mut maximum = DataTable::new(DataTableId(2));
        maximum.columns = (1..=20)
            .map(|id| Column::new(ColumnId(id), format!("c{id}"), ColumnKind::Text))
            .collect();
        maximum.rows = (1..=MAX_DATA_TABLE_ROWS as u64)
            .map(|id| Row::new(RowId(id), vec![Cell::Empty; 20]))
            .collect();
        maximum.validate().unwrap();
        let before = maximum.clone();
        assert!(
            maximum
                .try_add_row(Row::new(RowId(5_001), vec![Cell::Empty; 20]))
                .unwrap_err()
                .contains("row")
        );
        assert_eq!(maximum, before);
    }

    #[test]
    fn preserves_invalid_raw_text_and_checks_text_bounds() {
        let mut table = DataTable::new(DataTableId(1));
        table.columns = vec![Column::new(ColumnId(1), "number", ColumnKind::Number)];
        table.rows = vec![Row::new(
            RowId(1),
            vec![Cell::Invalid {
                raw: "1,23?".into(),
                reason: InvalidReason::Ambiguous,
            }],
        )];
        table.validate().unwrap();
        let encoded = serde_json::to_string(&table).unwrap();
        let decoded: DataTable = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, table);
        assert!(matches!(
            &decoded.rows[0].cells[0],
            Cell::Invalid { raw, .. } if raw == "1,23?"
        ));

        table.rows[0].cells[0] = Cell::Invalid {
            raw: "x".repeat(MAX_DATA_TABLE_TEXT_CHARS + 1),
            reason: InvalidReason::Parse,
        };
        assert!(table.validate().unwrap_err().contains("raw value"));
    }

    #[test]
    fn validates_stable_id_uniqueness_and_finite_numbers() {
        let mut table = sample_table();
        table.columns[1].id = table.columns[0].id;
        assert!(
            table
                .validate()
                .unwrap_err()
                .contains("duplicate column ID")
        );

        let mut table = sample_table();
        table.rows[0].cells[1] = Cell::Number(f64::NAN);
        assert!(table.validate().unwrap_err().contains("finite"));
        table.rows[0].cells[1] = Cell::Number(f64::INFINITY);
        assert!(table.validate().unwrap_err().contains("finite"));

        let mut table = sample_table();
        table.rows.push(table.rows[0].clone());
        assert!(table.validate().unwrap_err().contains("duplicate row ID"));
    }

    #[test]
    fn opaque_json_envelope_round_trips_unknown_payload_exactly() {
        let payload = br#" { "futureKind" : {"n": 1234567890123456789012345}, "extra":true } "#;
        let envelope = RawJsonEnvelope::new(72, payload).unwrap();
        envelope.validate().unwrap();
        let encoded = serde_json::to_vec(&envelope).unwrap();
        let decoded: RawJsonEnvelope = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded.payload.as_bytes(), payload);
        assert!(matches!(
            decoded.decode(),
            DecodedDataTable::Opaque(OpaqueDataTable { schema: 72, .. })
        ));
        assert!(RawJson::from_bytes(&vec![b' '; MAX_DATA_TABLE_SERIALIZED_BYTES + 1]).is_err());
        assert!(RawJson::from_bytes(b"{broken").is_err());
    }

    #[test]
    fn data_table_record_retains_unknown_schema_and_decodes_known_table() {
        let table = sample_table();
        let record = DataTableRecord::from_table(table.clone()).unwrap();
        let encoded = serde_json::to_vec(&record).unwrap();
        let decoded: DataTableRecord = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, DataTableRecord::Typed(table));

        let future = DataTableRecord::Opaque(OpaqueDataTable {
            schema: 99,
            raw: RawJson::from_bytes(br#"{"future": [1, 2, 3]}"#).unwrap(),
        });
        let encoded = serde_json::to_vec(&future).unwrap();
        let decoded: DataTableRecord = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, future);
    }

    #[test]
    fn date_time_validates_zone_modes_offsets_and_supported_range() {
        let date = LocalDate::new(2024, 2, 29).unwrap();
        let floating = DateTimeValue::floating(date, 9, 15, 30);
        floating.validate(DateTimeZoneMode::Floating).unwrap();
        assert!(floating.validate(DateTimeZoneMode::Offset).is_err());

        let unknown = DateTimeValue::offset(date, 9, 15, 30, 0, true);
        unknown.validate(DateTimeZoneMode::Offset).unwrap();
        assert_eq!(
            unknown.utc_seconds(),
            Some(i64::from(date.ordinal()) * SECONDS_PER_DAY + 9 * 3_600 + 15 * 60 + 30)
        );
        assert!(
            DateTimeValue::offset(date, 9, 15, 30, 1_440, false)
                .validate(DateTimeZoneMode::Offset)
                .is_err()
        );
        assert!(
            DateTimeValue::offset(date, 24, 0, 0, 0, false)
                .validate(DateTimeZoneMode::Offset)
                .is_err()
        );
        assert!(
            DateTimeValue::offset(LocalDate::MIN, 0, 30, 0, 60, false)
                .validate(DateTimeZoneMode::Offset)
                .unwrap_err()
                .contains("outside")
        );
        let max = DateTimeValue::offset(LocalDate::MAX, 23, 30, 0, -60, false);
        assert!(max.validate(DateTimeZoneMode::Offset).is_err());
    }

    #[test]
    fn enforces_serialized_table_size_and_unknown_kind_fallback() {
        let mut table = DataTable::new(DataTableId(1));
        table.columns = vec![Column::new(ColumnId(1), "text", ColumnKind::Text)];
        table.rows = vec![Row::new(
            RowId(1),
            vec![Cell::Text("x".repeat(MAX_DATA_TABLE_TEXT_CHARS))],
        )];
        table.rows.extend((2..=MAX_DATA_TABLE_ROWS).map(|id| {
            Row::new(
                RowId(id as u64),
                vec![Cell::Text("x".repeat(MAX_DATA_TABLE_TEXT_CHARS))],
            )
        }));
        assert!(table.validate().unwrap_err().contains("serialized"));

        let unknown = RawJsonEnvelope::new(
            DATA_TABLE_SCHEMA,
            br#"{"id":1,"columns":[{"id":1,"name":"x","kind":"future"}],"rows":[]}"#,
        )
        .unwrap();
        assert!(matches!(unknown.decode(), DecodedDataTable::Opaque(_)));
    }
}
