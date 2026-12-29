/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::ops::Deref;
use std::sync::Arc;

use style::properties::ComputedValues;
use style::values::CustomIdent;
use style::values::computed::{BorderSideWidth, GridTemplateAreas, LengthPercentage};
use style::values::generics::grid::{TrackListValue, TrackRepeat, TrackSize};
use style::values::specified::BorderStyle;
use style::values::specified::position::NamedArea;
use style::{Atom, OwnedSlice};
use taffy::style_helpers::{TaffyAuto, TaffyZero};

use super::{as_clamped_i16, convert, stylo};
use crate::fragment_tree::FragmentFlags;
use crate::style_ext::ComputedValuesExt;
use crate::taffy::subgrid::{InheritedAxis, InheritedTracks};

/// A wrapper struct for anything that Deref's to a [`ComputedValues`], which
/// implements Taffy's layout traits and can used with Taffy's layout algorithms.
pub struct TaffyStyloStyle<T: Deref<Target = ComputedValues>> {
    pub style: T,
    pub fragment_flags: FragmentFlags,
    /// Sanderling: the axes in which this is a subgrid of the grid around it.
    pub subgridded_axes: taffy::Size<bool>,
    /// Sanderling: for a grid that is being laid out, what it gets from the grid around it.
    pub inherited_tracks: Option<Arc<InheritedTracks>>,
    /// Sanderling: for an item, its place if that does not follow from its style alone.
    pub place: taffy::Size<Option<taffy::Line<i16>>>,
}

impl<T: Deref<Target = ComputedValues>> TaffyStyloStyle<T> {
    pub fn new(style: T, fragment_flags: FragmentFlags) -> Self {
        Self {
            style,
            fragment_flags,
            subgridded_axes: taffy::Size {
                width: false,
                height: false,
            },
            inherited_tracks: None,
            place: taffy::Size {
                width: None,
                height: None,
            },
        }
    }

    #[inline]
    fn inherited(&self) -> Option<&InheritedTracks> {
        self.inherited_tracks.as_deref()
    }

    #[inline]
    fn is_subgrid(&self) -> bool {
        self.subgridded_axes.width || self.subgridded_axes.height
    }

    /// A subgrid is always stretched: sizes that its style names in a subgridded axis do not count.
    #[inline]
    fn unless_subgridded<U>(&self, size: taffy::Size<U>, otherwise: fn() -> U) -> taffy::Size<U> {
        taffy::Size {
            width: if self.subgridded_axes.width {
                otherwise()
            } else {
                size.width
            },
            height: if self.subgridded_axes.height {
                otherwise()
            } else {
                size.height
            },
        }
    }
}

impl<T: Deref<Target = ComputedValues>> taffy::CoreStyle for TaffyStyloStyle<T> {
    type CustomIdent = Atom;

    #[inline]
    fn box_generation_mode(&self) -> taffy::BoxGenerationMode {
        convert::box_generation_mode(self.style.get_box().display)
    }

    #[inline]
    fn direction(&self) -> taffy::Direction {
        convert::direction(self.style.slow_clone_direction())
    }

    #[inline]
    fn is_block(&self) -> bool {
        convert::is_block(self.style.get_box().display)
    }

    #[inline]
    fn is_compressible_replaced(&self) -> bool {
        self.fragment_flags.is_compressible_replaced()
    }

    #[inline]
    fn is_replaced(&self) -> bool {
        self.fragment_flags.contains(FragmentFlags::IS_REPLACED)
    }

    #[inline]
    fn box_sizing(&self) -> taffy::BoxSizing {
        convert::box_sizing(self.style.get_position().box_sizing)
    }

    #[inline]
    fn overflow(&self) -> taffy::Point<taffy::Overflow> {
        let box_styles = self.style.get_box();
        taffy::Point {
            x: convert::overflow(box_styles.overflow_x),
            y: convert::overflow(box_styles.overflow_y),
        }
    }

    #[inline]
    fn scrollbar_width(&self) -> f32 {
        0.0
    }

