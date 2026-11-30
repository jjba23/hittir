// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's small geometry decisions, ported from
//! `util/launchergeometry.c`.
//!
//! They live here rather than in the widgets so they can be tested without a
//! display: the scroll value that brings a selected row into view, whether a
//! click landed outside the card, where the card hangs on the output, and the
//! bounds of the window, icon and font zoom.

/// The scroll value that brings a selected row into view.
///
/// The scroll position follows the selected row, not just the selection: an
/// arrow key at the bottom of the view must bring the next row into view.
pub fn scroll_value(
    current: f64,
    page: f64,
    lower: f64,
    upper: f64,
    row_top: f64,
    row_bottom: f64,
) -> f64 {
    let maximum = lower.max(upper - page);
    let mut value = current;

    if row_top < value {
        value = row_top;
    } else if row_bottom > value + page {
        value = row_bottom - page;
    }

    value.clamp(lower, maximum)
}

/// Whether a click landed outside the card (and should close the overlay).
pub fn point_outside(x: f64, y: f64, left: f64, top: f64, right: f64, bottom: f64) -> bool {
    x < left || x >= right || y < top || y >= bottom
}

/// The card can be dragged bigger than a laptop screen if nothing stops it, and
/// a 2px icon or 20% text is not a usable launcher.  These are the same bounds
/// the settings window's spin buttons use.
pub fn clamp_width(width: i32) -> i32 {
    width.clamp(360, 1600)
}

pub fn clamp_height(height: i32) -> i32 {
    height.clamp(300, 1200)
}

pub fn clamp_icon_size(size: i32) -> i32 {
    size.clamp(16, 64)
}

pub fn clamp_font_scale(percent: i32) -> i32 {
    percent.clamp(75, 200)
}

/// A typed query asks for a short ranked list; an empty one browses.  Neither
/// number can be zero, and a launcher that ranks ten thousand rows per keystroke
/// is not a launcher.
pub fn clamp_result_limit(limit: i32) -> i32 {
    limit.clamp(1, 500)
}

pub fn clamp_app_limit(limit: i32) -> i32 {
    limit.clamp(1, 5000)
}

/// Where on the output the card sits.
///
/// The anchor belongs with the placement arithmetic below, and keeping it here
/// lets `style` depend on `launcher` for the clamps without `launcher` depending
/// on the palette in return.  `style` re-exports it, because a settings file
/// reads it through `LauncherStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardAnchor {
    /// Hung below the output's top edge by `LauncherStyle::margin`.  The
    /// compositor may keep it clear of a reserved top panel instead.
    #[default]
    Top,
    /// Centred on the output, whatever the margin says.
    Center,
    /// Raised above the output's bottom edge by `LauncherStyle::margin`.
    Bottom,
}

impl CardAnchor {
    /// The anchor a settings file names.  `centre` is accepted beside
    /// `center`, because both spellings are in use and neither is wrong.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "top" => Some(Self::Top),
            "center" | "centre" => Some(Self::Center),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Center => "center",
            Self::Bottom => "bottom",
        }
    }
}

/// Where the launcher's layer surface goes, in output-relative logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfacePlacement {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Where the launcher's card goes, in output-relative logical pixels.
///
/// The surface *is* the card: a layer surface that covers the whole output
/// makes the compositor blur the whole output, because niri applies a layer
/// rule's `background-effect { blur true }` to the surface's own geometry.  A
/// surface with shadow room around the card has the same problem one size
/// smaller -- the blur covers the card plus a transparent margin, which reads
/// as a halo of blurred desktop around it.  The card is therefore centred
/// horizontally and placed by [`CardAnchor`], with nothing around it: `top`
/// hangs it `margin` below the output's top edge, `bottom` raises it `margin`
/// above the bottom edge, and `center` ignores the margin.  These are the
/// requested positions: a compositor that reserves panel space can move the
/// card to keep it inside the usable area.
pub fn surface_placement(
    output_width: i32,
    output_height: i32,
    card_width: i32,
    card_height: i32,
    anchor: CardAnchor,
    margin: i32,
) -> SurfacePlacement {
    let output_width = output_width.max(1);
    let output_height = output_height.max(1);
    let width = card_width.max(1).min(output_width);
    let height = card_height.max(1).min(output_height);
    let left = ((output_width - width) / 2).max(0);
    let margin = margin.max(0);
    let top = match anchor {
        CardAnchor::Top => margin,
        CardAnchor::Center => (output_height - height) / 2,
        CardAnchor::Bottom => output_height - height - margin,
    };
    let top = top.clamp(0, (output_height - height).max(0));

    SurfacePlacement {
        left,
        top,
        width,
        height,
    }
}

impl SurfacePlacement {
    /// The gap below the surface on an output of this height.
    ///
    /// The panel hangs every card from the bottom edge.  A top margin is
    /// measured below any reserved top panel by the compositor; a bottom margin
    /// is measured above the bottom edge.  Using this gap there asks for the
    /// position this arithmetic describes, but the compositor may reserve space
    /// at either edge and clamp the surface to its usable area.
    pub fn bottom_margin(self, output_height: i32) -> i32 {
        (output_height - self.top - self.height).max(0)
    }
}
