use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Div, ElementId, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex};
use ui::{
    AppIcon, ArtistCard, BorderedButton, EmptyState, PageContainer, PageContent, PageHeader,
    PillButton, ShelfCard, Skeleton, TrackRow, TypeScaleExt as _, theme,
};
use ymapi::{ArtistSummary, ContextRef, CoverSize, PlaylistSummary, TrackSummary};

use crate::copy::{CONNECTION_HINT, RETRY};
use crate::model::{
    CollectionTab, Hydrated, HydrationState, LikedCardLayout, LikedCardTitle, Route, TrackIdSet,
    liked_card_layout, track_count,
};
use crate::viewmodel::{AppVm, CollectionVm, LibraryVm, LikesVm, PlayerVm, SessionVm};
use crate::views::CollectionPlaylists;
use crate::windowed::ItemSizes;

use super::{
    EntityCardWiring, MenuHost, MenuState, TrackMenuContext, dislikeable, track_menu_items,
};

use super::collection_albums::{self, AlbumsGrid};
use super::collection_artists::{self, ArtistsGridState};

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Коллекция";

/// The Overview's copy, verbatim from `Screen - Collection` (`WkRkf`).
const KICKER: &str = "ПЛЕЙЛИСТ";
const CARD_TITLE: &str = "Мне нравится";
const PLAY: &str = "Слушать";
const ARTISTS_TITLE: &str = "Любимые исполнители";
const PLAYLISTS_TITLE: &str = "Мои плейлисты";
const SHOW_ALL: &str = "Показать все";

/// Copy this change adds beyond the design, recorded in its `design.md`.
const FAILED_TITLE: &str = "Не удалось загрузить коллекцию";
const SHELF_FAILED: &str = "Не удалось загрузить";
const ANONYMOUS_TITLE: &str = "Войдите, чтобы увидеть свою коллекцию";
const SIGN_IN: &str = "Войти";

/// Pill radius. Larger than any radius token, so it is the design's own value.
const PILL_RADIUS: Pixels = px(16.);
const SHUFFLE_SIZE: Pixels = px(32.);

/// The preview: up to two columns of up to three `ui::TrackRow`s.
///
/// No width of its own. A `TrackRow` is a full 54 px row with a 40 px cover and
/// a trailing control, so a column pinned to the design's 205 px would squeeze
/// it; each column takes an equal share of whatever the card has left instead.
/// `Board - Liked Card Responsive States` draws the wide card's two preview
/// columns at a fixed 205 px each, which is the one number of the board this
/// card does not take: 205 px is narrower than the row it would have to hold.
/// The board's *ratio* is kept instead — the info column stays `flex_none` at
/// its designed width and the preview takes everything left of it.
const PREVIEW_COLUMN_ROWS: usize = 3;
/// `Liked Info` (`OkvHp`) is 349 wide on `WkRkf`.
const CARD_INFO_WIDTH: Pixels = px(349.);

/// The two shelves. The maxima are the design's, not the data's: the snapshot
/// can name hundreds, and the tab each `Показать все` selects is where all of
/// them go.
const ARTIST_COVER: Pixels = px(88.);
const ARTIST_RADIUS: Pixels = px(44.);
const ARTIST_SHELF_MAX: usize = 6;
const PLAYLIST_CARD: Pixels = px(128.);
const PLAYLIST_SHELF_MAX: usize = 4;

/// The Collection route: a header of the title and its four tabs, over a body
/// the selected tab decides.
///
/// It builds `PageContainer` / `PageHeader` / `PageContent` itself rather than
/// calling `route_page`, for the reason `views/page.rs` already records for
/// Search: those helpers build a *bare* title, and this header carries a tab row
/// beside it. What it does with `PageContent` is exactly what they do.
pub struct Collection {
    vm: Entity<CollectionVm>,
    /// The account's collection — the artists and playlists the two shelves
    /// draw — **read** rather than owned. Reading it in `render` is what
    /// subscribes this view to its notifies, so a snapshot landing repaints the
    /// shelves with no wiring of its own, and no second copy of a third entity's
    /// state can drift from it.
    library: Entity<LibraryVm>,
    player: Entity<PlayerVm>,
    /// The navigator: the card opens `Route::Liked`, and a playlist card opens
    /// its own screen.
    app: Entity<AppVm>,
    /// The `Плейлисты` tab's body, which is a view of its own: it owns a
    /// windowed list, that list's scroll position and a modal dialog, none of
    /// which the Overview has. See `views/collection_playlists.rs`.
    playlists: Entity<CollectionPlaylists>,
    /// Render-local: a scroll position belongs to this instance of the view, and
    /// it is the only thing that carries the offset across a route switch.
    ///
    /// One handle, because the page has exactly one scrolling surface in every
    /// state. The Overview's length is fixed by the design — one card, at most
    /// six artists, at most four playlists — so `render-performance`'s windowing
    /// rule is not engaged: it governs lists whose length a service response
    /// decides. The three unbuilt tabs each bring windowing back with their own
    /// grid, which is why `PageContent::framed` and `windowed_crumb_page` are
    /// left in place rather than deleted.
    scroll_handle: ScrollHandle,
    /// The `Артисты` grid's own offset.
    ///
    /// A second handle rather than a second use of the first: the grid is a
    /// windowed list that scrolls *itself*, so its offset lives on the handle
    /// that list tracks, and the Overview's scrolling column keeps the one
    /// above. Both are written in exactly one place — [`Collection::reset_scroll`].
    artists_scroll: VirtualListScrollHandle,
    /// The grid's per-item size vector, memoised on the shape it describes.
    ///
    /// Not observable state: nothing but the list reads it and changing it
    /// cannot change what anything else renders, which is what makes refreshing
    /// it from `render` legal.
    artists_sizes: ItemSizes,
    /// How many row items the windowed builder was asked for on the last frame.
    ///
    /// Test-only, and a `Cell` because the builder runs behind a shared borrow.
    /// The per-frame bound is what windowing exists to deliver and nothing else
    /// can observe it.
    #[cfg(test)]
    pub(super) artists_built_rows: std::cell::Cell<usize>,
    /// The focus an open preview-row menu takes, so Escape reaches it.
    menu_focus: FocusHandle,
    /// Which preview row's context menu is open.
    ///
    /// View-owned rather than ViewModel-owned, for the reason `Liked` records:
    /// a snapshot landing or a session change has no opinion about an open
    /// menu, and a ViewModel that carried it would have to.
    menu: MenuState,
    /// The `Альбомы` grid's render-local state — its own scroll position and its
    /// item-size memo. Held here because it has to survive a frame; everything
    /// else about that tab lives in `views/collection_albums.rs`.
    albums: AlbumsGrid,
    /// Retained: both sources have to follow the session without a
    /// re-navigation, and a dropped subscription stops delivery silently.
    _session: Subscription,
}

