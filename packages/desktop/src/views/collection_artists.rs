//! The `Артисты` tab's body: the windowed grid of liked artists, and the four
//! states that are not it.
//!
//! Its own module rather than more of `views/collection.rs`, which is already a
//! thousand lines and which three sibling changes are editing at once. What the
//! route keeps is the one dispatch point that chooses this body; everything
//! below the tab row lives here.
//!
//! **This module issues no request.** The ids and the summaries are
//! `LibraryVm`'s, hydrated once for every surface that draws them — the
//! Overview's shelf and this grid read the same state rather than fetching it
//! twice on two schedules and disagreeing for a frame.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, Pixels, SharedString, Size, Styled,
    Window, div,
};
use gpui_component::{VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    ARTIST_CARD_HEIGHT, ARTIST_CARD_WIDTH, AppIcon, ArtistCard, BODY_PADDING_BOTTOM,
    BODY_PADDING_X, EmptyState, PillButton, SkeletonArtistRow, VerticalOnly as _, theme,
};
use ymapi::{ArtistSummary, CoverSize};

use crate::copy::{CONNECTION_HINT, RETRY};
use crate::model::{HydrationState, grid_columns, grid_row, grid_rows};
use crate::viewmodel::LibraryVm;

use super::Collection;

/// Copy this tab adds beyond the design, which draws only the loaded grid.
///
/// The failure title names *исполнителей* rather than the collection: the
/// wording must not claim the collection is empty when a request failed, and it
/// must not claim the whole collection failed when this is the one part that
/// did.
pub(super) const FAILED_TITLE: &str = "Не удалось загрузить исполнителей";
pub(super) const EMPTY_TITLE: &str = "В коллекции пока нет исполнителей";
pub(super) const EMPTY_DETAIL: &str = "Отмечайте исполнителей сердечком, чтобы они появились здесь";

/// The five bodies the `Артисты` tab can draw.
///
/// One enum rather than a chain of `if`s inside `render`, because the route
/// asks the same question twice — once to choose the page's framing form, and
/// once to build the body inside it — and two chains would be two places for
/// the answer to differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArtistsGridState {
    /// No account bound to the session. The invitation, and no request.
    Anonymous,
    /// The snapshot is on its way, or it has landed and the plan has not been
    /// declared finished yet.
    Loading,
    /// The snapshot failed, or the artist hydration did. Never an empty
    /// collection.
    Failed,
    /// The snapshot loaded and named no liked artist. Nothing failed, so
    /// nothing is offered to retry.
    Empty,
    /// There are ids to draw — hydrated or not.
    Grid,
}

/// Which of the five bodies the tab draws, from the library's state alone.
///
/// A pure function of two readings, so the branch the route takes and the
/// element that is built cannot disagree: the route asks this once, and uses the
/// answer both to choose the page's framing form — windowed or scrolling — and
/// to build the body inside it.
#[must_use]
pub(super) fn state(signed_in: bool, artists: &HydrationState<ArtistSummary>) -> ArtistsGridState {
    if !signed_in {
        // Checked before anything else: an anonymous session issues no request,
        // so every other state below describes an account that has one.
        return ArtistsGridState::Anonymous;
    }

    if artists.has_failed() {
        return ArtistsGridState::Failed;
    }

    if !artists.is_loaded() {
        // `Idle` too, and deliberately: the snapshot is on its way or about to
        // be, and an empty body would read as an empty collection for the frame
        // between arriving at the tab and the request going out.
        return ArtistsGridState::Loading;
    }

    if artists.keys().is_empty() {
        // An empty plan is finished the moment it is made — there is nothing to
        // hydrate — so `is_complete` separates "this account likes no artist"
        // from a plan that has not been declared finished yet.
        return if artists.is_complete() {
            ArtistsGridState::Empty
        } else {
            ArtistsGridState::Loading
        };
    }

    if artists.items().is_empty() {
        // Ids, but not one summary yet: the grid's geometry is known and no cell
        // has anything to say, so this is still in-flight work and the skeleton
        // row is what stands for it. The *first* summary to land turns this into
        // the grid, with every other cell holding its place until its own
        // answer arrives — which is why the threshold is one item and not all
        // of them.
        return ArtistsGridState::Loading;
    }

    ArtistsGridState::Grid
}

/// How many cards fit the width the body has.
///
/// Derived from the viewport and the shell's *declared* chrome rather than
/// measured: `v_virtual_list` takes its item count from the size vector it is
/// handed, so the row partition has to exist before the element tree does, and
/// GPUI resolves layout only after `render` returns.
#[must_use]
pub(super) fn columns(window: &Window) -> usize {
    // The shell's chrome, the content card's border and the body's own
    // horizontal inset, summed in one place so this tab and `Альбомы` cannot
    // derive two different widths for one window.
    let available = crate::body_content_width(window.viewport_size().width);

    // The grid's arithmetic is framework-free — `model/` may not import `gpui` —
    // so the lengths cross the view boundary as plain `f32`.
    grid_columns(
        f32::from(available),
        f32::from(ARTIST_CARD_WIDTH),
        f32::from(theme::SPACE_L),
    )
}