    #[inline]
    fn position(&self) -> taffy::Position {
        convert::position(self.style.get_box().position)
    }

    #[inline]
    fn is_containing_block(&self) -> taffy::ContainingBlockClaims {
        let fixed = self
            .style
            .establishes_containing_block_for_all_descendants(self.fragment_flags);
        let absolute = fixed ||
            self.style
                .establishes_containing_block_for_absolute_descendants(self.fragment_flags);
        taffy::ContainingBlockClaims { absolute, fixed }
    }

    #[inline]
    fn inset(&self) -> taffy::Rect<taffy::LengthPercentageAuto> {
        let position_styles = self.style.get_position();
        taffy::Rect {
            left: convert::inset(&position_styles.left),
            right: convert::inset(&position_styles.right),
            top: convert::inset(&position_styles.top),
            bottom: convert::inset(&position_styles.bottom),
        }
    }

    #[inline]
    fn size(&self) -> taffy::Size<taffy::Dimension> {
        let position_styles = self.style.get_position();
        let size = taffy::Size {
            width: convert::dimension(&position_styles.width),
            height: convert::dimension(&position_styles.height),
        };
        self.unless_subgridded(size, || taffy::Dimension::AUTO)
    }

    #[inline]
    fn min_size(&self) -> taffy::Size<taffy::LengthPercentageAuto> {
        let position_styles = self.style.get_position();
        let size = taffy::Size {
            width: convert::min_size(&position_styles.min_width),
            height: convert::min_size(&position_styles.min_height),
        };
        self.unless_subgridded(size, || taffy::LengthPercentageAuto::AUTO)
    }

    #[inline]
    fn max_size(&self) -> taffy::Size<taffy::LengthPercentageAuto> {
        let position_styles = self.style.get_position();
        let size = taffy::Size {
            width: convert::max_size(&position_styles.max_width),
            height: convert::max_size(&position_styles.max_height),
        };
        self.unless_subgridded(size, || taffy::LengthPercentageAuto::AUTO)
    }

    #[inline]
    fn aspect_ratio(&self) -> Option<f32> {
        if self.is_subgrid() {
            return None;
        }
        convert::aspect_ratio(self.style.get_position().aspect_ratio)
    }

    #[inline]
    fn margin(&self) -> taffy::Rect<taffy::LengthPercentageAuto> {
        let margin_styles = self.style.get_margin();
        let mut margin = taffy::Rect {
            left: convert::margin(&margin_styles.margin_left),
            right: convert::margin(&margin_styles.margin_right),
            top: convert::margin(&margin_styles.margin_top),
            bottom: convert::margin(&margin_styles.margin_bottom),
        };
        let no_auto = |margin: &mut taffy::LengthPercentageAuto| {
            if margin.is_auto() {
                *margin = taffy::LengthPercentageAuto::length(0.0);
            }
        };
        if self.subgridded_axes.width {
            no_auto(&mut margin.left);
            no_auto(&mut margin.right);
        }
        if self.subgridded_axes.height {
            no_auto(&mut margin.top);
            no_auto(&mut margin.bottom);
        }
        margin
    }

    #[inline]
    fn padding(&self) -> taffy::Rect<taffy::LengthPercentage> {
        let padding_styles = self.style.get_padding();
        taffy::Rect {
            left: convert::length_percentage(&padding_styles.padding_left.0),
            right: convert::length_percentage(&padding_styles.padding_right.0),
            top: convert::length_percentage(&padding_styles.padding_top.0),
            bottom: convert::length_percentage(&padding_styles.padding_bottom.0),
        }
    }

    #[inline]
    fn border(&self) -> taffy::Rect<taffy::LengthPercentage> {
        let border = self.style.get_border();
        let resolve = |width: &BorderSideWidth, style: BorderStyle| {
            taffy::LengthPercentage::length(if style.none_or_hidden() {
                0.0
            } else {
                width.0.to_f32_px()
            })
        };
        taffy::Rect {
            left: resolve(&border.border_left_width, border.border_left_style),
            right: resolve(&border.border_right_width, border.border_right_style),
            top: resolve(&border.border_top_width, border.border_top_style),
            bottom: resolve(&border.border_bottom_width, border.border_bottom_style),
        }
    }
}