impl Collection {
    pub fn new(
        vm: Entity<CollectionVm>,
        library: Entity<LibraryVm>,
        player: Entity<PlayerVm>,
        app: Entity<AppVm>,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = SessionVm::global(cx);

        // Loading is started from a command, never from `render`: a redraw
        // requested during the draw phase is silently discarded. Two commands,
        // because the page has two sources and neither gates the other.
        vm.update(cx, |vm, cx| vm.load(cx));
        library.update(cx, |library, cx| library.ensure_loaded(cx));

        // The transition, not every notify: `SessionVm` also carries the
        // playback limit, and recording one after an activation notifies this
        // observer too. Reloading there would refetch on a click.
        let mut was_signed_in = session.read(cx).is_authenticated();
        let subscription = cx.observe(&session, {
            let vm = vm.clone();
            let library = library.clone();

            move |this: &mut Self, session, cx| {
                let signed_in = session.read(cx).is_authenticated();
                if signed_in == was_signed_in {
                    return;
                }
                was_signed_in = signed_in;

                if signed_in {
                    vm.update(cx, |vm, cx| vm.load(cx));
                    library.update(cx, |library, cx| library.ensure_loaded(cx));
                } else {
                    vm.update(cx, |vm, cx| vm.clear(cx));
                    library.update(cx, |library, cx| library.clear(cx));
                }

                // The body about to render is a different body, so the previous
                // offset describes nothing.
                this.reset_scroll(cx);
            }
        });

        let playlists = cx.new(|cx| {
            CollectionPlaylists::new(library.clone(), app.clone(), vm.clone(), player.clone(), cx)
        });

        Self {
            vm,
            library,
            player,
            app,
            playlists,
            scroll_handle: ScrollHandle::new(),
            artists_scroll: VirtualListScrollHandle::new(),
            artists_sizes: ItemSizes::default(),
            menu_focus: cx.focus_handle(),
            menu: MenuState::default(),
            #[cfg(test)]
            artists_built_rows: std::cell::Cell::new(0),
            albums: AlbumsGrid::new(),
            _session: subscription,
        }
    }

    fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.select_tab(tab, cx));

        // From a command, never from `render`: a redraw requested during the
        // draw phase is discarded. Selecting a tab that reads the collection is
        // what asks for it, and the load is idempotent — `ensure_loaded`
        // returns without a request once the snapshot is loading or loaded — so
        // a tab pressed twice issues one load and an anonymous session issues
        // none at all.
        if tab.reads_library() {
            self.library
                .update(cx, |library, cx| library.ensure_loaded(cx));
        }

        // A new tab starts at the top; the previous tab's offset means nothing
        // here. A `Показать все` goes through this same command, which is what
        // makes it indistinguishable from a tab press downstream.
        self.reset_scroll(cx);
    }

    /// Send the body back to the top.
    ///
    /// The only place the offset is written, so no metadata batch and no unlike
    /// can move the page — the callers are a tab switch, a session change and a
    /// retry, which are exactly the cases where the previous offset means
    /// nothing.
    fn reset_scroll(&mut self, cx: &mut Context<Self>) {
        self.scroll_handle.set_offset(Point::default());
        // Each grid scrolls itself, so each has an offset of its own — and this
        // stays their only writer, which is what keeps a summary arriving and a
        // cover landing from moving any of them.
        self.artists_scroll.set_offset(Point::default());
        self.albums.reset_scroll();
        self.playlists
            .update(cx, |playlists, _| playlists.reset_scroll());
    }

    /// Command: load the account's collection again after a failure, and send
    /// the body back to the top.
    ///
    /// Named because four failure states offer it — the Overview's shelf and
    /// the three grids, which are built in other files and cannot reach this
    /// view's fields. One command recovers any of them, and the body returns to
    /// the top because the grid about to render is a different one.
    pub(crate) fn retry_library(&mut self, cx: &mut Context<Self>) {
        self.library.update(cx, |library, cx| library.retry(cx));
        self.reset_scroll(cx);
    }

    /// Navigate to the liked tracks.
    ///
    /// Named because two separate regions call it — the card's cover and its
    /// text column — and neither is an ancestor of the actions (`design.md`
    /// decision 6). The preview rows no longer call it: a `TrackRow` activates
    /// by playing, exactly as it does on the Liked screen.
    fn open_liked(&mut self, cx: &mut Context<Self>) {
        self.app
            .update(cx, |app, cx| app.navigate(Route::Liked, cx));
    }

    /// Command: a preview row's `⋯` was pressed, which is a toggle.
    ///
    /// Takes the window because opening moves focus to the popup: Escape is
    /// dispatched from the focused element outwards, and a row nested in the
    /// card is not on that path otherwise.
    fn toggle_menu(&mut self, row: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.menu_focus.clone();
        if self.menu.toggle_focused(row, &focus, window, cx) {
            cx.notify();
        }
    }

    /// Command: close this row's menu, for a press outside it or an Escape.
    fn close_menu(&mut self, row: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_row(row, window, cx) {
            cx.notify();
        }
    }

    /// Command: close the open menu because one of its items was chosen.
    ///
    /// Not [`Self::close_menu`]: that one stamps the row so its own trigger does
    /// not reopen what the press dismissed, and an item is not that press.
    fn close_menu_after_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_after_action(window, cx) {
            cx.notify();
        }
    }

    /// Which preview row's menu is open, for the test that asserts one at a time.
    #[cfg(test)]
    pub(crate) fn open_menu_row(&self) -> Option<SharedString> {
        self.menu.open_row().cloned()
    }

    /// Move the body's offset, so a test can prove a reset happened.
    #[cfg(test)]
    pub(crate) fn scroll_to_for_test(&self, offset: Point<Pixels>) {
        self.scroll_handle.set_offset(offset);
    }

    /// The body's current offset.
    #[cfg(test)]
    pub(crate) fn offset_for_test(&self) -> Point<Pixels> {
        self.scroll_handle.offset()
    }

    /// Move the `Артисты` grid's offset, so a test can prove a reset happened.
    #[cfg(test)]
    pub(crate) fn scroll_grid_to_for_test(&self, offset: Point<Pixels>) {
        self.artists_scroll.set_offset(offset);
    }

    /// The grid's current offset.
    #[cfg(test)]
    pub(crate) fn grid_offset_for_test(&self) -> Point<Pixels> {
        self.artists_scroll.offset()
    }

    /// How many row items the grid's windowed builder was asked for last frame.
    #[cfg(test)]
    pub(crate) fn built_rows(&self) -> usize {
        self.artists_built_rows.get()
    }

    /// How many row items the `Альбомы` grid's windowed builder was asked to
    /// build on the last frame — the window bound, which nothing else can see.
    #[cfg(test)]
    pub(crate) fn albums_built_rows(&self) -> usize {
        self.albums.built_rows()
    }

    /// The `Альбомы` grid's own offset. A second handle, because a windowed list
    /// scrolls itself.
    #[cfg(test)]
    pub(crate) fn albums_offset_for_test(&self) -> Point<Pixels> {
        self.albums.offset()
    }

    #[cfg(test)]
    pub(crate) fn albums_scroll_to_for_test(&self, offset: Point<Pixels>) {
        self.albums.scroll_to(offset);
    }
}

/// Everything the Overview draws, read once in `render`.
///
/// Read in one place because reading *is* the subscription: gathering it here
/// keeps the set of entities this view repaints for visible in one screenful,
/// and lets every builder below take plain data instead of borrowing the view
/// while it also needs `cx` to build listeners.
struct Overview {
    /// The navigator a playlist card activates. Carried here rather than fetched
    /// from the view inside a builder: `render` is already a `&mut` borrow of
    /// the view, and reading its own entity underneath that borrow panics.
    app: Entity<AppVm>,
    /// The player the preview rows activate and their menus queue into. Carried
    /// for the same reason `app` is.
    player: Entity<PlayerVm>,
    likes: TrackIdSet,
    preview: Vec<TrackSummary>,
    /// Which preview row's menu is open, and the focus it takes. Copied out of
    /// the view because the card is built by free functions that are handed a
    /// context, not the view.
    menu: MenuState,
    menu_focus: FocusHandle,
    artists: HydrationState<ArtistSummary>,
    playlists: HydrationState<PlaylistSummary>,
}

