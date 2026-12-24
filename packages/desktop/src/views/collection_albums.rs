//! The `Альбомы` tab: the account's liked albums as a windowed grid of
//! [`ui::ShelfCard`]s.
//!
//! A file of its own, and not because `views/collection.rs` was long. The tab
//! draws nothing the Overview draws and reads nothing the Overview reads — its
//! whole input is `LibraryVm`'s album hydration — so the only thing the two
//! share is the page frame the route builds around them. Collection's own file
//! keeps exactly one line about this tab: the dispatch that chooses this body.
//!
//! **The windowed item is a row of cards, not a card.** `v_virtual_list` windows
//! a one-dimensional sequence and derives its item count and its scroll extent
//! from the size vector it is handed, and that vector is read *before* layout
//! runs. A wrapping flex container decides which card lands on which line during
//! layout, which is too late to be an input to the vector — so the row is the
//! item, the two-dimensional part of the problem is [`crate::model::grid`], and
//! the list keeps doing the one thing it does well.
//!
//! The cost is that the column count has to be known before the list is built,
//! which is why the width available to the body is *derived* — the viewport less
//! [`crate::SHELL_CHROME_WIDTH`] — rather than measured. GPUI offers measured
//! bounds only after layout, and notifying from a layout callback is the
//! mutation-during-render that `app-state` forbids outright.

#[cfg(test)]
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    ScrollHandle, SharedString, Styled, Window, px,
};
use gpui_component::{VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton, EmptyState, PageContainer,
    PageContent, PageHeader, PillButton, ShelfCard, SkeletonCards, TypeScaleExt as _,
    VerticalOnly as _, theme,
};
use ya_music::{Album, CoverSize, PlaylistId, TracklistId};

use crate::copy::{CONNECTION_HINT, RETRY};
use crate::model::{HydrationState, grid_columns, grid_row, grid_rows};
use crate::viewmodel::{LibraryVm, SessionVm};
use crate::windowed::ItemSizes;

use super::{Collection, EntityCardWiring};

/// The card width `Screen - Collection` gives its own cards. Fixed at every
/// window size: only the column count follows the width, because a card that
/// grew with the window would change its cover's device size and its declared
/// height on every drag of the window's edge.
const CARD: Pixels = px(128.);

/// Copy this tab draws beyond the design, which draws no state for it.
const FAILED_TITLE: &str = "Не удалось загрузить альбомы";
const EMPTY_TITLE: &str = "В коллекции пока нет альбомов";
const EMPTY_DETAIL: &str = "Отмечайте альбомы сердечком, чтобы они появились здесь";
const ANONYMOUS_TITLE: &str = "Войдите, чтобы увидеть свою коллекцию";
const SIGN_IN: &str = "Войти";

/// The grid's own render-local state, held by [`Collection`] so it survives a
/// frame.
///
/// A struct rather than three fields on the view, so the two sibling tabs that
/// bring a grid of their own add one field each beside this one instead of three.
/// None of it is observable state: a scroll offset belongs to this instance of
/// the view, and an [`ItemSizes`] is a memo nothing but its own list reads.
pub(super) struct AlbumsGrid {
    /// The windowed list's own scroll position. A windowed list handles its own
    /// wheel events, so it cannot share the route's ordinary handle — and it must
    /// not be nested inside anything that scrolls, or one notch would move two.
    list_scroll: VirtualListScrollHandle,
    /// Per-item sizes, memoised on the shape they describe.
    item_sizes: ItemSizes,
    /// Test-only: how many row items the windowed builder was asked to build on
    /// the last frame. The window bound is otherwise checkable only by eye.
    ///
    /// An `Rc` because the builder closure outlives the frame that made it and
    /// therefore cannot borrow the view.
    #[cfg(test)]
    built_rows: Rc<Cell<usize>>,
}

impl AlbumsGrid {
    pub(super) fn new() -> Self {
        Self {
            list_scroll: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            #[cfg(test)]
            built_rows: Rc::new(Cell::new(0)),
        }
    }

    /// Send the grid back to the top.
    ///
    /// Called from `Collection::reset_scroll` and from nowhere else, so a
    /// summary arriving, a cover landing and a plain re-render cannot move it.
    pub(super) fn reset_scroll(&self) {
        self.list_scroll.set_offset(gpui::Point::default());
    }

