//! Timeline column roles, event diagnostics, ordering, and row sorting.

use crate::data_table::{
    Cell, Column, ColumnId, ColumnKind, DataTable, DateTimeValue, DateTimeZoneMode, RowId,
};
use crate::smart_object::SmartObjectRef;
use std::collections::{BTreeMap, HashSet};

pub const EVENT_ID_ROLE: &str = "event_id";
pub const START_ROLE: &str = "start";
pub const END_ROLE: &str = "end";
pub const TITLE_ROLE: &str = "title";
pub const DESCRIPTION_ROLE: &str = "description";
pub const LINK_ROLE: &str = "link";
pub const LANE_ROLE: &str = "lane";
pub const MARKER_ROLE: &str = "marker";
pub const MAX_EVENT_ID_CHARS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineBinding {
    pub event_id: ColumnId,
    pub start: ColumnId,
    pub end: Option<ColumnId>,
    pub title: ColumnId,
    pub description: Option<ColumnId>,
    pub link: Option<ColumnId>,
    pub lane: Option<ColumnId>,
    pub marker: Option<ColumnId>,
}

impl TimelineBinding {
    pub fn from_smart_object(object: &SmartObjectRef) -> Result<Self, String> {
        fn role(
            bindings: &BTreeMap<String, Vec<ColumnId>>,
            name: &str,
            required: bool,
        ) -> Result<Option<ColumnId>, String> {
            match bindings.get(name) {
                Some(columns) if columns.len() == 1 => Ok(Some(columns[0])),
                Some(_) => Err(format!("timeline role {name} must bind exactly one column")),
                None if required => Err(format!("timeline role {name} is required")),
                None => Ok(None),
            }
        }

        Ok(Self {
            event_id: role(&object.bindings, EVENT_ID_ROLE, true)?.expect("required role"),
            start: role(&object.bindings, START_ROLE, true)?.expect("required role"),
            end: role(&object.bindings, END_ROLE, false)?,
            title: role(&object.bindings, TITLE_ROLE, true)?.expect("required role"),
            description: role(&object.bindings, DESCRIPTION_ROLE, false)?,
            link: role(&object.bindings, LINK_ROLE, false)?,
            lane: role(&object.bindings, LANE_ROLE, false)?,
            marker: role(&object.bindings, MARKER_ROLE, false)?,
        })
    }

    pub fn validate(&self, table: &DataTable) -> Result<(), String> {
        let column = |id: ColumnId, role: &str| {
            table
                .columns
                .iter()
                .find(|column| column.id == id)
                .ok_or_else(|| format!("timeline role {role} references missing column {id}"))
        };
        require_kind(
            column(self.event_id, EVENT_ID_ROLE)?,
            ColumnKind::Text,
            EVENT_ID_ROLE,
        )?;
        let start = column(self.start, START_ROLE)?;
        if !matches!(start.kind, ColumnKind::Date | ColumnKind::DateTime { .. }) {
            return Err("timeline start role must use Date or DateTime".into());
        }
        if let Some(id) = self.end
            && column(id, END_ROLE)?.kind != start.kind
        {
            return Err("timeline end role must match the start kind and zone mode".into());
        }
        require_kind(
            column(self.title, TITLE_ROLE)?,
            ColumnKind::Text,
            TITLE_ROLE,
        )?;
        if let Some(id) = self.description {
            require_kind(
                column(id, DESCRIPTION_ROLE)?,
                ColumnKind::Text,
                DESCRIPTION_ROLE,
            )?;
        }
        if let Some(id) = self.link {
            require_kind(column(id, LINK_ROLE)?, ColumnKind::Link, LINK_ROLE)?;
        }
        if let Some(id) = self.lane {
            require_kind(column(id, LANE_ROLE)?, ColumnKind::Text, LANE_ROLE)?;
        }
        if let Some(id) = self.marker {
            require_kind(column(id, MARKER_ROLE)?, ColumnKind::Text, MARKER_ROLE)?;
        }
        Ok(())
    }
}