impl Render for Collection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Every read here is a subscription: a command's notify repaints this
        // page, and so do a session change, a snapshot landing and a like
        // toggled anywhere in the app.
        let tab = self.vm.read(cx).tab();
        let signed_in = SessionVm::global(cx).read(cx).is_authenticated();
        let header = PageHeader::new(TITLE).beside(tabs(tab, cx));

        // The one place a tab body other than the Overview's is chosen. Each of
        // the tabs that fills a placeholder owns its own file, so concurrent
        // changes cannot collide over this one.
        if tab == CollectionTab::Albums {
            return collection_albums::albums_page(
                header,
                signed_in,
                &mut self.albums,
                &self.library,
                EntityCardWiring {
                    vm: self.vm.clone(),
                    player: self.player.clone(),
                    app: self.app.clone(),
                    view: cx.entity(),
                    menu: self.menu.clone(),
                    menu_focus: self.menu_focus.clone(),
                    pending: self.vm.read(cx).playing(),
                },
                &self.scroll_handle,
                window,
                cx,
            );
        }

        let overview = Overview {
            app: self.app.clone(),
            player: self.player.clone(),
            likes: LikesVm::global(cx).read(cx).liked().clone(),
            preview: self.vm.read(cx).preview(cx),
            menu: self.menu.clone(),
            menu_focus: self.menu_focus.clone(),
            artists: self.library.read(cx).artists().clone(),
            playlists: self.library.read(cx).own_playlists().clone(),
        };

        // The `Артисты` tab's dispatch, decided here for the same reason
        // `Альбомы`'s and `Плейлисты`'s are, and after the Overview's read
        // because its body is drawn from `overview.artists`: the choice is not
        // only *what* to draw but which framing form the page takes: a windowed
        // grid scrolls itself, and GPUI's scroll listener is bubble-phase with
        // no stop, so nesting it in the scrolling column below would apply one
        // wheel delta twice.
        if tab == CollectionTab::Artists {
            let state = collection_artists::state(signed_in, &overview.artists);
            let columns = collection_artists::columns(window);

            let content = if state == ArtistsGridState::Grid {
                let rows = collection_artists::rows(&overview.artists, columns);
                let (leading, rest, row) = collection_artists::row_heights(rows.len());
                let sizes = self.artists_sizes.get(&[leading], rest, row, &[]);

                PageContent::framed("collection-body", &self.artists_scroll).child(
                    collection_artists::grid(cx.entity(), &self.artists_scroll, sizes, rows),
                )
            } else {
                // The four states are each a fixed amount of content, so they
                // take the ordinary scrolling column. The invitation is the
                // route's own, shared verbatim with the Overview's.
                let body = if state == ArtistsGridState::Anonymous {
                    sign_in_invitation(&theme::tokens(cx), cx)
                } else {
                    collection_artists::fixed(state, columns, cx)
                };

                PageContent::new("collection-body", &self.scroll_handle).child(body)
            };

            return PageContainer::new()
                .child(header)
                .child(content)
                .into_any_element();
        }

        // The card's state is decided from the *window*, not from a measured
        // card: GPUI resolves layout after `render` returns, so a measurement
        // would land one frame late and every resize would draw the previous
        // state once. The card spans the body's content box, so
        // `body_content_width` — the same width every Collection grid derives
        // its columns from — is the card's width.
        let card_layout = liked_card_layout(f32::from(crate::body_content_width(
            window.viewport_size().width,
        )));

        let content = match tab {
            // `Плейлисты` windows its grid, so it takes the **framing** form for
            // the reason the `Артисты` grid above does.
            CollectionTab::Playlists => {
                let list_scroll = self.playlists.read(cx).list_scroll().clone();
                PageContent::framed("collection-body", &list_scroll).child(self.playlists.clone())
            }
            .into_any_element(),
            _ => PageContent::new("collection-body", &self.scroll_handle)
                .children(body(tab, signed_in, &overview, card_layout, cx))
                .into_any_element(),
        };

        PageContainer::new()
            .child(header)
            .child(content)
            .into_any_element()
    }
}

/// The tab row, drawn in the header band rather than in the scroll area.
///
/// The tabs are fixed because the header is a *sibling* of the scroll area, not
/// because anything is pinned: GPUI has no `position: sticky` and no z-index, so
/// this is the whole mechanism and there is no other one available.
fn tabs(tab: CollectionTab, cx: &mut Context<Collection>) -> impl IntoElement + use<> {
    let tokens = theme::tokens(cx);

    // The pill's height, from `Tab Обзор` (`jBIDg`): 30, which is `[7, 12]`
    // around a 13/1.2 label. Pinned rather than derived, because the label
    // draws at the scale's 1.35 line-height, and `py(SPACE_XS)` around that
    // came to 32 — two taller than the design, and enough to push the header
    // band past the 54 every other screen has.
    const TAB_HEIGHT: Pixels = px(30.);

    h_flex().flex_none().items_center().gap(px(4.)).children(
        CollectionTab::ALL.iter().copied().map(|candidate| {
            let active = candidate == tab;

            h_flex()
                .id(ElementId::Name(SharedString::from(candidate.label())))
                .flex_none()
                .items_center()
                .h(TAB_HEIGHT)
                .px(px(12.))
                .rounded(theme::RADIUS_M)
                // Active is a filled pill, not only a darker label — the same
                // reasoning the nav rail records.
                .bg(if active {
                    tokens.surface_raise
                } else {
                    tokens.transparent
                })
                .when(!active, |this| {
                    this.hover(|this| this.bg(tokens.hover_overlay))
                })
                .cursor_pointer()
                .type_scale(if active {
                    theme::TEXT_BODY_STRONG
                } else {
                    theme::TEXT_BODY
                })
                .text_color(if active {
                    tokens.text_primary
                } else {
                    tokens.text_secondary
                })
                .debug_selector(move || candidate.label().to_string())
                .child(candidate.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_tab(candidate, cx);
                }))
        }),
    )
}

/// The selected tab's body.
fn body(
    tab: CollectionTab,
    signed_in: bool,
    overview: &Overview,
    card_layout: LikedCardLayout,
    cx: &mut Context<Collection>,
) -> Vec<AnyElement> {
    let tokens = theme::tokens(cx);

    if tab.requires_account() && !signed_in {
        // Removal, not a disabled body: the account-bound content is absent and
        // an invitation with a route into sign-in takes its place. No card, no
        // shelf, and no request of any kind was issued to draw this.
        return vec![sign_in_invitation(&tokens, cx)];
    }

    // Two sources, two states, and no shared spinner: the card follows
    // `LikesVm`, the shelves follow `LibraryVm`, and neither gates the other. A
    // snapshot failure must not blank a perfectly good Liked card, which is
    // exactly what one page-level `is_loading` would do.
    let mut children = vec![liked_card(overview, card_layout, &tokens, cx)];
    children.extend(artists_section(&overview.artists, &tokens, cx));
    children.extend(playlists_section(
        &overview.playlists,
        &overview.app,
        &tokens,
        cx,
    ));
    children
}

// --- The Liked card --------------------------------------------------------