    #[cfg(test)]
    pub(super) fn built_rows(&self) -> usize {
        self.built_rows.get()
    }

    #[cfg(test)]
    pub(super) fn offset(&self) -> gpui::Point<Pixels> {
        self.list_scroll.offset()
    }

    #[cfg(test)]
    pub(super) fn scroll_to(&self, offset: gpui::Point<Pixels>) {
        self.list_scroll.set_offset(offset);
    }
}

/// How many cards fit across the body at this window size.
///
/// Derived from the viewport rather than measured, for the reason this module's
/// header records. Public to the crate's tests so the column count a body used
/// is assertable without reading it back out of an element tree.
pub(crate) fn columns_at(window: &Window) -> usize {
    // The shell's chrome, and then the content card's border and the body's own
    // horizontal inset on top of it — `body_content_width` sums all three, so
    // this tab and `Артисты` cannot derive two different widths for one window.
    let available = crate::body_content_width(window.viewport_size().width);

    grid_columns(
        f32::from(available),
        f32::from(CARD),
        f32::from(theme::SPACE_L),
    )
}

/// The whole `Альбомы` page: the route's frame, and whichever of the grid and
/// the four other states the library's state calls for.
///
/// It builds `PageContainer` itself for the same reason `views/collection.rs`
/// does — the header carries the tab row, which the shared scaffolds cannot
/// express — and it chooses between the two `PageContent` forms per state, which
/// is the choice Search already makes and for the same reason: the grid's length
/// is a service response and `render-performance` requires it windowed, while
/// the four other bodies are a fixed amount of content and the same capability
/// requires those *not* to be.
#[allow(clippy::too_many_arguments)]
pub(super) fn albums_page(
    header: PageHeader,
    signed_in: bool,
    grid: &mut AlbumsGrid,
    library: &Entity<LibraryVm>,
    wiring: EntityCardWiring<Collection>,
    scroll_handle: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Collection>,
) -> AnyElement {
    // Reading the part here is the subscription: a batch of summaries landing
    // notifies `LibraryVm`, and this page repaints with no wiring of its own.
    let albums = library.read(cx).albums().clone();
    // What the last command on a card had to say — a play that could not get its
    // tracks, a refused unlike, a copied link. Drawn as the grid's first item so
    // it scrolls with the cards rather than pinning a band above them.
    let notice = wiring.vm.read(cx).notice();

    if signed_in && let Some(keys) = grid_keys(&albums) {
        let columns = columns_at(window);
        let row_height = row_height();

        // The row gap is folded into the row's declared height rather than being
        // a gap on the list: `v_virtual_list` positions each item at the running
        // sum of the heights it was given and lays no gap between them, so a gap
        // the list drew would be a gap the scroll extent did not know about.
        let leading: Vec<Pixels> = notice
            .map(|_| vec![theme::TEXT_SMALL.leading() + theme::SPACE_L])
            .unwrap_or_default();
        let sizes = grid.item_sizes.get(
            &leading,
            grid_rows(keys.len(), columns),
            row_height + theme::SPACE_L,
            &[],
        );

        let list_scroll = grid.list_scroll.clone();
        let part = albums.clone();
        let has_notice = notice.is_some();
        #[cfg(test)]
        let built_rows = Rc::clone(&grid.built_rows);

        return PageContainer::new()
            .child(header)
            .child(
                PageContent::framed("collection-body", &grid.list_scroll).child(
                    v_virtual_list(
                        cx.entity(),
                        "collection-albums",
                        sizes,
                        move |_this, range, _window, cx| {
                            // Test-only, and not observable state: the window
                            // bound is what windowing exists to deliver, and
                            // nothing else can see it.
                            #[cfg(test)]
                            built_rows.set(range.len());

                            range
                                .map(|index| {
                                    if has_notice && index == 0 {
                                        return notice_line(notice, cx);
                                    }

                                    let at = if has_notice { index - 1 } else { index };
                                    album_row(at, columns, row_height, &keys, &part, &wiring)
                                })
                                .collect::<Vec<_>>()
                        },
                    )
                    // The padding a scrolling column would have applied. It sits
                    // on the list so the list's own scrollbar lands at the edge
                    // of the content card rather than inside the inset.
                    .px(BODY_PADDING_X)
                    .pb(BODY_PADDING_BOTTOM)
                    .track_scroll(&list_scroll)
                    .vertical_only(),
                ),
            )
            .into_any_element();
    }

    // Loading, failure, emptiness and the sign-in invitation: each is a fixed
    // amount of content, so each takes the route's ordinary scrolling column.
    PageContainer::new()
        .child(header)
        .child(
            PageContent::new("collection-body", scroll_handle)
                .child(state_body(signed_in, &albums, window, cx)),
        )
        .into_any_element()
}