type SliceMapIter<'a, Input, Output> =
    core::iter::Map<core::slice::Iter<'a, Input>, for<'c> fn(&'c Input) -> Output>;
type SliceMapRefIter<'a, Input, Output> =
    core::iter::Map<core::slice::Iter<'a, Input>, for<'c> fn(&'c Input) -> &'c Output>;

// Line name iterator type aliases
type LineNameSetIter<'a> = SliceMapRefIter<'a, CustomIdent, Atom>;
type LineNameIter<'a> = core::iter::Map<
    core::slice::Iter<'a, OwnedSlice<CustomIdent>>,
    fn(&OwnedSlice<CustomIdent>) -> LineNameSetIter<'_>,
>;

#[derive(Clone)]
pub struct StyloLineNameIter<'a>(LineNameIter<'a>);
impl<'a> StyloLineNameIter<'a> {
    fn new(names: &'a OwnedSlice<OwnedSlice<CustomIdent>>) -> Self {
        Self(names.iter().map(|names| names.iter().map(|ident| &ident.0)))
    }
}
impl<'a> Iterator for StyloLineNameIter<'a> {
    type Item = core::iter::Map<core::slice::Iter<'a, CustomIdent>, fn(&CustomIdent) -> &Atom>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}
impl ExactSizeIterator for StyloLineNameIter<'_> {}
impl<'a> taffy::TemplateLineNames<'a, Atom> for StyloLineNameIter<'a> {
    type LineNameSet<'b>
        = SliceMapRefIter<'b, CustomIdent, Atom>
    where
        Self: 'b;
}

pub struct RepetitionWrapper<'a>(&'a TrackRepeat<LengthPercentage, i32>);

impl taffy::GenericRepetition for RepetitionWrapper<'_> {
    type CustomIdent = Atom;

    type RepetitionTrackList<'a>
        = SliceMapIter<'a, stylo::TrackSize<LengthPercentage>, taffy::TrackSizingFunction>
    where
        Self: 'a;

    type TemplateLineNames<'a>
        = StyloLineNameIter<'a>
    where
        Self: 'a;

    fn count(&self) -> taffy::RepetitionCount {
        convert::track_repeat(self.0.count)
    }

    fn tracks(&self) -> Self::RepetitionTrackList<'_> {
        self.0.track_sizes.iter().map(convert::track_size)
    }

    fn lines_names(&self) -> Self::TemplateLineNames<'_> {
        StyloLineNameIter::new(&self.0.line_names)
    }
}