/// The ordered partition of the planned ids into rows of [`columns`].
///
/// Built from the **planned** ids, not from the summaries that have arrived, so
/// a cell holds its place from the frame the snapshot lands and nothing reflows
/// as the fan-out completes.
#[must_use]
pub(super) fn rows(artists: &HydrationState<ArtistSummary>, columns: usize) -> Rc<[Vec<u64>]> {
    let keys = artists.keys();

    (0..grid_rows(keys.len(), columns))
        .map(|row| grid_row(keys, row, columns).to_vec())
        .collect()
}

/// The item heights a windowed grid of `rows` rows declares.
///
/// A windowed list has no flex `gap`, so the 21 px between rows lives in the
/// heights: the first row is a leading item at the bare card height, and every
/// later row is one card plus the gap it carries above itself — which the row
/// element applies as its own top padding.
#[must_use]
pub(super) fn row_heights(rows: usize) -> (Pixels, usize, Pixels) {
    (
        ARTIST_CARD_HEIGHT,
        rows.saturating_sub(1),
        ARTIST_CARD_HEIGHT + theme::SPACE_L,
    )
}

/// The loaded grid: one windowed list whose items are rows of cards.
///
/// The horizontal inset and the bottom padding sit on the list rather than on
/// the frame around it, so the list's own scrollbar lands at the edge of the
/// content card instead of inside the inset — the same placement the Liked
/// screen's track list uses.
pub(super) fn grid(
    entity: Entity<Collection>,
    scroll: &VirtualListScrollHandle,
    sizes: Rc<Vec<Size<Pixels>>>,
    rows: Rc<[Vec<u64>]>,
) -> AnyElement {
    v_virtual_list(
        entity,
        "collection-artists-grid",
        sizes,
        move |_this, range, _window, cx| {
            // Test-only, and not observable state: the per-frame bound is what
            // windowing exists to deliver, and nothing else can see it.
            #[cfg(test)]
            _this.artists_built_rows.set(range.len());

            // Read through rather than captured: this closure outlives the frame
            // that built it, and the summaries it should draw are whichever have
            // arrived by the time it runs. The *partition* is captured, because
            // it and the size vector describe one shape and must not disagree.
            let artists = LibraryVm::global(cx).read(cx).artists().clone();

            range
                .map(|index| {
                    let Some(row) = rows.get(index) else {
                        // Out of range against the size vector this list was
                        // built from, which a resize between the two would
                        // produce. An empty item keeps the geometry rather than
                        // panicking on an index.
                        return div().into_any_element();
                    };

                    h_flex()
                        .w_full()
                        .items_start()
                        .gap(theme::SPACE_L)
                        // The row gap, declared in this item's height above and
                        // applied here, so the two cannot drift apart. The first
                        // row carries none: it sits against the top of the
                        // scroll area.
                        .when(index > 0, |this| this.pt(theme::SPACE_L))
                        .children(row.iter().map(|id| cell(*id, &artists)))
                        .into_any_element()
                })
                .collect::<Vec<_>>()
        },
    )
    .px(BODY_PADDING_X)
    .pb(BODY_PADDING_BOTTOM)
    .track_scroll(scroll)
    .vertical_only()
    .into_any_element()
}

/// One cell of the grid: the card for a planned id, hydrated or not.
///
/// Keyed by the id rather than by its position, so a card keeps its element
/// identity — and therefore its cover's place in the image cache — across a
/// re-partition.
fn cell(id: u64, artists: &HydrationState<ArtistSummary>) -> impl IntoElement + use<> {
    let summary = artists.get(&id);

    ArtistCard::new(
        SharedString::from(format!("collection-artist-{id}")),
        // An empty name, and not a placeholder word: the name line keeps the
        // card's declared height whatever it holds, so the cell is already the
        // right shape and inventing a label for it would be inventing an artist.
        summary.map_or_else(SharedString::default, |summary| {
            SharedString::from(summary.name.clone())
        }),
    )
    .cover(summary.and_then(|summary| {
        summary
            .cover_uri
            .as_deref()
            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Artist))
    }))
}