/// The planned album ids, when there is a grid to draw — and `None` for every
/// state that is not one.
///
/// A part that has loaded with an empty plan is *not* a grid: it is either the
/// empty collection or the first frames of a hydration, and [`state_body`] tells
/// those two apart. Everything else is loading or failed.
fn grid_keys(albums: &HydrationState<Album>) -> Option<Rc<[TracklistId]>> {
    let HydrationState::Loaded { keys, .. } = albums else {
        return None;
    };

    if keys.is_empty() {
        return None;
    }

    Some(Rc::clone(keys))
}

/// A row's card height: the card's own, always at the subtitled height.
///
/// Always subtitled, and deliberately: a card whose album names no artist draws
/// no second line, and a row sized to *that* card would be shorter than the row
/// beside it and would desynchronise the scroll extent from what is painted. The
/// row is the tallest card's height and every card in the tab is declared at it.
fn row_height() -> Pixels {
    ShelfCard::height(CARD, true)
}

/// The one line a command on a card leaves behind, or nothing at all.
fn notice_line(notice: Option<&'static str>, cx: &mut gpui::App) -> AnyElement {
    let Some(notice) = notice else {
        return gpui::div().into_any_element();
    };

    gpui::div()
        .w_full()
        .pb(theme::SPACE_L)
        .type_scale(theme::TEXT_SMALL)
        .text_color(theme::tokens(cx).text_tertiary)
        .child(notice)
        .into_any_element()
}

/// One row of the grid: up to `columns` cards, drawn from the planned ids.
///
/// Built from the *plan* rather than from the summaries that have arrived, so
/// every cell exists from the frame the snapshot lands and none of them moves
/// when a batch is spliced in.
fn album_row(
    index: usize,
    columns: usize,
    row_height: Pixels,
    keys: &[TracklistId],
    albums: &HydrationState<Album>,
    wiring: &EntityCardWiring<Collection>,
) -> AnyElement {
    h_flex()
        // The row gap is drawn as the row's own bottom padding, because the
        // height declared to the list already includes it. Padding rather than a
        // margin: the item's box is what the list positions.
        .h(row_height + theme::SPACE_L)
        .pb(theme::SPACE_L)
        .w_full()
        .items_start()
        .gap(theme::SPACE_L)
        .children(grid_row(keys, index, columns).iter().map(|key| {
            let key = *key;

            // The wrapper exists for the debug selector alone: `ShelfCard` is a
            // `RenderOnce` and carries no id a test can find bounds by. A
            // `flex_none` box around a `flex_none` card resolves to the card's
            // own size, so it changes no layout.
            gpui::div()
                .flex_none()
                .debug_selector(move || format!("album-card-{}", context_id(key)))
                .child(album_card(key, albums.get(&key), wiring))
        }))
        .into_any_element()
}

/// One card. Keyed on the album's id rather than on its title, so two albums of
/// the same name are two elements and a title arriving does not change an id.
fn album_card(
    key: TracklistId,
    summary: Option<&Album>,
    wiring: &EntityCardWiring<Collection>,
) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("album-{}", context_id(key)));

    let card = ShelfCard::new(
        id.clone(),
        summary
            .map(|summary| SharedString::from(summary.title.clone()))
            // A cell whose summary has not arrived keeps its place and its full
            // height: the placeholder square draws itself, and the two text lines
            // are empty rather than absent, so nothing shifts when the title
            // lands.
            .unwrap_or_default(),
    )
    .width(CARD)
    // What makes `ShelfCard::height` — and so this row's declared height — true.
    .single_line()
    .subtitle(summary.and_then(|summary| artists_line(&summary.artists)))
    .cover(summary.and_then(|summary| {
        summary
            .cover_uri
            .as_deref()
            .and_then(|uri| ya_music::cover_url(uri, CoverSize::Large))
    }));

    // Playback opens the album, and the hover cluster plays it, unlikes it or
    // opens its menu. The id comes from the *plan*, so a card whose metadata has
    // not landed is still activatable and still playable: the id is the whole of
    // the route and the whole of the play request.
    //
    // Every album in this tab is one the account liked, so every card is
    // removable — unlike the playlists tab, where an own playlist is not.
    wiring.wire(card, id, key, true)
}

