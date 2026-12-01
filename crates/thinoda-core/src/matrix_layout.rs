//! Deterministic matrix (grid) distribution for a set of rectangles.
//!
//! Callers own the document edit; this module only computes new centres. Cell
//! assignment is derived from the current arrangement, so users reorder items
//! by moving them and distributing again. Re-running on an already distributed
//! set returns the same centres.

use crate::{Rect, Vec2, graph_layout::MAX_LAYOUT_NODES};

const MAX_SPACING: f32 = 10_000.0;
/// Coordinates are compared at 0.01 sheet units so tiny float noise cannot
/// reorder items; exact ties fall back to input order.
const QUANTUM: f32 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatrixOrder {
    /// Rows are taken from vertical positions; columns are distributed per row.
    RowsFirst,
    /// Columns are taken from horizontal positions; rows are distributed per column.
    ColumnsFirst,
    /// Uniform cells in reading order, with the most nearly square overall grid.
    Auto,
}

/// Returns the new centre of every node, in input order.
///
/// Ties are broken by input index, so callers pass nodes in a stable order.
/// Every node is centred in its cell, cells are separated by `spacing`, and
/// the occupied result keeps the top-left of the nodes' current bounds.
pub fn layout_matrix(
    order: MatrixOrder,
    nodes: &[Rect],
    spacing: f32,
) -> Result<Vec<Vec2>, String> {
    if nodes.len() > MAX_LAYOUT_NODES {
        return Err(format!("layouts support at most {MAX_LAYOUT_NODES} items"));
    }
    if !(spacing.is_finite() && (0.0..=MAX_SPACING).contains(&spacing)) {
        return Err("layout spacing is out of range".into());
    }
    for rect in nodes {
        let finite = [rect.min.x, rect.min.y, rect.size.x, rect.size.y]
            .iter()
            .all(|value| value.is_finite());
        if !finite || rect.size.x < 0.0 || rect.size.y < 0.0 {
            return Err("layout item geometry is invalid".into());
        }
    }
    if nodes.is_empty() {
        return Ok(Vec::new());
    }

    // (row, column) of every node.
    let mut cells = vec![(0usize, 0usize); nodes.len()];
    let size = |index: usize| nodes[index].size;
    let (rows, columns) = match order {
        MatrixOrder::RowsFirst => {
            let lines = cluster(nodes, Axis::Y);
            for (row, line) in lines.iter().enumerate() {
                for (column, &index) in line.iter().enumerate() {
                    cells[index] = (row, column);
                }
            }
            let columns = lines.iter().map(Vec::len).max().unwrap_or(0);
            (lines.len(), columns)
        }
        MatrixOrder::ColumnsFirst => {
            let lines = cluster(nodes, Axis::X);
            for (column, line) in lines.iter().enumerate() {
                for (row, &index) in line.iter().enumerate() {
                    cells[index] = (row, column);
                }
            }
            let rows = lines.iter().map(Vec::len).max().unwrap_or(0);
            (rows, lines.len())
        }
        MatrixOrder::Auto => {
            let reading: Vec<usize> = cluster(nodes, Axis::Y).into_iter().flatten().collect();
            let cell = nodes.iter().fold(Vec2::ZERO, |cell, rect| {
                Vec2::new(cell.x.max(rect.size.x), cell.y.max(rect.size.y))
            });
            let columns = auto_columns(nodes.len(), cell, spacing);
            for (position, index) in reading.into_iter().enumerate() {
                cells[index] = (position / columns, position % columns);
            }
            (nodes.len().div_ceil(columns), columns)
        }
    };

    let mut heights = vec![0.0f32; rows];
    let mut widths = vec![0.0f32; columns];
    for (index, &(row, column)) in cells.iter().enumerate() {
        heights[row] = heights[row].max(size(index).y);
        widths[column] = widths[column].max(size(index).x);
    }
    if order == MatrixOrder::Auto {
        let (width, height) = (
            widths.iter().copied().fold(0.0, f32::max),
            heights.iter().copied().fold(0.0, f32::max),
        );
        widths.fill(width);
        heights.fill(height);
    }
    let offsets = |extents: &[f32]| {
        let mut position = 0.0f32;
        extents
            .iter()
            .map(|extent| {
                let start = position;
                position += extent + spacing;
                start
            })
            .collect::<Vec<_>>()
    };
    let (tops, lefts) = (offsets(&heights), offsets(&widths));
    let centres: Vec<Vec2> = cells
        .iter()
        .map(|&(row, column)| {
            Vec2::new(
                lefts[column] + widths[column] / 2.0,
                tops[row] + heights[row] / 2.0,
            )
        })
        .collect();

    let min_of = |points: &mut dyn Iterator<Item = Vec2>| {
        points.fold(Vec2::new(f32::INFINITY, f32::INFINITY), |a, b| {
            Vec2::new(a.x.min(b.x), a.y.min(b.y))
        })
    };
    let original = min_of(&mut nodes.iter().map(|rect| Vec2::new(rect.min.x, rect.min.y)));
    let occupied = min_of(
        &mut centres
            .iter()
            .zip(nodes)
            .map(|(centre, rect)| *centre - rect.size * 0.5),
    );
    let shift = original - occupied;
    let result: Vec<Vec2> = centres.into_iter().map(|centre| centre + shift).collect();
    if result
        .iter()
        .any(|centre| !(centre.x.is_finite() && centre.y.is_finite()))
    {
        return Err("layout result is out of range".into());
    }
    Ok(result)
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

fn quantize(value: f32) -> i64 {
    (f64::from(value) * f64::from(QUANTUM)).round() as i64
}

/// Groups nodes into lines (rows for `Y`, columns for `X`) ordered along the
/// axis, each sorted along the other axis.
///
/// A node joins the current line when its centre is within half the extent of
/// the line's first node or of itself. Comparing against the seed, not a
/// growing band, keeps one tall node from chaining separate lines together.
fn cluster(nodes: &[Rect], axis: Axis) -> Vec<Vec<usize>> {
    let key = |index: usize| {
        let centre = nodes[index].center();
        let (primary, secondary) = match axis {
            Axis::Y => (centre.y, centre.x),
            Axis::X => (centre.x, centre.y),
        };
        (quantize(primary), quantize(secondary))
    };
    let extent = |index: usize| match axis {
        Axis::Y => nodes[index].size.y,
        Axis::X => nodes[index].size.x,
    };
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by_key(|&index| (key(index), index));
    let mut lines: Vec<Vec<usize>> = Vec::new();
    for index in order {
        let joins = lines.last().is_some_and(|line| {
            let seed = line[0];
            let distance = key(index).0 - key(seed).0;
            let reach = quantize(extent(seed).max(extent(index)) / 2.0);
            distance <= reach
        });
        if joins {
            lines.last_mut().unwrap().push(index);
        } else {
            lines.push(vec![index]);
        }
    }
    for line in &mut lines {
        line.sort_by_key(|&index| {
            let (primary, secondary) = key(index);
            ((secondary, primary), index)
        });
    }
    lines
}

/// The column count whose uniform grid is closest to square overall; ties
/// prefer fewer empty cells, then fewer columns.
fn auto_columns(count: usize, cell: Vec2, spacing: f32) -> usize {
    (1..=count)
        .min_by_key(|&columns| {
            let rows = count.div_ceil(columns);
            let width =
                columns as f64 * f64::from(cell.x) + (columns - 1) as f64 * f64::from(spacing);
            let height = rows as f64 * f64::from(cell.y) + (rows - 1) as f64 * f64::from(spacing);
            let ratio = (width.max(1e-3) / height.max(1e-3)).ln().abs();
            (
                (ratio * 1e6).round() as i64,
                columns * rows - count,
                columns,
            )
        })
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(Vec2::new(x, y), Vec2::new(w, h))
    }

    fn placed(nodes: &[Rect], centres: &[Vec2]) -> Vec<Rect> {
        nodes
            .iter()
            .zip(centres)
            .map(|(rect, centre)| {
                Rect::from_min_size(
                    Vec2::new(centre.x - rect.size.x / 2.0, centre.y - rect.size.y / 2.0),
                    rect.size,
                )
            })
            .collect()
    }

    fn assert_idempotent(order: MatrixOrder, nodes: &[Rect]) -> Vec<Rect> {
        let first = placed(nodes, &layout_matrix(order, nodes, 40.0).unwrap());
        let second = placed(&first, &layout_matrix(order, &first, 40.0).unwrap());
        assert_eq!(first, second, "{order:?} must be idempotent");
        first
    }

    #[test]
    fn rows_first_keeps_row_membership_and_sizes_rows_and_columns() {
        // Two rough rows, scattered horizontally; heterogeneous sizes.
        let nodes = [
            rect(300.0, 5.0, 20.0, 10.0),
            rect(0.0, 0.0, 50.0, 30.0),
            rect(150.0, 95.0, 10.0, 60.0),
            rect(10.0, 100.0, 30.0, 20.0),
            rect(400.0, 105.0, 20.0, 20.0),
        ];
        let result = assert_idempotent(MatrixOrder::RowsFirst, &nodes);
        // Row 0 height 30, row 1 starts at 30 + 40; columns: 50, 20 (max of 20/10), 20.
        let centres: Vec<_> = result.iter().map(|rect| rect.center()).collect();
        assert_eq!(centres[1], Vec2::new(25.0, 15.0));
        assert_eq!(centres[0], Vec2::new(50.0 + 40.0 + 10.0, 15.0));
        assert_eq!(centres[3], Vec2::new(25.0, 70.0 + 30.0));
        assert_eq!(centres[2], Vec2::new(100.0, 100.0));
        assert_eq!(
            centres[4],
            Vec2::new(50.0 + 40.0 + 20.0 + 40.0 + 10.0, 100.0)
        );
    }

    #[test]
    fn columns_first_is_the_transpose_of_rows_first() {
        let nodes = [
            rect(0.0, 300.0, 10.0, 20.0),
            rect(0.0, 0.0, 30.0, 50.0),
            rect(110.0, 150.0, 60.0, 10.0),
            rect(100.0, 10.0, 20.0, 30.0),
        ];
        let transposed: Vec<_> = nodes
            .iter()
            .map(|r| rect(r.min.y, r.min.x, r.size.y, r.size.x))
            .collect();
        let columns = layout_matrix(MatrixOrder::ColumnsFirst, &nodes, 40.0).unwrap();
        let rows = layout_matrix(MatrixOrder::RowsFirst, &transposed, 40.0).unwrap();
        for (column, row) in columns.iter().zip(&rows) {
            assert_eq!((column.x, column.y), (row.y, row.x));
        }
        assert_idempotent(MatrixOrder::ColumnsFirst, &nodes);
    }

    #[test]
    fn a_tall_item_does_not_chain_separate_rows() {
        let nodes = [
            rect(0.0, 0.0, 10.0, 400.0),
            rect(50.0, 150.0, 10.0, 10.0),
            rect(100.0, 250.0, 10.0, 10.0),
            rect(150.0, 300.0, 10.0, 10.0),
        ];
        let centres = layout_matrix(MatrixOrder::RowsFirst, &nodes, 40.0).unwrap();
        // The tall item joins the first row (seed centre 155), but its height
        // does not extend that row to the small items at 255 and 305.
        let rows: std::collections::BTreeSet<_> = centres.iter().map(|c| quantize(c.y)).collect();
        assert_eq!(rows.len(), 3, "{centres:?}");
        assert_eq!(centres[0].y, centres[1].y);
    }

    #[test]
    fn moving_an_item_reassigns_it_to_another_row_and_position() {
        let grid = assert_idempotent(
            MatrixOrder::RowsFirst,
            &[
                rect(0.0, 0.0, 20.0, 20.0),
                rect(60.0, 0.0, 20.0, 20.0),
                rect(120.0, 0.0, 20.0, 20.0),
                rect(0.0, 60.0, 20.0, 20.0),
            ],
        );
        // Drag item 2 into row 1, left of item 3.
        let mut moved = grid.clone();
        moved[2] = rect(-30.0, 62.0, 20.0, 20.0);
        let result = placed(
            &moved,
            &layout_matrix(MatrixOrder::RowsFirst, &moved, 40.0).unwrap(),
        );
        assert_eq!(result[2].center().y, result[3].center().y);
        assert!(result[2].center().x < result[3].center().x);
        assert_eq!(result[0].center().y, result[1].center().y);
    }

    #[test]
    fn auto_uses_uniform_cells_and_a_nearly_square_grid() {
        let nodes: Vec<_> = (0..5)
            .map(|index| rect(index as f32 * 200.0, 0.0, 10.0 + index as f32 * 10.0, 20.0))
            .collect();
        let result = assert_idempotent(MatrixOrder::Auto, &nodes);
        // Cell 50 x 20: 2 columns (140 x 140 with 3 rows) is closest to square.
        let rows: std::collections::BTreeSet<_> =
            result.iter().map(|r| quantize(r.center().y)).collect();
        let columns: std::collections::BTreeSet<_> =
            result.iter().map(|r| quantize(r.center().x)).collect();
        assert_eq!((rows.len(), columns.len()), (3, 2));
        // Reading order: the left-most item comes first.
        assert_eq!(result[0].center(), Vec2::new(25.0, 10.0));
        assert_eq!(result[1].center(), Vec2::new(115.0, 10.0));
        assert_eq!(result[4].center(), Vec2::new(25.0, 130.0));
    }

    #[test]
    fn auto_anchors_the_occupied_bounds_and_is_idempotent_with_mixed_sizes() {
        let nodes = [
            rect(0.0, 0.0, 10.0, 10.0),
            rect(200.0, 0.0, 100.0, 10.0),
            rect(0.0, 200.0, 10.0, 100.0),
            rect(200.0, 200.0, 100.0, 100.0),
        ];
        let result = assert_idempotent(MatrixOrder::Auto, &nodes);
        let union = result.iter().copied().reduce(|a, b| a.union(&b)).unwrap();
        assert_eq!(union.min, Vec2::new(0.0, 0.0));
    }

    #[test]
    fn near_equal_centres_and_identical_items_order_by_input() {
        let nodes = [
            rect(0.0, 0.0, 10.0, 10.0),
            rect(0.0, 0.000_1, 10.0, 10.0),
            rect(0.0, 0.0, 10.0, 10.0),
        ];
        let centres = layout_matrix(MatrixOrder::RowsFirst, &nodes, 0.0).unwrap();
        assert!(centres[0].x < centres[1].x && centres[1].x < centres[2].x);
    }

    #[test]
    fn rejects_invalid_input_and_accepts_empty_or_single() {
        assert!(
            layout_matrix(MatrixOrder::Auto, &[], 40.0)
                .unwrap()
                .is_empty()
        );
        let one = [rect(5.0, 5.0, 10.0, 10.0)];
        assert_eq!(
            layout_matrix(MatrixOrder::Auto, &one, 40.0).unwrap(),
            vec![Vec2::new(10.0, 10.0)]
        );
        assert!(layout_matrix(MatrixOrder::Auto, &one, f32::NAN).is_err());
        assert!(layout_matrix(MatrixOrder::Auto, &one, -1.0).is_err());
        assert!(
            layout_matrix(
                MatrixOrder::Auto,
                &[rect(f32::INFINITY, 0.0, 1.0, 1.0)],
                1.0
            )
            .is_err()
        );
        assert!(layout_matrix(MatrixOrder::Auto, &[rect(0.0, 0.0, -1.0, 1.0)], 1.0).is_err());
        let many = vec![rect(0.0, 0.0, 1.0, 1.0); MAX_LAYOUT_NODES + 1];
        assert!(layout_matrix(MatrixOrder::RowsFirst, &many, 1.0).is_err());
    }
}
