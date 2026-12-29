//! Sanderling: the part of `subgrid` that the grid around it takes care of.
//! <https://drafts.csswg.org/css-grid-2/#subgrids>
//!
//! A subgrid has no tracks of its own in a subgridded axis. It uses those of the grid around it,
//! and in return the items inside the subgrid help to size them. Taffy knows nothing of the items
//! of its items, so [`LayoutGridContainer`] is asked for them.
use super::track_sizing::determine_if_item_crosses_flexible_or_intrinsic_tracks;
use super::types::{GridItem, GridTrack, OriginZeroLine};
use crate::geometry::{AbstractAxis, Line, Size};
use crate::style::{AlignItems, Dimension, Style};
use crate::sys::DefaultCheapStr;
use crate::tree::{LayoutGridContainer, LayoutPartialTreeExt, NodeId};
use crate::util::sys::{Vec, f32_max, f32_min};

/// Where a subgrid is in the grid around it. Lines count from zero, at the start of the explicit
/// grid, and are negative before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubgridArea {
    /// The columns that the subgrid spans
    pub columns: Line<i16>,
    /// The rows that the subgrid spans
    pub rows: Line<i16>,
}

/// An item inside of a subgrid, which helps to size the tracks of the grid around the subgrid.
#[derive(Clone, Debug)]
pub struct SubgridItem {
    /// The item, or `None` for an empty one, which only has margins
    pub node: Option<NodeId>,
    /// The lines between which it is, counted from the first line of the subgrid
    pub lines: Line<u16>,
    /// What to add to its size: the edges of the subgrids around it, if it touches them, and the
    /// difference between their gaps and those of the grid
    pub extra_margin: f32,
    /// The size of its area in the other axis, if it is known
    pub other_size: Option<f32>,
    /// `align-items` of the subgrid that it is in
    pub align_items: AlignItems,
    /// `justify-items` of the subgrid that it is in
    pub justify_items: AlignItems,
}

/// Tell each subgrid where it is.
pub(super) fn place_subgrids<Tree: LayoutGridContainer>(
    tree: &mut Tree,
    items: &[GridItem],
    column_names: &super::GridLineNames<Tree::CustomIdent>,
    row_names: &super::GridLineNames<Tree::CustomIdent>,
) {
    for item in items.iter().filter(|item| item.is_subgrid()) {
        let area = SubgridArea { columns: item.column.map(|line| line.0), rows: item.row.map(|line| line.0) };
        tree.place_subgrid(item.node, area, column_names, row_names);
    }
}

/// The items inside of all subgrids that size the tracks in this axis.
pub(super) fn collect_subgrid_items<Tree: LayoutGridContainer>(
    tree: &mut Tree,
    items: &[GridItem],
    axis: AbstractAxis,
    columns: &[GridTrack],
    rows: &[GridTrack],
    inner_node_size: Size<Option<f32>>,
) -> Vec<GridItem> {
    let (tracks, other_tracks) = match axis {
        AbstractAxis::Inline => (columns, rows),
        AbstractAxis::Block => (rows, columns),
    };
    let mut result = Vec::new();
    for subgrid in items.iter().filter(|item| item.subgridded.get(axis)) {
        // Tracks of a fixed size do not depend on what is in them.
        let range = subgrid.track_range_excluding_lines(axis);
        if !tracks[range.clone()].iter().any(|track| track.is_flexible() || track.has_intrinsic_sizing_function()) {
            continue;
        }
        let gap = (range.len() > 1)
            .then(|| &tracks[range.start + 1])
            .and_then(|gutter| {
                gutter
                    .min_track_sizing_function
                    .definite_value(inner_node_size.get(axis), |val, basis| tree.calc(val, basis))
            })
            .unwrap_or(0.0);
        // The width of the rows is only known once the columns have their places.
        let other_size = (axis == AbstractAxis::Block)
            .then(|| area_size(subgrid, axis.other(), other_tracks));

        let subgrid_items = tree.subgrid_items(subgrid.node, axis, gap, other_size);
        for item in subgrid_items {
            let mut grid_item = match item.node {
                Some(node) => GridItem::new_with_style_and_order(
                    node,
                    tree.get_grid_child_style(node),
                    item.align_items,
                    item.justify_items,
                    0,
                ),
                None => {
                    let style: Style<DefaultCheapStr> = Style {
                        size: Size { width: Dimension::length(0.0), height: Dimension::length(0.0) },
                        ..Style::DEFAULT
                    };
                    GridItem::new_with_style_and_order(subgrid.node, &style, item.align_items, item.justify_items, 0)
                }
            };
            grid_item.subgridded = Size { width: false, height: false };
            grid_item.row = subgrid.row;
            grid_item.column = subgrid.column;
            grid_item.row_indexes = subgrid.row_indexes;
            grid_item.column_indexes = subgrid.column_indexes;

            let start = subgrid.placement(axis).start.0;
            let start_index = subgrid.placement_indexes(axis).start;
            let placement = item.lines.map(|line| OriginZeroLine(start + line as i16));
            let indexes = item.lines.map(|line| start_index + 2 * line);
            match axis {
                AbstractAxis::Inline => {
                    grid_item.column = placement;
                    grid_item.column_indexes = indexes;
                    grid_item.extra_margin.width = item.extra_margin;
                }
                AbstractAxis::Block => {
                    grid_item.row = placement;
                    grid_item.row_indexes = indexes;
                    grid_item.extra_margin.height = item.extra_margin;
                }
            }
            grid_item.other_size = Some(item.other_size);
            result.push(grid_item);
        }
    }
    determine_if_item_crosses_flexible_or_intrinsic_tracks(&mut result, columns, rows);
    result
}

