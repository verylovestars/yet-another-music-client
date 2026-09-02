//! The loading placeholders the design draws in `Board - Loaders & Empty
//! States` (`design/ym-app-design.md` §12.1, §12.3).

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{Animation, AnimationElement, bounce, ease_in_out};
use gpui::{
    AnimationExt as _, App, ElementId, IntoElement, ParentElement, Pixels, RenderOnce, Styled,
    Window, div, px,
};
use gpui_component::{h_flex, v_flex};

use crate::artist_card::{ARTIST_CARD_COVER, ARTIST_CARD_WIDTH};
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
/// The bar standing in for an artist's name: narrower than the card, because
/// a bar the card's full width reads as a filled block rather than as a line
/// of centred text.
const NAME_BAR: Pixels = px(84.);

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
                .child(Skeleton::block(TRACK_COVER, TRACK_COVER, theme::RADIUS_S))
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

/// §12.3's card skeleton, at last built for a caller: one row of the round
/// covers `ArtistCard` draws, each over the bar that stands in for a name.
///
/// The note that used to sit here said the shelf skeleton was deliberately not
/// built, because Home — the app's only card shelf then — is forbidden from
/// rendering one: "Home SHALL NOT render an empty, blank or skeleton-only
/// screen while it waits for data" (`openspec/specs/home-feed/spec.md:8`), and
/// Home has six designed cards to draw meanwhile. The Collection's `Артисты`
/// grid is the first surface with *nothing* designed to draw while it waits, so
/// it is §12.3's first legitimate caller and the form is built now, out of the
/// [`Skeleton`] and [`pulse`] primitives that were left for exactly this.
///
/// One row and not a viewport-full, for the reason [`SKELETON_ROWS`] is six
/// rather than "as many as fit": the answer may be two artists, and a skeleton
/// filling the body would claim a length nobody knows yet. The caller passes
/// the column count its grid would use, so the blocks land where the first row
/// of cards will.
///
/// The whole row runs under a **single** [`pulse`]: one animation per block
/// would start the cells a frame apart and the circles would visibly drift out
/// of phase.
#[derive(IntoElement)]
pub struct SkeletonArtistRow {
    id: ElementId,
    columns: usize,
}

impl SkeletonArtistRow {
    pub fn new(id: impl Into<ElementId>, columns: usize) -> Self {
        Self {
            id: id.into(),
            columns,
        }
    }
}

impl RenderOnce for SkeletonArtistRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let cells = (0..self.columns).map(|_| {
            v_flex()
                .flex_none()
                .w(ARTIST_CARD_WIDTH)
                .gap(theme::SPACE_S)
                .items_center()
                // The circle: the card's own diameter at half of it, which is
                // what makes the block land exactly where the cover will.
                .child(Skeleton::block(
                    ARTIST_CARD_COVER,
                    ARTIST_CARD_COVER,
                    ARTIST_CARD_COVER / 2.,
                ))
                .child(Skeleton::bar(NAME_BAR, BAR_TITLE))
        });

        pulse(
            self.id,
            h_flex()
                .w_full()
                .items_start()
                .gap(theme::SPACE_L)
                .children(cells),
        )
    }
}

/// §12.3's shelf skeleton: one row of square cover blocks, each over a title
/// bar and a subtitle bar.
///
/// This was deliberately left unbuilt until now, and the reason it existed then
/// is the reason it exists now. Home was the app's only card shelf, and Home's
/// own spec forbids exactly this rendering — "Home SHALL NOT render an empty,
/// blank or skeleton-only screen while it waits for data"
/// (`openspec/specs/home-feed/spec.md:8`) — because Home has six designed cards
/// to draw meanwhile and drawing them beats drawing their outline. So the
/// component would have had no caller and would have rotted.
///
/// Collection's `Альбомы` grid is the caller that was missing: it has nothing
/// designed to stand in for a collection it has not fetched, so the outline is
/// the honest rendering.
///
/// **One row, whatever is coming.** The count is the grid's column count, not a
/// guess at the collection's length: a skeleton as tall as the viewport would
/// claim a length nobody knows yet, which is the same rule [`SKELETON_ROWS`]
/// records for a list.
#[derive(IntoElement)]
pub struct SkeletonCards {
    id: ElementId,
    cards: usize,
    width: Pixels,
    gap: Pixels,
}