/// `Liked Card` on `WkRkf`: the cover, the title block, the actions and the
/// two-column preview.
fn liked_card(
    overview: &Overview,
    layout: LikedCardLayout,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
) -> AnyElement {
    if overview.likes.has_failed() {
        // `cloud-off` and a retry (design §12.4). The icon and the action are
        // what separate this from an empty library; the wording alone never was
        // enough.
        return card_frame(tokens, layout)
            .child(
                EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
                    .detail(CONNECTION_HINT)
                    .action(
                        PillButton::primary("collection-retry", RETRY).on_click(cx.listener(
                            |this, _, _, cx| {
                                // One command, which asks the liked set to load
                                // again — `ensure_loaded` is the retry too, since a
                                // previous failure is not sticky — and drops the
                                // marks on ids that were asked about and never
                                // answered, so the preview asks again with them.
                                this.vm.update(cx, |vm, cx| vm.retry(cx));
                                // A retry loads the set again, so the offset the
                                // failure was scrolled to means nothing.
                                this.reset_scroll(cx);
                            },
                        )),
                    ),
            )
            .into_any_element();
    }

    let cover = px(layout.cover_size());

    let Some(count) = overview.likes.count() else {
        // Loading, in the shape the card will take: the cover block and the
        // three text bars beside it. `ui::SkeletonList` is not used — it draws
        // rows, and this is not a list.
        //
        // Its own row, not the frame's: the frame is a column in two of the
        // three states, and the loading block is a row in all three.
        return card_frame(tokens, layout)
            .child(
                h_flex()
                    .items_center()
                    .gap(theme::SPACE_L)
                    .child(Skeleton::block(cover, cover, theme::RADIUS_L))
                    .child(
                        v_flex()
                            .gap(theme::SPACE_XS)
                            .child(Skeleton::bar(px(60.), px(11.)))
                            .child(Skeleton::bar(px(180.), px(26.)))
                            .child(Skeleton::bar(px(90.), px(12.))),
                    ),
            )
            .into_any_element();
    };

    let ids = overview.likes.shared_ids();

    card_frame(tokens, layout)
        .child(info_block(count, &ids, layout, tokens, cx))
        // `Liked Preview` (`i7SPh`). A *sibling* of the info block: beside it on
        // the wide card's row, beneath it on the two stacked states.
        .when(!overview.preview.is_empty(), |this| {
            this.child(preview_columns(overview, layout, cx))
        })
        .into_any_element()
}

/// `Liked Info Block`: the cover and the text column that names the playlist.
///
/// One element in all three states, because the board keeps it one: what the
/// state decides is the cover's size, the title's scale, and whether the block
/// is `flex_none` beside a preview or the card's full width above one.
fn info_block(
    count: usize,
    ids: &Rc<[String]>,
    layout: LikedCardLayout,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
) -> impl IntoElement + use<> {
    let cover = px(layout.cover_size());

    h_flex()
        .items_center()
        .gap(theme::SPACE_L)
        .map(|this| {
            if layout.is_row() {
                // Wide: the block is its designed width and no more, so the
                // preview beside it takes every remaining pixel.
                this.flex_none()
            } else {
                // Stacked: the block is the card's whole width, with the preview
                // on the row below.
                this.w_full()
            }
        })
        .child(
            // The activate target is the cover and the text column, never the
            // card itself: GPUI's click listeners are bubble-phase with no
            // automatic stop, so a play pill nested inside a clickable card
            // would fire both handlers on one press. The actions row below is a
            // *sibling* of both regions, which is what makes
            // `cx.stop_propagation()` unnecessary — they do not overlap
            // (`design.md` decision 6, and the rule `ui::TrackRow` writes down
            // at `track_row.rs:444-448`).
            div()
                .id("collection-liked-cover")
                .debug_selector(|| "collection-liked-cover".to_string())
                .flex_none()
                .size(cover)
                .rounded(theme::RADIUS_L)
                .bg(tokens.accent)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(
                    svg()
                        .path(AppIcon::HeartFilled.path())
                        .size(px(layout.glyph_size()))
                        // `svg()` keeps only the alpha channel, so the glyph
                        // takes its colour from this element — and `accent` is
                        // theme-independent, so its foreground has to be too.
                        .text_color(theme::Tokens::light().text_primary),
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_liked(cx))),
        )
        .child(
            // `Liked Info` (`OkvHp`): the design's 349 px column on the wide
            // card, where the preview beside it is what takes the rest; an equal
            // share of the block on the two stacked states, where the board
            // draws it `fill_container`.
            v_flex()
                .map(|this| {
                    if layout.is_row() {
                        this.flex_none().w(CARD_INFO_WIDTH)
                    } else {
                        this.flex_1()
                    }
                })
                .min_w_0()
                .gap(theme::SPACE_M)
                .child(
                    v_flex()
                        .id("collection-liked-title")
                        .gap(theme::SPACE_XS)
                        .cursor_pointer()
                        .child(
                            div()
                                .type_scale(theme::TEXT_MICRO)
                                .text_color(tokens.text_tertiary)
                                .child(KICKER),
                        )
                        .child(
                            div()
                                // The one thing the compact state changes about
                                // the text: 20/700 under a 72 px cover, where
                                // the other two draw the hero scale.
                                .type_scale(match layout.title() {
                                    LikedCardTitle::Hero => theme::TEXT_HERO,
                                    LikedCardTitle::Compact => theme::TEXT_HERO_COMPACT,
                                })
                                .text_color(tokens.text_primary)
                                .child(CARD_TITLE),
                        )
                        .child(
                            // The count, and nothing else. The design's meta
                            // line also states a total duration — the sum over
                            // the *whole* liked set, where this card hydrates
                            // six tracks. Summing six and labelling it the total
                            // would be false, and hydrating 1370 to draw six is
                            // the Liked screen's job, so it is omitted with no
                            // separator, ellipsis or reserved width standing in
                            // for it (`design.md` decision 5).
                            //
                            // The number is the id list's length, so it is right
                            // on the frame the ids land and does not climb as
                            // the preview arrives.
                            div()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_secondary)
                                .child(track_count(count)),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_liked(cx))),
                )
                // Absent, not dimmed, when there is nothing to play.
                .when(!ids.is_empty(), |this| {
                    this.child(card_actions(ids, tokens, cx))
                }),
        )
}