fn require_kind(column: &Column, kind: ColumnKind, role: &str) -> Result<(), String> {
    if column.kind == kind {
        Ok(())
    } else {
        Err(format!("timeline role {role} must use {kind:?}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimelineDiagnosticCode {
    EmptyEventId,
    InvalidEventId,
    DuplicateEventId,
    MissingStart,
    InvalidCell,
    InvalidEnd,
    EndBeforeStart,
    MissingTitle,
    InvalidMarker,
    MixedZoneMode,
    UnboundRole,
    MissingColumn,
    LimitExceeded,
}

impl TimelineDiagnosticCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EmptyEventId => "empty-event-id",
            Self::InvalidEventId => "invalid-event-id",
            Self::DuplicateEventId => "duplicate-event-id",
            Self::MissingStart => "missing-start",
            Self::InvalidCell => "invalid-cell",
            Self::InvalidEnd => "invalid-end",
            Self::EndBeforeStart => "end-before-start",
            Self::MissingTitle => "missing-title",
            Self::InvalidMarker => "invalid-marker",
            Self::MixedZoneMode => "mixed-zone-mode",
            Self::UnboundRole => "unbound-role",
            Self::MissingColumn => "missing-column",
            Self::LimitExceeded => "limit-exceeded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineDiagnostic {
    pub code: TimelineDiagnosticCode,
    pub row: Option<RowId>,
    pub column: Option<ColumnId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TimelineDiagnostics {
    pub items: Vec<TimelineDiagnostic>,
    pub overflow: usize,
}

impl TimelineDiagnostics {
    fn add(&mut self, diagnostic: TimelineDiagnostic) {
        if self.items.contains(&diagnostic) {
            return;
        }
        if self.items.len() >= 200 {
            self.overflow = self.overflow.saturating_add(1);
        } else {
            self.items.push(diagnostic);
        }
    }
}

pub fn diagnose_timeline(table: &DataTable, binding: &TimelineBinding) -> TimelineDiagnostics {
    let mut diagnostics = TimelineDiagnostics::default();
    if let Err(error) = binding.validate(table) {
        let code = if error.contains("missing column") {
            TimelineDiagnosticCode::MissingColumn
        } else if error.contains("zone mode") || error.contains("start kind") {
            TimelineDiagnosticCode::MixedZoneMode
        } else {
            TimelineDiagnosticCode::UnboundRole
        };
        diagnostics.add(TimelineDiagnostic {
            code,
            row: None,
            column: None,
        });
        return diagnostics;
    }

    let column_index = |id| table.columns.iter().position(|column| column.id == id);
    let event_id_index = column_index(binding.event_id).expect("validated event ID role");
    let start_index = column_index(binding.start).expect("validated start role");
    let end_index = binding.end.and_then(column_index);
    let title_index = column_index(binding.title).expect("validated title role");
    let marker_index = binding.marker.and_then(column_index);
    let mut seen_ids = HashSet::new();

    for row in &table.rows {
        match &row.cells[event_id_index] {
            Cell::Text(value) if value.trim().is_empty() => diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::EmptyEventId,
                row: Some(row.id),
                column: Some(binding.event_id),
            }),
            Cell::Text(value) => {
                if value.trim() != value || value.chars().count() > MAX_EVENT_ID_CHARS {
                    diagnostics.add(TimelineDiagnostic {
                        code: TimelineDiagnosticCode::InvalidEventId,
                        row: Some(row.id),
                        column: Some(binding.event_id),
                    });
                } else if !seen_ids.insert(value.as_str()) {
                    diagnostics.add(TimelineDiagnostic {
                        code: TimelineDiagnosticCode::DuplicateEventId,
                        row: Some(row.id),
                        column: Some(binding.event_id),
                    });
                }
            }
            Cell::Empty => diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::EmptyEventId,
                row: Some(row.id),
                column: Some(binding.event_id),
            }),
            Cell::Invalid { .. } => diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::InvalidCell,
                row: Some(row.id),
                column: Some(binding.event_id),
            }),
            _ => diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::InvalidCell,
                row: Some(row.id),
                column: Some(binding.event_id),
            }),
        }

        let start = match &row.cells[start_index] {
            Cell::Empty => {
                diagnostics.add(TimelineDiagnostic {
                    code: TimelineDiagnosticCode::MissingStart,
                    row: Some(row.id),
                    column: Some(binding.start),
                });
                None
            }
            Cell::Invalid { .. } => {
                diagnostics.add(TimelineDiagnostic {
                    code: TimelineDiagnosticCode::InvalidCell,
                    row: Some(row.id),
                    column: Some(binding.start),
                });
                None
            }
            cell => timeline_instant(cell, &table.columns[start_index].kind),
        };

        if let (Some(start), Some(end_index), Some(end_column)) = (start, end_index, binding.end) {
            match &row.cells[end_index] {
                Cell::Empty => {}
                Cell::Invalid { .. } => diagnostics.add(TimelineDiagnostic {
                    code: TimelineDiagnosticCode::InvalidEnd,
                    row: Some(row.id),
                    column: Some(end_column),
                }),
                cell => {
                    if let Some(end) = timeline_instant(cell, &table.columns[end_index].kind)
                        && end < start
                    {
                        diagnostics.add(TimelineDiagnostic {
                            code: TimelineDiagnosticCode::EndBeforeStart,
                            row: Some(row.id),
                            column: Some(end_column),
                        });
                    }
                }
            }
        }

        if matches!(&row.cells[title_index], Cell::Empty)
            || matches!(&row.cells[title_index], Cell::Text(value) if value.trim().is_empty())
        {
            diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::MissingTitle,
                row: Some(row.id),
                column: Some(binding.title),
            });
        } else if matches!(&row.cells[title_index], Cell::Invalid { .. }) {
            diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::InvalidCell,
                row: Some(row.id),
                column: Some(binding.title),
            });
        }

        if let Some(index) = marker_index
            && matches!(&row.cells[index], Cell::Text(value) if !matches!(value.as_str(), "dot" | "diamond" | "flag" | "bar" | "callout"))
        {
            diagnostics.add(TimelineDiagnostic {
                code: TimelineDiagnosticCode::InvalidMarker,
                row: Some(row.id),
                column: binding.marker,
            });
        }
    }
    diagnostics
}