/// The tracks of a grid, or those that a subgrid gets from the grid around it.
#[derive(Clone)]
pub enum TemplateTracks<'a> {
    Own(core::slice::Iter<'a, TrackListValue<LengthPercentage, i32>>),
    Inherited(&'a InheritedAxis, core::ops::Range<usize>),
}

impl<'a> Iterator for TemplateTracks<'a> {
    type Item = taffy::GenericGridTemplateComponent<Atom, RepetitionWrapper<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        Some(match self {
            Self::Own(tracks) => match tracks.next()? {
                stylo::TrackListValue::TrackSize(size) => {
                    taffy::GenericGridTemplateComponent::Single(convert::track_size(size))
                },
                stylo::TrackListValue::TrackRepeat(repeat) => {
                    taffy::GenericGridTemplateComponent::Repeat(RepetitionWrapper(repeat))
                },
            },
            Self::Inherited(axis, indices) => {
                taffy::GenericGridTemplateComponent::Single(axis.track(indices.next()?))
            },
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Own(tracks) => tracks.size_hint(),
            Self::Inherited(_, indices) => indices.size_hint(),
        }
    }
}

impl ExactSizeIterator for TemplateTracks<'_> {}

impl<T: Deref<Target = ComputedValues>> taffy::GridContainerStyle for TaffyStyloStyle<T> {
    type Repetition<'a>
        = RepetitionWrapper<'a>
    where
        Self: 'a;

    type TemplateTrackList<'a>
        = TemplateTracks<'a>
    where
        Self: 'a;

    type AutoTrackList<'a>
        = SliceMapIter<'a, TrackSize<LengthPercentage>, taffy::TrackSizingFunction>
    where
        Self: 'a;

    type TemplateLineNames<'a>
        = StyloLineNameIter<'a>
    where
        Self: 'a;
    type GridTemplateAreas<'a>
        = SliceMapIter<'a, NamedArea, taffy::GridTemplateArea<Atom>>
    where
        Self: 'a;

    #[inline]
    fn grid_template_rows(&self) -> Option<Self::TemplateTrackList<'_>> {
        if let Some(inherited) = self.inherited() && let Some(axis) = &inherited.rows {
            return Some(TemplateTracks::Inherited(axis, 0..axis.track_count()));
        }
        match &self.style.get_position().grid_template_rows {
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(TemplateTracks::Own(list.values.iter()))
            },
            // A subgrid that is not in a grid has no template.
            stylo::GenericGridTemplateComponent::None |
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
        }
    }

    #[inline]
    fn grid_template_columns(&self) -> Option<Self::TemplateTrackList<'_>> {
        if let Some(inherited) = self.inherited() && let Some(axis) = &inherited.columns {
            return Some(TemplateTracks::Inherited(axis, 0..axis.track_count()));
        }
        match &self.style.get_position().grid_template_columns {
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(TemplateTracks::Own(list.values.iter()))
            },
            // A subgrid that is not in a grid has no template.
            stylo::GenericGridTemplateComponent::None |
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
        }
    }

    #[inline]
    fn grid_auto_rows(&self) -> Self::AutoTrackList<'_> {
        self.style
            .get_position()
            .grid_auto_rows
            .0
            .iter()
            .map(convert::track_size)
    }

    #[inline]
    fn grid_auto_columns(&self) -> Self::AutoTrackList<'_> {
        self.style
            .get_position()
            .grid_auto_columns
            .0
            .iter()
            .map(convert::track_size)
    }

    fn grid_template_areas(&self) -> Option<Self::GridTemplateAreas<'_>> {
        match &self.style.get_position().grid_template_areas {
            GridTemplateAreas::Areas(areas) => {
                Some(areas.0.areas.iter().map(|area| taffy::GridTemplateArea {
                    name: area.name.clone(),
                    row_start: area.rows.start as u16,
                    row_end: area.rows.end as u16,
                    column_start: area.columns.start as u16,
                    column_end: area.columns.end as u16,
                }))
            },
            GridTemplateAreas::None => None,
        }
    }

    fn grid_template_area_row_count(&self) -> u16 {
        // A subgrid has no more tracks than those that it gets.
        if self.inherited().is_some_and(|inherited| inherited.rows.is_some()) {
            return 0;
        }
        match &self.style.get_position().grid_template_areas {
            GridTemplateAreas::Areas(areas) => as_clamped_i16(areas.0.strings.len() as i32) as u16,
            GridTemplateAreas::None => 0,
        }
    }

    fn grid_template_area_column_count(&self) -> u16 {
        // A subgrid has no more tracks than those that it gets.
        if self.inherited().is_some_and(|inherited| inherited.columns.is_some()) {
            return 0;
        }
        match &self.style.get_position().grid_template_areas {
            GridTemplateAreas::Areas(areas) => as_clamped_i16(areas.0.width as i32) as u16,
            GridTemplateAreas::None => 0,
        }
    }

    fn grid_template_column_names(&self) -> Option<Self::TemplateLineNames<'_>> {
        if let Some(inherited) = self.inherited() && let Some(axis) = &inherited.columns {
            return Some(StyloLineNameIter::new(&axis.names));
        }
        match &self.style.get_position().grid_template_columns {
            stylo::GenericGridTemplateComponent::None => None,
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(StyloLineNameIter::new(&list.line_names))
            },
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
        }
    }

    fn grid_template_row_names(&self) -> Option<Self::TemplateLineNames<'_>> {
        if let Some(inherited) = self.inherited() && let Some(axis) = &inherited.rows {
            return Some(StyloLineNameIter::new(&axis.names));
        }
        match &self.style.get_position().grid_template_rows {
            stylo::GenericGridTemplateComponent::None => None,
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(StyloLineNameIter::new(&list.line_names))
            },
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
        }
    }

    #[inline]
    fn grid_auto_flow(&self) -> taffy::GridAutoFlow {
        convert::grid_auto_flow(self.style.get_position().grid_auto_flow)
    }

    #[inline]
    fn gap(&self) -> taffy::Size<taffy::LengthPercentage> {
        let position_styles = self.style.get_position();
        let own = taffy::Size {
            width: convert::gap(&position_styles.column_gap),
            height: convert::gap(&position_styles.row_gap),
        };
        let Some(inherited) = self.inherited() else {
            return own;
        };
        let gap = |axis: &Option<InheritedAxis>, own| match axis.as_ref().map(|axis| &axis.sizes) {
            Some(Some(sizes)) => taffy::LengthPercentage::length(sizes.gap.to_f32_px()),
            Some(None) => taffy::LengthPercentage::ZERO,
            None => own,
        };
        taffy::Size {
            width: gap(&inherited.columns, own.width),
            height: gap(&inherited.rows, own.height),
        }
    }

    #[inline]
    fn align_content(&self) -> taffy::AlignContent {
        if self.subgridded_axes.height {
            return taffy::AlignContent::START;
        }
        convert::content_alignment(self.style.get_position().align_content)
    }

    #[inline]
    fn justify_content(&self) -> taffy::JustifyContent {
        if self.subgridded_axes.width {
            return taffy::JustifyContent::START;
        }
        convert::content_alignment(self.style.get_position().justify_content)
    }

    #[inline]
    fn align_items(&self) -> taffy::AlignItems {
        convert::items_alignment(self.style.get_position().align_items.0)
    }

    #[inline]
    fn justify_items(&self) -> taffy::AlignItems {
        convert::items_alignment(self.style.get_position().justify_items.computed.0.0)
    }
}