/// The skeleton, the failure and the empty collection — each a fixed amount of
/// content, and so none of them windowed.
///
/// The anonymous invitation is **not** here: it is the route's own, shared
/// verbatim with the Overview's, and the route builds it.
pub(super) fn fixed(
    state: ArtistsGridState,
    columns: usize,
    cx: &mut Context<Collection>,
) -> AnyElement {
    match state {
        ArtistsGridState::Loading => v_flex()
            .w_full()
            .items_start()
            // One row, at the grid's own column count, in the place the first
            // row of cards will land. It claims one row and not a viewport-full
            // for the same reason `SKELETON_ROWS` is six rather than "as many as
            // fit": the answer may be two artists, and a skeleton filling the
            // body would claim a length nobody knows yet.
            .child(SkeletonArtistRow::new(
                "collection-artists-skeleton",
                columns,
            ))
            .into_any_element(),

        ArtistsGridState::Failed => EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
            .detail(CONNECTION_HINT)
            .action(
                PillButton::primary("collection-artists-retry", RETRY).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.retry_library(cx);
                    },
                )),
            )
            .into_any_element(),

        ArtistsGridState::Empty => EmptyState::new(AppIcon::Artist, EMPTY_TITLE)
            .detail(EMPTY_DETAIL)
            // No action. Nothing failed and there is nothing to retry — a
            // control here would be a button that reloads an answer the service
            // already gave.
            .into_any_element(),

        // Built by the route, and reached only if this is ever called with one
        // of them: an empty element rather than a second, drifting copy of the
        // invitation or of the grid.
        ArtistsGridState::Anonymous | ArtistsGridState::Grid => div().into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planned(ids: &[u64]) -> HydrationState<ArtistSummary> {
        HydrationState::planned(ids.to_vec())
    }

    fn artist(id: u64) -> ArtistSummary {
        ArtistSummary {
            id,
            name: format!("artist {id}"),
            cover_uri: None,
        }
    }

    /// Anonymity is decided before anything else, so no other state can leak a
    /// previous account's body onto a signed-out session.
    #[test]
    fn an_anonymous_session_is_the_invitation_whatever_the_library_holds() {
        for library in [
            HydrationState::Idle,
            HydrationState::Loading,
            HydrationState::Failed,
            planned(&[1, 2]),
        ] {
            assert_eq!(state(false, &library), ArtistsGridState::Anonymous);
        }
    }

    /// A failure is never dressed as an empty collection, and an unfinished
    /// load is never dressed as either.
    #[test]
    fn the_four_library_states_are_four_distinct_bodies() {
        assert_eq!(
            state(true, &HydrationState::Failed),
            ArtistsGridState::Failed
        );
        assert_eq!(
            state(true, &HydrationState::Loading),
            ArtistsGridState::Loading
        );
        assert_eq!(
            state(true, &HydrationState::Idle),
            ArtistsGridState::Loading
        );
        assert_eq!(
            state(true, &planned(&[]).completed()),
            ArtistsGridState::Empty
        );
    }

    /// An empty plan that has not been declared finished is still loading: the
    /// snapshot landed with no ids and the part has not said so yet.
    #[test]
    fn an_unfinished_empty_plan_is_not_an_empty_collection() {
        assert_eq!(state(true, &planned(&[])), ArtistsGridState::Loading);
    }

    /// Ids with no summary at all is still in-flight work; the first summary
    /// to land is the grid, and the rest of the cells hold their places until
    /// their own answers arrive.
    #[test]
    fn the_first_summary_turns_the_skeleton_into_the_grid() {
        assert_eq!(state(true, &planned(&[1, 2, 3])), ArtistsGridState::Loading);

        let partly = planned(&[1, 2, 3])
            .with_batch(vec![artist(2)])
            .expect("a plan accepts a batch");
        assert_eq!(
            state(true, &partly),
            ArtistsGridState::Grid,
            "one summary out of three did not fill the grid"
        );
    }

    /// Every planned id gets a cell, in the snapshot's order, whether or not its
    /// summary has arrived — which is what keeps a card's place while the tail
    /// of the fan-out is still coming.
    #[test]
    fn the_partition_holds_every_planned_id_in_order() {
        let partly = planned(&[10, 20, 30, 40, 50, 60, 70])
            .with_batch(vec![artist(30)])
            .expect("a plan accepts a batch");

        let rows = rows(&partly, 6);

        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows.iter().flatten().copied().collect::<Vec<_>>(),
            vec![10, 20, 30, 40, 50, 60, 70],
            "a cell was dropped for an id whose summary had not landed"
        );
    }

    /// A state with no plan draws no rows at all, rather than one empty row.
    #[test]
    fn a_library_with_no_plan_partitions_into_nothing() {
        assert!(rows(&HydrationState::<ArtistSummary>::Loading, 6).is_empty());
        assert!(rows(&HydrationState::<ArtistSummary>::Failed, 6).is_empty());
    }

    /// The first row is a leading item at the bare card height and every later
    /// row carries the gap above itself, so the declared heights add up to the
    /// same grid the row elements draw.
    #[test]
    fn the_row_gap_lives_in_the_declared_heights() {
        let (leading, rest, row) = row_heights(3);

        assert_eq!(leading, ARTIST_CARD_HEIGHT);
        assert_eq!(rest, 2);
        assert_eq!(row, ARTIST_CARD_HEIGHT + theme::SPACE_L);

        // A single row is the leading item and nothing after it, so no gap is
        // declared above a row that has nothing above it.
        assert_eq!(row_heights(1).1, 0);
        assert_eq!(row_heights(0).1, 0, "an empty grid declared a negative row");
    }
}
