//! The loading placeholders the design draws in `Board - Loaders & Empty
//! States` (`design/ym-app-design.md` §12.1, §12.3).

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnimationExt as _, App, ElementId, IntoElement, ParentElement, Pixels, RenderOnce, Styled,
    Window, div, px,
};
use gpui::{Animation, AnimationElement, bounce, ease_in_out};
use gpui_component::{h_flex, v_flex};

use crate::theme;
use crate::track_row::{COVER as TRACK_COVER, DURATION_SLOT, ROW_HEIGHT};

/// The bar widths §12.1 draws, title over subtitle, cycled down the list.
///
/// Four different pairs rather than one repeated pair: a column of identical
/// bars reads as a striped pattern, and what the block is standing in for is
/// text, whose lines are not all the same length.
const BAR_WIDTHS: [(f32, f32); 4] = [(180., 120.), (220., 90.), (150., 130.), (200., 100.)];

/// How many rows a first load stands in for.
///
/// Six, not the four the board's 300 px specimen card happens to fit and not
/// as many as the body is tall: the block says "a list is coming", and a
/// skeleton that filled the viewport would be claiming a length nobody knows
/// yet — the answer may be two rows.
pub const SKELETON_ROWS: usize = 6;

/// The title bar's height, and the subtitle bar's (§12.1).
const BAR_TITLE: Pixels = px(10.);
const BAR_SUB: Pixels = px(8.);
/// The bar that stands in for a duration (§12.1).
const BAR_DURATION: (Pixels, Pixels) = (px(26.), px(8.));

/// The pulse every skeleton runs, applied to a whole block at once.
///
/// One animation per block rather than one per bar, and for two reasons. A
/// block is what the user reads as "this is loading", so its bars must fade
/// together — two animations started a frame apart put neighbouring bars
/// visibly out of phase. And a skeleton list is one animated element instead of
/// nine.
///
/// A pulse and not a shimmer: a shimmer is a gradient translated behind a mask,
/// and GPUI has neither a mask nor a repeating gradient. The board's own
/// "Shimmer Hint" (`od460`) is in fact a spinner beside a label, which is
/// [`crate::LoadingLine`].
pub fn pulse<E>(id: impl Into<ElementId>, element: E) -> AnimationElement<E>
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(
        id,
        Animation::new(Duration::from_secs(2))
            .repeat()
            .with_easing(bounce(ease_in_out)),
        |this, delta| this.opacity(1. - delta * 0.4),
    )
}

/// One bar or box of a skeleton, filled `cover-placeholder`.
///
/// The same token the cover boxes of `TrackRow` and `ShelfCard` already draw
/// when they have no artwork: a skeleton is that box, plus the same box in the
/// shape of the text beside it, so one token covers both appearances with no
/// branch here.
///
/// Static on its own. The pulse belongs to the block it sits in — see
/// [`pulse`].
#[derive(IntoElement)]
pub struct Skeleton {
    width: Option<Pixels>,
    height: Pixels,
    radius: Pixels,
}

impl Skeleton {
    /// A fully rounded bar, which is what stands in for a line of text.
    pub fn bar(width: Pixels, height: Pixels) -> Self {
        Self {
            width: Some(width),
            height,
            radius: px(99.),
        }
    }

    /// A box at a given radius, which is what stands in for artwork.
    pub fn block(width: Pixels, height: Pixels, radius: Pixels) -> Self {
        Self {
            width: Some(width),
            height,
            radius,
        }
    }

    /// The same box, sized by its parent instead of by itself.
    pub fn filling(height: Pixels, radius: Pixels) -> Self {
        Self {
            width: None,
            height,
            radius,
        }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        div()
            .flex_none()
            .h(self.height)
            .rounded(self.radius)
            .bg(tokens.cover_placeholder)
            .map(|this| match self.width {
                Some(width) => this.w(width),
                None => this.w_full(),
            })
    }
}

/// The rows a track list draws while it is being fetched (§12.1).
///
/// Laid out in [`crate::TrackRow`]'s **own** metrics rather than the board's
/// specimen metrics: the row height a windowed list is told in advance, the
/// row's horizontal padding and gap, its 40 px cover at `radius-s`, and its
/// reserved duration slot. The skeleton stands exactly where the rows will
/// land, so nothing moves when they arrive — a two-pixel disagreement is a
/// list that jumps on every load.
#[derive(IntoElement)]
pub struct SkeletonList {
    id: ElementId,
    rows: usize,
}

impl SkeletonList {
    pub fn new(id: impl Into<ElementId>, rows: usize) -> Self {
        Self {
            id: id.into(),
            rows,
        }
    }
}

impl RenderOnce for SkeletonList {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let rows = (0..self.rows).map(|index| {
            let (title, sub) = BAR_WIDTHS[index % BAR_WIDTHS.len()];

            h_flex()
                .w_full()
                .h(ROW_HEIGHT)
                .px(theme::SPACE_S)
                .gap(theme::SPACE_M)
                .items_center()
                .child(Skeleton::block(
                    TRACK_COVER,
                    TRACK_COVER,
                    theme::RADIUS_S,
                ))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(theme::SPACE_XS)
                        .child(Skeleton::bar(px(title), BAR_TITLE))
                        .child(Skeleton::bar(px(sub), BAR_SUB)),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .w(DURATION_SLOT)
                        .justify_end()
                        .child(Skeleton::bar(BAR_DURATION.0, BAR_DURATION.1)),
                )
        });

        pulse(self.id, v_flex().w_full().children(rows))
    }
}

// §12.3's shelf skeleton — a header bar over card skeletons — is deliberately
// **not** built here. Home is the app's only card shelf, and its own spec
// forbids exactly that rendering: "Home SHALL NOT render an empty, blank or
// skeleton-only screen while it waits for data"
// (`openspec/specs/home-feed/spec.md:8`), because Home's shelf has six designed
// cards to draw meanwhile and drawing them is better than drawing their
// outline. A component with no caller would be dead weight and would rot; the
// form is recorded in `design/ym-app-design.md` §12.3, and [`Skeleton`] plus
// [`pulse`] are what a future shelf with nothing to show would build it from.

#[cfg(test)]
mod tests {
    use super::*;

    /// The four widths cycle rather than running out: a list longer than the
    /// board's specimen must not fall back to one width for every row past the
    /// fourth.
    #[test]
    fn the_bar_widths_cycle_past_the_four_the_design_draws() {
        let widths: Vec<_> = (0..9)
            .map(|index| BAR_WIDTHS[index % BAR_WIDTHS.len()])
            .collect();

        assert_eq!(widths[0], widths[4], "the cycle did not repeat");
        assert_eq!(widths[1], widths[5], "the cycle did not repeat");
        assert_ne!(widths[0], widths[1], "two adjacent rows share a width");
    }

    /// The skeleton row's metrics are the row's, not the board's specimen's.
    #[test]
    fn a_skeleton_row_is_the_row_it_replaces() {
        assert_eq!(ROW_HEIGHT, px(54.), "the declared row height moved");
        assert_eq!(TRACK_COVER, px(40.), "the row's cover size moved");
        assert_eq!(DURATION_SLOT, px(40.), "the reserved duration slot moved");
    }
}