/// The artists line, or `None` when the summary names no artist.
///
/// `Album::artists` is already joined with `", "` by `packages/ya-music`,
/// which is what makes a two-artist album read the same on a card as in a track
/// row. What is left to decide here is the *absence*: the service answers an
/// empty string, and passing that to the card would draw an empty second line
/// rather than no second line at all.
fn artists_line(artists: &str) -> Option<SharedString> {
    let artists = artists.trim();

    (!artists.is_empty()).then(|| SharedString::from(artists.to_string()))
}

/// The id inside a context ref, for an element id.
///
/// A playlist ref cannot reach the album grid — the plan is built from
/// `liked_album_ids` — but `TracklistId` is one type and this is total over it
/// rather than a `let else` that would have to invent a fallback.
fn context_id(context: TracklistId) -> String {
    match context {
        TracklistId::Album(id) => format!("{id}"),
        TracklistId::Playlist(PlaylistId {
            owner_uid: uid,
            kind,
        }) => format!("{uid}-{kind}"),
    }
}

/// The four bodies that are not the grid.
fn state_body(
    signed_in: bool,
    albums: &HydrationState<Album>,
    window: &Window,
    cx: &mut Context<Collection>,
) -> AnyElement {
    let tokens = theme::tokens(cx);

    if !signed_in {
        // Removal, not a disabled grid: the account-bound content is absent and
        // an invitation with a route into sign-in takes its place. No request of
        // any kind was issued to draw this.
        return v_flex()
            .w_full()
            .items_start()
            .gap(theme::SPACE_S)
            // On the container, because the states below are `RenderOnce`
            // widgets that carry no id a test can find bounds by — and which of
            // the four is on screen is exactly what a test needs to ask.
            .id("collection-albums-anonymous")
            .debug_selector(|| "collection-albums-anonymous".to_string())
            .child(
                gpui::div()
                    .type_scale(theme::TEXT_BODY_MEDIUM)
                    .text_color(tokens.text_primary)
                    .child(ANONYMOUS_TITLE),
            )
            .child(
                BorderedButton::new("collection-albums-sign-in", SIGN_IN).on_click(cx.listener(
                    |_, _, _, cx| {
                        SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
                    },
                )),
            )
            .into_any_element();
    }

    if albums.has_failed() {
        // `cloud-off` and a retry (design §12.4). The icon and the action are
        // what separate this from an empty collection; the wording alone never
        // was enough, which is why it does not claim the collection is empty.
        return gpui::div()
            .id("collection-albums-failed")
            .w_full()
            .debug_selector(|| "collection-albums-failed".to_string())
            .child(
                EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
                    .detail(CONNECTION_HINT)
                    .action(
                        PillButton::primary("collection-albums-retry", RETRY).on_click(
                            cx.listener(|this, _, _, cx| {
                                // One command recovers either kind of failure —
                                // a snapshot that never arrived, or a hydration
                                // that did — because both render with this copy
                                // and this one button.
                                this.retry_library(cx);
                            }),
                        ),
                    ),
            )
            .into_any_element();
    }

    if albums.is_empty_collection() {
        // Loaded, finished, and holding nothing: nothing failed and there is
        // nothing to retry, so no action is offered.
        return gpui::div()
            .id("collection-albums-empty")
            .w_full()
            .debug_selector(|| "collection-albums-empty".to_string())
            .child(EmptyState::new(AppIcon::Album, EMPTY_TITLE).detail(EMPTY_DETAIL))
            .into_any_element();
    }

    // Everything else is in flight: the snapshot is on its way, or it has landed
    // and the plan is still empty of both ids and answers. One row of the
    // outline, in the place the first row of cards will land, at the column count
    // the grid would use — and no status sentence beside it, because the skeleton
    // already says the content is coming and says it where the content will be.
    gpui::div()
        .id("collection-albums-loading")
        .w_full()
        .debug_selector(|| "collection-albums-loading".to_string())
        .child(SkeletonCards::new(
            "collection-albums-skeleton",
            columns_at(window),
            CARD,
            theme::SPACE_L,
        ))
        .into_any_element()
}