/// Returns display order without mutating the table. Unplaced events stay last,
/// and exact ties retain their original row order.
pub fn ordered_event_rows(
    table: &DataTable,
    binding: &TimelineBinding,
) -> Result<Vec<RowId>, String> {
    binding.validate(table)?;
    let start_index = table
        .columns
        .iter()
        .position(|column| column.id == binding.start)
        .expect("validated start role");
    let end_index = binding
        .end
        .and_then(|id| table.columns.iter().position(|column| column.id == id));
    let start_kind = &table.columns[start_index].kind;
    let mut events = table
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let start = timeline_instant(&row.cells[start_index], start_kind);
            let end = end_index.and_then(|end_index| {
                timeline_instant(&row.cells[end_index], &table.columns[end_index].kind)
            });
            let duration = match (start, end) {
                (Some(start), Some(end)) if end > start => end - start,
                _ => 0,
            };
            (index, row.id, start, duration)
        })
        .collect::<Vec<_>>();
    events.sort_by(|first, second| {
        match (first.2, second.2) {
            (Some(first_start), Some(second_start)) => first_start.cmp(&second_start),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => first.0.cmp(&second.0),
        }
        .then_with(|| {
            let first_point = first.3 == 0;
            let second_point = second.3 == 0;
            second_point.cmp(&first_point)
        })
        .then_with(|| first.3.cmp(&second.3))
        .then_with(|| first.0.cmp(&second.0))
    });
    Ok(events.into_iter().map(|event| event.1).collect())
}

pub fn sort_rows_by_start(table: &mut DataTable, binding: &TimelineBinding) -> Result<(), String> {
    let ordered = ordered_event_rows(table, binding)?;
    table.reorder_rows(&ordered)
}

pub(crate) fn timeline_instant(cell: &Cell, kind: &ColumnKind) -> Option<i64> {
    match (cell, kind) {
        (Cell::Date(date), ColumnKind::Date) => Some(i64::from(date.ordinal())),
        (Cell::DateTime(value), ColumnKind::DateTime { zone_mode }) => match zone_mode {
            DateTimeZoneMode::Floating => Some(civil_seconds(*value)),
            DateTimeZoneMode::Offset => value.utc_seconds(),
        },
        _ => None,
    }
}