impl SkeletonCards {
    /// `cards` blocks of `width`, separated by `gap`.
    pub fn new(id: impl Into<ElementId>, cards: usize, width: Pixels, gap: Pixels) -> Self {
        Self {
            id: id.into(),
            cards,
            width,
            gap,
        }
    }
}

impl RenderOnce for SkeletonCards {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let width = self.width;

        let cards = (0..self.cards).map(move |index| {
            // The bars are a fraction of the card rather than the list's
            // absolute widths: a 128-wide card cannot hold a 180 px bar, and the
            // cycle is here for the same reason it is there — a row of identical
            // bars reads as a stripe, and what they stand in for is text.
            let (title, sub) = CARD_BAR_WIDTHS[index % CARD_BAR_WIDTHS.len()];

            v_flex()
                .flex_none()
                .w(width)
                .gap(theme::SPACE_S)
                .child(Skeleton::block(width, width, theme::RADIUS_L))
                .child(
                    v_flex()
                        .gap(CARD_BAR_GAP)
                        .child(Skeleton::bar(width * title, BAR_TITLE))
                        .child(Skeleton::bar(width * sub, BAR_SUB)),
                )
        });

        pulse(
            self.id,
            h_flex().items_start().gap(self.gap).children(cards),
        )
    }
}

/// The card bars' widths, as fractions of the card. Cycled for the reason
/// [`BAR_WIDTHS`] is.
const CARD_BAR_WIDTHS: [(f32, f32); 4] = [(0.8, 0.5), (0.65, 0.45), (0.9, 0.55), (0.7, 0.4)];

/// The gap between a card skeleton's two bars — `ShelfCard`'s own inter-line
/// gap, so the outline stands where the text will land.
const CARD_BAR_GAP: Pixels = px(2.);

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

    /// The skeleton stands exactly where the cards will land, so nothing moves
    /// when they arrive.
    #[test]
    fn a_skeleton_artist_row_is_the_row_it_replaces() {
        assert_eq!(ARTIST_CARD_COVER, px(88.), "the card's circle moved");
        assert_eq!(ARTIST_CARD_WIDTH, px(142.), "the card's width moved");
        assert!(
            NAME_BAR < ARTIST_CARD_WIDTH,
            "a name bar as wide as the card reads as a block, not a line"
        );
    }

    /// The row is as wide as it was asked for, and an empty grid asks for
    /// nothing rather than for a default.
    #[test]
    fn the_skeleton_row_takes_the_grids_own_column_count() {
        assert_eq!(SkeletonArtistRow::new("a", 6).columns, 6);
        assert_eq!(SkeletonArtistRow::new("a", 1).columns, 1);
        assert_eq!(SkeletonArtistRow::new("a", 0).columns, 0);
    }
    /// The card skeleton's bars are fractions of the card, so a narrow card
    /// cannot be given a bar wider than itself — which is what the list's
    /// absolute widths would do at 128.
    #[test]
    fn a_card_skeletons_bars_fit_inside_the_card() {
        for (title, sub) in CARD_BAR_WIDTHS {
            assert!(title > 0. && title <= 1., "a title bar overflows its card");
            assert!(sub > 0. && sub <= 1., "a subtitle bar overflows its card");
            assert!(title > sub, "the subtitle bar is not the shorter line");
        }

        assert_ne!(
            CARD_BAR_WIDTHS[0], CARD_BAR_WIDTHS[1],
            "two adjacent cards share a bar width"
        );
        assert_eq!(
            CARD_BAR_GAP,
            px(2.),
            "the card skeleton's inter-line gap left `ShelfCard`'s"
        );
    }

    /// The shelf skeleton is a *row*: it takes the column count its caller
    /// computed and never decides a length of its own.
    #[test]
    fn a_card_skeleton_is_one_row_at_the_count_it_was_given() {
        let cards = SkeletonCards::new("albums-skeleton", 6, px(128.), theme::SPACE_L);

        assert_eq!(cards.cards, 6);
        assert_eq!(cards.width, px(128.));
        assert_eq!(cards.gap, theme::SPACE_L);
    }
}