/// The card's own surface: a flat `bg-sunken` fill, and — for the reason
/// [`liked_card`] records — no click handler of its own.
///
/// The direction is the state's: one row on the wide card, where the preview
/// sits beside the info block, and a column on the other two, where it sits
/// beneath it.
fn card_frame(tokens: &theme::Tokens, layout: LikedCardLayout) -> Div {
    let frame = div()
        .w_full()
        .flex()
        .p(theme::SPACE_L)
        .gap(theme::SPACE_L)
        .rounded(theme::RADIUS_XL)
        .bg(tokens.bg_sunken);

    if layout.is_row() {
        // Everything on the wide card — cover, info column, preview — is
        // vertically centred, as `Liked Card` (`sr4RS`) draws it: the preview's
        // six rows set the height, and the shorter cover and text sit in the
        // middle of it.
        frame.flex_row().items_center()
    } else {
        frame.flex_col().items_start()
    }
}

/// `Слушать` and shuffle, siblings of every clickable region on the card.
fn card_actions(
    ids: &Rc<[String]>,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
) -> impl IntoElement + use<> {
    let play_ids = Rc::clone(ids);
    let shuffle_ids = Rc::clone(ids);

    h_flex()
        .flex_none()
        .items_center()
        .gap(theme::SPACE_S)
        .child(
            h_flex()
                .id("collection-liked-play")
                .debug_selector(|| "collection-liked-play".to_string())
                .flex_none()
                .items_center()
                .gap(theme::SPACE_XS)
                .px(px(15.))
                .py(px(8.))
                .rounded(PILL_RADIUS)
                .bg(tokens.accent)
                .cursor_pointer()
                .hover(|this| this.opacity(0.9))
                .child(
                    svg()
                        .path(AppIcon::Play.path())
                        .size(px(13.))
                        .flex_none()
                        .text_color(theme::Tokens::light().text_primary),
                )
                .child(
                    div()
                        .type_scale(theme::TEXT_BODY_STRONG)
                        .text_color(theme::Tokens::light().text_primary)
                        .child(PLAY),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    // A refcount bump: `cx.listener` hands back an `Fn`, so the
                    // handle cannot be moved out of the closure — but cloning an
                    // `Rc` is not copying a list.
                    let ids = Rc::clone(&play_ids);
                    this.player
                        .update(cx, |player, cx| player.play_queue(ids, 0, cx));
                })),
        )
        .child(
            div()
                .id("collection-liked-shuffle")
                .debug_selector(|| "collection-liked-shuffle".to_string())
                .flex_none()
                .size(SHUFFLE_SIZE)
                .rounded_full()
                .bg(tokens.bg_surface)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|this| this.opacity(0.9))
                .child(
                    svg()
                        .path(AppIcon::Shuffle.path())
                        .size(px(14.))
                        .flex_none()
                        .text_color(tokens.text_secondary),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    // An action, not a mode: `player-shuffle` deliberately makes
                    // shuffle a way of starting a queue rather than a state the
                    // transport carries.
                    let ids = Rc::clone(&shuffle_ids);
                    this.player
                        .update(cx, |player, cx| player.play_queue_shuffled(ids, cx));
                })),
        )
}