fn civil_seconds(value: DateTimeValue) -> i64 {
    i64::from(value.date.ordinal()) * 86_400
        + i64::from(value.hour) * 3_600
        + i64::from(value.minute) * 60
        + i64::from(value.second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_table::{Column, InvalidReason, Row};
    use crate::schedule::LocalDate;

    fn date(year: u16, month: u8, day: u8) -> Cell {
        Cell::Date(LocalDate::new(year, month, day).unwrap())
    }

    fn sample() -> (DataTable, TimelineBinding) {
        let mut table = DataTable::new(crate::data_table::DataTableId(1));
        table.columns = vec![
            Column::new(ColumnId(11), "event_id", ColumnKind::Text),
            Column::new(ColumnId(12), "start", ColumnKind::Date),
            Column::new(ColumnId(13), "end", ColumnKind::Date),
            Column::new(ColumnId(14), "title", ColumnKind::Text),
            Column::new(ColumnId(15), "marker", ColumnKind::Text),
        ];
        let binding = TimelineBinding {
            event_id: ColumnId(11),
            start: ColumnId(12),
            end: Some(ColumnId(13)),
            title: ColumnId(14),
            description: None,
            link: None,
            lane: None,
            marker: Some(ColumnId(15)),
        };
        table.rows = vec![
            Row::new(
                RowId(21),
                vec![
                    Cell::Text("long".into()),
                    date(2025, 1, 1),
                    date(2025, 1, 4),
                    Cell::Text("Long span".into()),
                    Cell::Text("bar".into()),
                ],
            ),
            Row::new(
                RowId(22),
                vec![
                    Cell::Text("point".into()),
                    date(2025, 1, 1),
                    Cell::Empty,
                    Cell::Text("Point".into()),
                    Cell::Text("dot".into()),
                ],
            ),
            Row::new(
                RowId(23),
                vec![
                    Cell::Text("short".into()),
                    date(2025, 1, 1),
                    date(2025, 1, 2),
                    Cell::Text("Short span".into()),
                    Cell::Text("bar".into()),
                ],
            ),
            Row::new(
                RowId(24),
                vec![
                    Cell::Text("unplaced".into()),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Text("Unplaced".into()),
                    Cell::Empty,
                ],
            ),
        ];
        (table, binding)
    }

    #[test]
    fn event_order_places_points_then_short_spans_and_unplaced_rows_last() {
        let (table, binding) = sample();
        assert_eq!(
            ordered_event_rows(&table, &binding).unwrap(),
            vec![RowId(22), RowId(23), RowId(21), RowId(24)]
        );
    }

    #[test]
    fn sort_is_atomic_and_uses_one_revision() {
        let (mut table, binding) = sample();
        let revision = table.revision;
        sort_rows_by_start(&mut table, &binding).unwrap();
        assert_eq!(table.revision, revision + 1);
        assert_eq!(
            table.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            vec![RowId(22), RowId(23), RowId(21), RowId(24)]
        );
        sort_rows_by_start(&mut table, &binding).unwrap();
        assert_eq!(table.revision, revision + 1);
    }

    #[test]
    fn diagnoses_duplicate_empty_ids_bad_markers_and_invalid_or_reversed_spans() {
        let (mut table, binding) = sample();
        table.rows[1].cells[0] = Cell::Text("long".into());
        table.rows[1].cells[2] = date(2024, 12, 31);
        table.rows[2].cells[0] = Cell::Empty;
        table.rows[2].cells[2] = Cell::Invalid {
            raw: "not a date".into(),
            reason: InvalidReason::Parse,
        };
        table.rows[2].cells[3] = Cell::Empty;
        table.rows[2].cells[4] = Cell::Text("triangle".into());
        let diagnostics = diagnose_timeline(&table, &binding);
        let codes = diagnostics
            .items
            .iter()
            .map(|item| item.code)
            .collect::<Vec<_>>();
        assert!(codes.contains(&TimelineDiagnosticCode::DuplicateEventId));
        assert!(codes.contains(&TimelineDiagnosticCode::EmptyEventId));
        assert!(codes.contains(&TimelineDiagnosticCode::EndBeforeStart));
        assert!(codes.contains(&TimelineDiagnosticCode::InvalidEnd));
        assert!(codes.contains(&TimelineDiagnosticCode::MissingTitle));
        assert!(codes.contains(&TimelineDiagnosticCode::InvalidMarker));
    }

    #[test]
    fn rejects_end_zone_mismatch_without_rewriting_values() {
        let (mut table, mut binding) = sample();
        table.columns[2].kind = ColumnKind::DateTime {
            zone_mode: DateTimeZoneMode::Floating,
        };
        binding.end = Some(ColumnId(13));
        assert!(binding.validate(&table).unwrap_err().contains("zone mode"));
    }

    #[test]
    fn offset_events_sort_by_utc_and_preserve_equal_instant_order() {
        let date = LocalDate::new(2025, 1, 2).unwrap();
        let mut table = DataTable::new(crate::data_table::DataTableId(2));
        table.columns = vec![
            Column::new(ColumnId(31), "event_id", ColumnKind::Text),
            Column::new(
                ColumnId(32),
                "start",
                ColumnKind::DateTime {
                    zone_mode: DateTimeZoneMode::Offset,
                },
            ),
            Column::new(ColumnId(33), "title", ColumnKind::Text),
        ];
        table.rows = vec![
            Row::new(
                RowId(41),
                vec![
                    Cell::Text("first".into()),
                    Cell::DateTime(DateTimeValue::offset(date, 10, 0, 0, 120, false)),
                    Cell::Text("First".into()),
                ],
            ),
            Row::new(
                RowId(42),
                vec![
                    Cell::Text("second".into()),
                    Cell::DateTime(DateTimeValue::offset(date, 9, 0, 0, 60, false)),
                    Cell::Text("Second".into()),
                ],
            ),
            Row::new(
                RowId(43),
                vec![
                    Cell::Text("earlier".into()),
                    Cell::DateTime(DateTimeValue::offset(date, 7, 30, 0, 0, false)),
                    Cell::Text("Earlier".into()),
                ],
            ),
        ];
        let binding = TimelineBinding {
            event_id: ColumnId(31),
            start: ColumnId(32),
            end: None,
            title: ColumnId(33),
            description: None,
            link: None,
            lane: None,
            marker: None,
        };
        assert_eq!(
            ordered_event_rows(&table, &binding).unwrap(),
            vec![RowId(43), RowId(41), RowId(42)]
        );
    }
}