#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    FAILED_TITLE,
    EMPTY_TITLE,
    EMPTY_DETAIL,
    ANONYMOUS_TITLE,
    SIGN_IN,
    CONNECTION_HINT,
    RETRY,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// An album that names no artist draws no second line, rather than an empty
    /// one — and the whitespace the service can answer with is an absence too.
    #[test]
    fn an_album_with_no_artists_draws_no_second_line() {
        assert_eq!(artists_line(""), None);
        assert_eq!(artists_line("   "), None);
        assert_eq!(artists_line("\t \n"), None);
    }

    /// The line is the summary's own joined string, which `packages/ya-music`
    /// already built with `", "` — this trims and never re-joins, so a card and
    /// a track row cannot spell the same pair of artists differently.
    #[test]
    fn the_artists_line_is_the_summarys_own_joined_string() {
        assert_eq!(
            artists_line("Zemfira, Земфира"),
            Some(SharedString::from("Zemfira, Земфира"))
        );
        assert_eq!(artists_line("  Кино  "), Some(SharedString::from("Кино")));
    }

    /// The row's declared height is the card's plus the row gap, and the card's
    /// is the subtitled one — the tallest a card in this tab can be.
    #[test]
    fn a_row_is_the_tallest_card_plus_the_row_gap() {
        assert_eq!(row_height(), ShelfCard::height(CARD, true));
        assert!(
            row_height() > ShelfCard::height(CARD, false),
            "the row was sized to a card with no artists line"
        );
        assert_eq!(CARD, px(128.), "the designed card width moved");
    }

    /// The element id is the album's id, so two albums of the same name are two
    /// elements and a title arriving cannot change one.
    #[test]
    fn a_cards_id_is_its_albums_id() {
        assert_eq!(context_id(TracklistId::Album(42)), "42");
        assert_eq!(
            context_id(TracklistId::Playlist(PlaylistId {
                owner_uid: 7,
                kind: 3
            })),
            "7-3"
        );
    }

    /// A plan with ids is a grid; every other state is one of the four bodies,
    /// including a plan that is loaded and empty.
    #[test]
    fn only_a_plan_with_ids_is_a_grid() {
        let ids: Vec<TracklistId> = (1..=3).map(TracklistId::Album).collect();

        assert_eq!(
            grid_keys(&HydrationState::<Album>::planned(ids.clone())).map(|keys| keys.len()),
            Some(3)
        );
        assert!(grid_keys(&HydrationState::<Album>::planned(Vec::new())).is_none());
        assert!(grid_keys(&HydrationState::<Album>::Idle).is_none());
        assert!(grid_keys(&HydrationState::<Album>::Loading).is_none());
        assert!(grid_keys(&HydrationState::<Album>::Failed).is_none());
    }

    /// The size vector `v_virtual_list` consumes is one `Size` per item, so
    /// rebuilding it every frame would be an item-count-sized allocation on
    /// every frame. Two frames of the same shape share one allocation; a resize
    /// that changes the column count changes the row count and builds a new one.
    ///
    /// Driven through the same call `albums_page` makes, so the memo cannot be
    /// asserted about a shape the grid does not actually ask for.
    #[test]
    fn the_size_vector_is_shared_until_the_grids_shape_moves() {
        let mut memo = ItemSizes::default();
        let item = row_height() + theme::SPACE_L;
        let sizes = |memo: &mut ItemSizes, ids: usize, columns: usize| {
            memo.get(&[], grid_rows(ids, columns), item, &[])
        };

        let first = sizes(&mut memo, 40, 6);
        assert_eq!(first.len(), 7, "40 albums at six across is seven rows");
        assert!(
            first.iter().all(|size| size.height == item),
            "a row was declared at something other than the card plus the gap"
        );

        assert!(
            Rc::ptr_eq(&first, &sizes(&mut memo, 40, 6)),
            "an unchanged grid rebuilt its size vector"
        );

        // A resize narrow enough to drop a column is a different row count.
        let narrower = sizes(&mut memo, 40, 4);
        assert!(!Rc::ptr_eq(&first, &narrower));
        assert_eq!(narrower.len(), 10);

        // And so is a changed id list at the same width.
        assert!(!Rc::ptr_eq(&narrower, &sizes(&mut memo, 41, 4)));
    }
}