/// The 2×3 preview of the first six liked tracks, as real rows.
///
/// Not mini rows of its own: these are `ui::TrackRow`s wired exactly as the
/// Liked screen wires them — activation plays the liked queue from this row, the
/// heart routes to `LikesVm`, and the `⋯` opens the shared track menu — so the
/// preview and the screen it previews cannot offer different things.
///
/// No placeholder row is drawn for a missing sixth: the derive stops at the
/// first id whose metadata has not landed, and a shorter preview is what that
/// looks like.
fn preview_columns(
    overview: &Overview,
    layout: LikedCardLayout,
    cx: &mut Context<Collection>,
) -> AnyElement {
    // The whole liked set, not the six that are drawn: a preview row starts the
    // same queue the card's `Слушать` does, from its own place in it.
    let ids = overview.likes.shared_ids();

    if layout.preview_columns() == 1 {
        // Compact: one column, all six rows stacked. A 54 px row with a cover
        // and a trailing control has no room to be halved at this width.
        return v_flex()
            .w_full()
            .gap(theme::SPACE_S)
            .children(
                overview
                    .preview
                    .iter()
                    .enumerate()
                    .map(|(index, track)| preview_row(track, index, &ids, overview, cx))
                    .collect::<Vec<_>>(),
            )
            .into_any_element();
    }

    h_flex()
        // A share of the card, not a designed width. A `TrackRow` is 54 px tall
        // with a 40 px cover and a trailing control, so each column takes an
        // equal part of what is left — of the card beside the info block on the
        // wide state, of the whole card on the medium one.
        .map(|this| {
            if layout.is_row() {
                this.flex_1().min_w_0()
            } else {
                this.w_full()
            }
        })
        .items_start()
        .gap(theme::SPACE_L)
        .children(
            overview
                .preview
                .chunks(PREVIEW_COLUMN_ROWS)
                .enumerate()
                .map(|(column, rows)| {
                    v_flex().flex_1().min_w_0().gap(theme::SPACE_XS).children(
                        rows.iter()
                            .enumerate()
                            .map(|(row, track)| {
                                // The preview is `take(6).map_while(..)` over
                                // the id list, so a row's place in the preview
                                // *is* its place in the liked ids.
                                let index = column * PREVIEW_COLUMN_ROWS + row;
                                preview_row(track, index, &ids, overview, cx)
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
        )
        .into_any_element()
}

/// One preview row: a `ui::TrackRow` with every control the Liked screen gives
/// it.
fn preview_row(
    track: &TrackSummary,
    index: usize,
    ids: &Rc<[String]>,
    overview: &Overview,
    cx: &mut Context<Collection>,
) -> AnyElement {
    let row_id = SharedString::from(format!("collection-preview-{}", track.id));
    // Every row here is a liked track the user is signed in to have liked, so
    // the menu's like pair is offered under exactly the condition the heart is.
    let menu = track_menu_items(
        &row_id,
        track,
        TrackMenuContext {
            likeable: true,
            dislikeable: dislikeable(cx),
            player: &overview.player,
            app: Some(&overview.app),
        },
    );
    let like_id = track.id.clone();
    let queue = Rc::clone(ids);
    let menu_row = row_id.clone();
    let dismiss_row = row_id.clone();

    TrackRow::new(row_id.clone(), track.title.clone())
        .artist(track.artists.clone())
        .duration(track.duration)
        // `Row` (100×100) covers the 40 px box at 2×.
        .cover(
            track
                .cover_uri
                .as_deref()
                .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
        )
        // By construction: the preview is derived from the liked ids, so the
        // outlined heart appears nowhere in it.
        .liked(true)
        // The whole liked list follows, exactly as the card's `Слушать` starts
        // it — from this row's index rather than from zero.
        .on_activate(cx.listener(move |this, _, _, cx| {
            // A refcount bump: `cx.listener` hands back an `Fn`, so the handle
            // cannot be moved out of the closure.
            let ids = Rc::clone(&queue);
            this.player
                .update(cx, |player, cx| player.play_queue(ids, index, cx));
        }))
        // The heart is not this page's command. `LikesVm` owns the answer to
        // "is this liked" for the whole app, so the toggle goes there and the
        // preview re-derives when the event comes back.
        .on_trailing_click(cx.listener(move |_, _, _, cx| {
            let id = like_id.clone();
            LikesVm::global(cx).update(cx, |likes, cx| likes.toggle(&id, cx));
        }))
        .menu(menu)
        .menu_open(overview.menu.is_open(&row_id))
        .menu_focus(overview.menu_focus.clone())
        .on_menu(cx.listener(move |this, _, window, cx| {
            this.toggle_menu(menu_row.clone(), window, cx);
        }))
        // A press outside the popup closes it and is swallowed there, so it does
        // not also activate the row it landed on. Not `cx.listener`: a dismissal
        // carries no click event.
        .on_menu_dismiss({
            let view = cx.entity();
            move |window, cx| {
                view.update(cx, |this, cx| this.close_menu(&dismiss_row, window, cx));
            }
        })
        // Choosing an action ends the menu, which is what every popup does and
        // what a user who has just acted expects to see.
        .on_menu_activated({
            let view = cx.entity();
            move |window, cx| {
                view.update(cx, |this, cx| this.close_menu_after_action(window, cx));
            }
        })
        .into_any_element()
}

// --- The two shelves -------------------------------------------------------

/// `Любимые исполнители`: at most six round cards, in the snapshot's order.
///
/// The cards are not controls. There is no artist screen to open, so — following
/// `ShelfCard`'s own rule — `ui::ArtistCard` offers no activation, draws no
/// pointer cursor and answers no hover.
fn artists_section(
    artists: &HydrationState<ArtistSummary>,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
) -> Option<AnyElement> {
    let row = shelf_row(
        artists,
        ARTIST_COVER,
        ARTIST_RADIUS,
        ARTIST_SHELF_MAX,
        tokens,
        cx,
        |items| {
            h_flex()
                .w_full()
                .items_start()
                .gap(theme::SPACE_L)
                .children(items.iter().take(ARTIST_SHELF_MAX).map(artist_card))
                .into_any_element()
        },
    )?;

    Some(section(
        "collection-artists",
        ARTISTS_TITLE,
        CollectionTab::Artists,
        tokens,
        cx,
        row,
    ))
}

fn artist_card(artist: &ArtistSummary) -> impl IntoElement + use<> {
    // The card's own 142 and the circle's 88 are both `ui::ArtistCard`'s
    // defaults, so this shelf states neither.
    ArtistCard::new(
        ElementId::Name(SharedString::from(format!("artist-{}", artist.id))),
        artist.name.clone(),
    )
    .cover(
        artist
            .cover_uri
            .as_deref()
            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Artist)),
    )
}

/// `Мои плейлисты`: at most four cards, in service order.
///
/// No `Создать плейлист` card. This change has no create command — the endpoint,
/// the dialog and the provisional card are `collection-playlists-tab`'s — and a
/// card that opens nothing is the promise this codebase refuses to make
/// (`design.md` decision 10).
fn playlists_section(
    playlists: &HydrationState<PlaylistSummary>,
    app: &Entity<AppVm>,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
) -> Option<AnyElement> {
    let row = shelf_row(
        playlists,
        PLAYLIST_CARD,
        theme::RADIUS_L,
        PLAYLIST_SHELF_MAX,
        tokens,
        cx,
        |items| {
            h_flex()
                .w_full()
                .items_start()
                .gap(theme::SPACE_L)
                .children(
                    items
                        .iter()
                        .take(PLAYLIST_SHELF_MAX)
                        .map(|playlist| playlist_card(playlist, app)),
                )
                .into_any_element()
        },
    )?;

    Some(section(
        "collection-playlists",
        PLAYLISTS_TITLE,
        CollectionTab::Playlists,
        tokens,
        cx,
        row,
    ))
}

fn playlist_card(playlist: &PlaylistSummary, app: &Entity<AppVm>) -> impl IntoElement + use<> {
    let context = playlist.context;
    let ContextRef::Playlist { uid, kind } = context else {
        // `own_playlists` holds playlists by construction, so an album here
        // would be a defect in the snapshot rather than a state: it draws an
        // inert card rather than navigating somewhere wrong.
        return ShelfCard::new("playlist-unknown", playlist.title.clone()).width(PLAYLIST_CARD);
    };

    let app = app.clone();

    ShelfCard::new(
        ElementId::Name(SharedString::from(format!("playlist-{uid}-{kind}"))),
        playlist.title.clone(),
    )
    .width(PLAYLIST_CARD)
    .subtitle(
        playlist
            .track_count
            .map(|count| track_count(count as usize)),
    )
    .cover(
        playlist
            .cover_uri
            .as_deref()
            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
    )
    // Navigation only: opening a playlist leaves the transport exactly where it
    // was.
    .on_activate(move |_, _, cx| {
        app.update(cx, |app, cx| app.navigate(Route::Context(context), cx));
    })
}

/// One shelf's row, or `None` when the section is omitted entirely.
///
/// A section is omitted only when its part is **loaded** and names nothing:
/// that is "this account likes no artist", which is not worth a header over an
/// empty row. A part still loading draws its skeleton and a failed one draws its
/// retry; a *partially* hydrated part is neither, because `HydrationState`
/// distinguishes "the snapshot failed" from "one of the ids did not resolve" and
/// only the first is a state the user can retry into.
fn shelf_row<T: Hydrated>(
    part: &HydrationState<T>,
    block: Pixels,
    radius: Pixels,
    skeletons: usize,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
    row: impl FnOnce(&[T]) -> AnyElement,
) -> Option<AnyElement> {
    if part.has_failed() {
        return Some(
            v_flex()
                .w_full()
                .items_start()
                .gap(theme::SPACE_S)
                .child(
                    div()
                        .type_scale(theme::TEXT_BODY_MEDIUM)
                        .text_color(tokens.text_primary)
                        .child(SHELF_FAILED),
                )
                .child(
                    BorderedButton::new("collection-shelf-retry", RETRY)
                        .on_click(cx.listener(|this, _, _, cx| this.retry_library(cx))),
                )
                .into_any_element(),
        );
    }

    if !part.is_loaded() {
        // The shape the row will take, and only that: no sentence beside it,
        // because the skeleton already says the content is coming and says it in
        // the place the content will occupy.
        return Some(
            h_flex()
                .w_full()
                .items_start()
                .gap(theme::SPACE_L)
                .children((0..skeletons).map(|_| Skeleton::block(block, block, radius)))
                .into_any_element(),
        );
    }

    if part.keys().is_empty() {
        return None;
    }

    Some(row(part.items()))
}

/// A section header over its row: the title, and a `Показать все` that selects
/// the matching tab.
fn section(
    id: &'static str,
    title: &'static str,
    tab: CollectionTab,
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
    row: AnyElement,
) -> AnyElement {
    v_flex()
        .w_full()
        .gap(px(12.))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .type_scale(theme::TEXT_SECTION_TITLE)
                        .text_color(tokens.text_primary)
                        .child(title),
                )
                .child(
                    h_flex()
                        .id(ElementId::Name(SharedString::from(format!("{id}-all"))))
                        .debug_selector(move || format!("{id}-all"))
                        .flex_none()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .child(
                            div()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_secondary)
                                .child(SHOW_ALL),
                        )
                        .child(
                            // The design draws `chevron-right`; `arrow-right` is
                            // the shipped member of that family, already used
                            // for the same "go there" meaning.
                            svg()
                                .path(AppIcon::ArrowRight.path())
                                .size(px(13.))
                                .flex_none()
                                .text_color(tokens.text_secondary),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx))),
                ),
        )
        .child(row)
        .into_any_element()
}