/// Size the tracks of one axis with the items inside of subgrids in place of the subgrids.
pub(super) fn with_subgrid_items(
    items: &mut Vec<GridItem>,
    subgrid_items: &mut Vec<GridItem>,
    axis: AbstractAxis,
    size_tracks: impl FnOnce(&mut Vec<GridItem>),
) {
    if !items.iter().any(|item| item.subgridded.get(axis)) {
        return size_tracks(items);
    }
    let (mut all, subgrids): (Vec<_>, Vec<_>) =
        core::mem::take(items).into_iter().partition(|item| !item.subgridded.get(axis));
    let own_count = all.len();
    all.append(subgrid_items);
    size_tracks(&mut all);
    *subgrid_items = all.split_off(own_count);
    all.extend(subgrids);
    all.sort_by_key(|item| item.source_order);
    *items = all;
}

/// Give each subgrid the tracks of this axis, which have their places by now.
pub(super) fn set_subgrid_tracks<Tree: LayoutGridContainer>(
    tree: &mut Tree,
    items: &[GridItem],
    axis: AbstractAxis,
    tracks: &[GridTrack],
    columns: &[GridTrack],
    axis_is_reversed: bool,
) {
    for subgrid in items.iter().filter(|item| item.subgridded.get(axis)) {
        let lines = line_positions(subgrid, axis, tracks, axis_is_reversed);
        let area_width = area_size(subgrid, AbstractAxis::Inline, columns);
        tree.set_subgrid_tracks(subgrid.node, axis, &lines, area_width);
    }
}

/// The size of the item's area in this axis, once the tracks have their places.
fn area_size(item: &GridItem, axis: AbstractAxis, tracks: &[GridTrack]) -> f32 {
    let lines = line_positions(item, axis, tracks, false);
    let start = lines.iter().map(|line| line.start).fold(f32::INFINITY, f32_min);
    let end = lines.iter().map(|line| line.end).fold(f32::NEG_INFINITY, f32_max);
    f32_max(end - start, 0.0)
}

/// The start and end of each track that the item spans, in the direction of the axis.
fn line_positions(
    item: &GridItem,
    axis: AbstractAxis,
    tracks: &[GridTrack],
    axis_is_reversed: bool,
) -> Vec<Line<f32>> {
    tracks[item.track_range_excluding_lines(axis)]
        .iter()
        .step_by(2)
        .map(|track| {
            let (start, end) = (track.offset, track.offset + track.base_size);
            if axis_is_reversed { Line { start: -end, end: -start } } else { Line { start, end } }
        })
        .collect()
}