impl<T: Deref<Target = ComputedValues>> taffy::GridItemStyle for TaffyStyloStyle<T> {
    #[inline]
    fn grid_row(&self) -> taffy::Line<taffy::GridPlacement<Atom>> {
        if let Some(place) = self.place.height {
            return place.map(|line| taffy::GridPlacement::Line(line.into()));
        }
        let position_styles = self.style.get_position();
        taffy::Line {
            start: convert::grid_line(&position_styles.grid_row_start),
            end: convert::grid_line(&position_styles.grid_row_end),
        }
    }

    #[inline]
    fn grid_column(&self) -> taffy::Line<taffy::GridPlacement<Atom>> {
        if let Some(place) = self.place.width {
            return place.map(|line| taffy::GridPlacement::Line(line.into()));
        }
        let position_styles = self.style.get_position();
        taffy::Line {
            start: convert::grid_line(&position_styles.grid_column_start),
            end: convert::grid_line(&position_styles.grid_column_end),
        }
    }

    #[inline]
    fn subgridded_axes(&self) -> taffy::Size<bool> {
        self.subgridded_axes
    }

    #[inline]
    fn align_self(&self) -> Option<taffy::AlignSelf> {
        if self.subgridded_axes.height {
            return Some(taffy::AlignSelf::STRETCH);
        }
        convert::self_alignment(self.style.get_position().align_self.0)
    }

    #[inline]
    fn justify_self(&self) -> Option<taffy::AlignSelf> {
        if self.subgridded_axes.width {
            return Some(taffy::AlignSelf::STRETCH);
        }
        convert::self_alignment(self.style.get_position().justify_self.0)
    }
}