/// The route's sign-in invitation, drawn wherever an account-bound body has no
/// account behind it.
///
/// One builder for every such body, so the Overview and the `Артисты` grid
/// cannot come to word or shape the invitation differently — the requirement is
/// that they are *the same* invitation, and two copies would be two places for
/// that to stop being true.
pub(super) fn sign_in_invitation(
    tokens: &theme::Tokens,
    cx: &mut Context<Collection>,
) -> AnyElement {
    v_flex()
        .w_full()
        .items_start()
        .gap(theme::SPACE_S)
        .child(
            div()
                .type_scale(theme::TEXT_BODY_MEDIUM)
                .text_color(tokens.text_primary)
                .child(ANONYMOUS_TITLE),
        )
        .child(
            BorderedButton::new("collection-sign-in", SIGN_IN).on_click(cx.listener(
                |_, _, _, cx| {
                    SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
                },
            )),
        )
        .into_any_element()
}

#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    KICKER,
    CARD_TITLE,
    PLAY,
    ARTISTS_TITLE,
    PLAYLISTS_TITLE,
    SHOW_ALL,
    FAILED_TITLE,
    SHELF_FAILED,
    CONNECTION_HINT,
    RETRY,
    ANONYMOUS_TITLE,
    SIGN_IN,
    // The `Артисты` tab's own three lines, listed here so the route's existing
    // copy inventory covers the body it dispatches to.
    collection_artists::FAILED_TITLE,
    collection_artists::EMPTY_TITLE,
    collection_artists::EMPTY_DETAIL,
];

impl MenuHost for Collection {
    fn menu_state(&mut self) -> &mut MenuState {
        &mut self.menu
    }
}
