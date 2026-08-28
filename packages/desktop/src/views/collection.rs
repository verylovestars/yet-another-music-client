use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Render, ScrollHandle, SharedString, Size, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px, size, svg,
};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_GAP, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton, TRACK_ROW_HEIGHT,
    TrackRow, TypeScaleExt as _, theme,
};
use ymapi::CoverSize;

use super::{route_page, windowed_route_page};
use crate::copy::RETRY;
use crate::features::SearchBar;
use crate::model::{CollectionTab, LibraryState, track_count};
use crate::viewmodel::{CollectionVm, PlayerVm, SessionVm};

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Коллекция";

/// Toolbar copy (§5).
const PLAY_ALL: &str = "Слушать всё";

/// Copy this change adds beyond the design, recorded in its `design.md`.
const LOADING: &str = "Загружаем треки";
const EMPTY_TITLE: &str = "В коллекции пока нет треков";
const EMPTY_DETAIL: &str = "Отмечайте треки сердечком, чтобы они появились здесь";
const FAILED_TITLE: &str = "Не удалось загрузить коллекцию";
const ANONYMOUS_TITLE: &str = "Войдите, чтобы увидеть свою коллекцию";
const SIGN_IN: &str = "Войти";
const UNIMPLEMENTED_TITLE: &str = "Раздел ещё не готов";

/// Pill radius (§5). Larger than any radius token, so it is the design's value.
const PILL_RADIUS: gpui::Pixels = px(20.);

/// The toolbar's own height, declared so the windowed list can be told it.
///
/// The tallest thing in the row is the play-all pill: padding 8 above and below
/// a 13/600 label whose line box is 13 × 1.35. That comes to 33.55, and 34 is
/// the next whole pixel — the toolbar is `items_center`, so the spare 0.45 is
/// split above and below the pill and moves nothing anyone can see. Declaring it
/// also makes the toolbar's height the same whether or not the pill is drawn,
/// which the list needs and the eye cannot tell.
const TOOLBAR_HEIGHT: Pixels = px(34.);

/// The unlike-failed line's height, declared for the same reason. `TEXT_SMALL`
/// is 12 × 1.35 = 16.2; 17 is the next whole pixel.
const NOTICE_HEIGHT: Pixels = px(17.);

pub struct Collection {
    vm: Entity<CollectionVm>,
    player: Entity<PlayerVm>,
    search: SearchBar,
    /// Render-local: a scroll position belongs to this instance of the view, and
    /// it is the only thing that carries the offset across a route switch.
    scroll_handle: ScrollHandle,
    /// The windowed list's own scroll position. A windowed list handles its own
    /// wheel events, so it cannot share the handle above — and it must not be
    /// nested inside anything that scrolls, or one notch would move two.
    ///
    /// Dereferences to `ScrollHandle`, so resetting it to the top is the same
    /// call the scrolling column takes.
    list_scroll: VirtualListScrollHandle,
    /// Item sizes for the windowed list, memoised on what they describe.
    ///
    /// One `Size` per item, so rebuilding it in `render` would be a
    /// row-count-sized allocation every frame. Not observable state: nothing but
    /// the list reads it, and changing it cannot change what anything else
    /// renders — which is why `render` may refresh it.
    item_sizes: ItemSizes,
    /// Test-only: how many row items the windowed builder was asked to build on
    /// the last frame.
    ///
    /// Not observable state — nothing reads it but a `#[gpui::test]`, and writing
    /// it cannot change what anything renders. It exists because the window
    /// bound is otherwise checkable only by eye: the whole point of windowing is
    /// that this number stays small however long the library gets, and that is
    /// exactly the kind of property that regresses silently.
    #[cfg(test)]
    built_rows: std::cell::Cell<usize>,
    /// Retained: the library has to follow the session without a re-navigation,
    /// and a dropped subscription stops delivery silently.
    _session: Subscription,
}

/// The windowed list's per-item sizes, and the shape they were built for.
///
/// `v_virtual_list` takes one `Size` per item and derives its item count from
/// the vector's length, so the vector *is* the list's structure. Keeping the
/// inputs beside it is what makes the memo checkable: if the row count or the
/// notice has not changed, the same allocation is handed back.
#[derive(Default)]
struct ItemSizes {
    rows: usize,
    notice: bool,
    sizes: Rc<Vec<Size<Pixels>>>,
}

impl ItemSizes {
    /// Sizes for `rows` track rows below the header block, sharing the previous
    /// allocation when nothing about the shape moved.
    fn get(&mut self, rows: usize, notice: bool) -> Rc<Vec<Size<Pixels>>> {
        if self.sizes.is_empty() || self.rows != rows || self.notice != notice {
            // Item 0 is the header block: the toolbar, the gap the scrolling
            // column used to draw below it, and the notice line when there is
            // one. Making it an item rather than a sibling is what keeps the
            // shipped requirement that the toolbar scrolls away with the list.
            let mut header = TOOLBAR_HEIGHT + BODY_GAP;
            if notice {
                header += NOTICE_HEIGHT;
            }

            let mut sizes = Vec::with_capacity(rows + 1);
            sizes.push(size(px(0.), header));
            sizes.extend(std::iter::repeat_n(size(px(0.), TRACK_ROW_HEIGHT), rows));

            self.rows = rows;
            self.notice = notice;
            self.sizes = Rc::new(sizes);
        }

        Rc::clone(&self.sizes)
    }
}

impl Collection {
    pub fn new(
        vm: Entity<CollectionVm>,
        player: Entity<PlayerVm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = SessionVm::global(cx);

        // Loading is started from a command, never from `render`: a redraw
        // requested during the draw phase is silently discarded.
        vm.update(cx, |vm, cx| vm.load_tracks(cx));

        // The session is the only thing that decides whether there is a library
        // at all, so a change in it reloads or clears — in place, with no
        // navigation. The view caches nothing; it forwards to a command.
        let subscription = cx.observe(&session, {
            let vm = vm.clone();
            move |this: &mut Self, session, cx| {
                let signed_in = session.read(cx).is_authenticated();

                vm.update(cx, |vm, cx| {
                    if signed_in {
                        vm.load_tracks(cx);
                    } else {
                        vm.clear(cx);
                    }
                });

                // The list about to render is a different list, so the old
                // offset describes nothing. `collection-library` requires this
                // ("Reloading the list returns to the top"), and it stopped
                // being automatic when the offset moved onto a handle the view
                // owns: element state used to be dropped with the shrinking
                // list and take the offset with it, but a handle survives.
                this.reset_scroll();
            }
        });

        Self {
            vm,
            search: SearchBar::new(player.clone(), window, cx),
            player,
            scroll_handle: ScrollHandle::new(),
            list_scroll: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            #[cfg(test)]
            built_rows: std::cell::Cell::new(0),
            _session: subscription,
        }
    }

    /// Move the windowed list's offset, so a test can prove a reset happened.
    #[cfg(test)]
    pub(crate) fn scroll_to_for_test(&self, offset: Point<Pixels>) {
        self.list_scroll.set_offset(offset);
    }

    /// The windowed list's current offset.
    #[cfg(test)]
    pub(crate) fn list_offset_for_test(&self) -> Point<Pixels> {
        self.list_scroll.offset()
    }

    /// How many row items the windowed builder was asked for on the last frame.
    #[cfg(test)]
    pub(crate) fn built_rows(&self) -> usize {
        self.built_rows.get()
    }

    /// Move keyboard focus into this route's search field.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.focus(window, cx);
    }

    fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.select_tab(tab, cx));

        // A new tab starts at the top; the previous tab's offset means nothing
        // here.
        self.reset_scroll();
    }

    /// Send both bodies back to the top.
    ///
    /// Both handles, because which one is in force depends on what is rendering,
    /// and resetting the idle one costs a `Point` write. This is the only place
    /// either offset is written, so no metadata batch and no unlike can move the
    /// list — the three callers are a tab switch, a session change and a retry,
    /// which are exactly the cases where the previous offset means nothing.
    fn reset_scroll(&mut self) {
        self.scroll_handle.set_offset(Point::default());
        self.list_scroll.set_offset(Point::default());
    }
}

impl Render for Collection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Both reads are subscriptions: a command's notify repaints this page,
        // and so does a session change.
        let (tab, library, notice) = {
            let vm = self.vm.read(cx);
            (vm.tab(), vm.library().clone(), vm.notice())
        };
        let signed_in = SessionVm::global(cx).read(cx).is_authenticated();

        // Only the loaded, non-empty tracks list is windowed, because it is the
        // only body here whose length a service response decides. Loading,
        // failed, empty, the anonymous invitation and the three unimplemented
        // tabs are each a fixed amount of content, so they keep the scrolling
        // column they have always had and are unchanged by this.
        let has_rows = tab.is_implemented()
            && (!tab.requires_account() || signed_in)
            && library.has_playable_rows();

        if has_rows {
            let sizes = self.item_sizes.get(library.rows().len(), notice.is_some());
            let list_scroll = self.list_scroll.clone();

            return windowed_route_page(
                "collection-body",
                TITLE,
                &self.search,
                &self.scroll_handle,
                cx,
                move |cx: &mut Context<Self>| {
                    v_virtual_list(
                        cx.entity(),
                        "collection-tracks",
                        sizes,
                        move |this, range, _window, cx| {
                            // Test-only, and not observable state: the window
                            // bound is what windowing exists to deliver, and
                            // nothing else can see it. Index 0 is the header, so
                            // only indices past it are rows.
                            #[cfg(test)]
                            this.built_rows
                                .set(range.clone().filter(|index| *index > 0).count());

                            // Read through rather than capture: the closure
                            // outlives this frame, and the library it should
                            // describe is whichever one is current when it runs.
                            let (library, notice) = {
                                let vm = this.vm.read(cx);
                                (vm.library().clone(), vm.notice())
                            };

                            range
                                .map(|index| item(index, &library, notice, cx))
                                .collect::<Vec<_>>()
                        },
                    )
                    // The padding the scrolling column used to apply. It lives
                    // on the list so the list's own scrollbar sits at the edge
                    // of the card rather than inside the inset.
                    .px(BODY_PADDING_X)
                    .pb(BODY_PADDING_BOTTOM)
                    .track_scroll(&list_scroll)
                    .into_any_element()
                },
            )
            .into_any_element();
        }

        route_page(
            "collection-body",
            TITLE,
            &self.search,
            &self.scroll_handle,
            cx,
            move |cx| {
                vec![
                    toolbar(tab, &library, cx).into_any_element(),
                    body(tab, &library, notice, signed_in, cx),
                ]
            },
        )
        .into_any_element()
    }
}

/// One item of the windowed list: the header block, then one track row each.
///
/// Item 0 carries the toolbar and, when there is one, the unlike-failed line —
/// so the toolbar is part of the scrolling content and still scrolls away with
/// it, which is what `collection-library` requires and what a uniform-height
/// element could not have given us.
fn item(
    index: usize,
    library: &LibraryState,
    notice: Option<&'static str>,
    cx: &mut Context<Collection>,
) -> AnyElement {
    if index == 0 {
        let tokens = theme::tokens(cx);

        return v_flex()
            .w_full()
            .child(
                h_flex()
                    .w_full()
                    .h(TOOLBAR_HEIGHT + BODY_GAP)
                    .items_start()
                    .child(toolbar(CollectionTab::Tracks, library, cx)),
            )
            .when_some(notice, |this, notice| {
                this.child(
                    div()
                        .w_full()
                        .h(NOTICE_HEIGHT)
                        .type_scale(theme::TEXT_SMALL)
                        .text_color(tokens.text_secondary)
                        .child(notice),
                )
            })
            .into_any_element();
    }

    let row_index = index - 1;

    // The list's item count comes from the size vector, which is built from the
    // row count in the same frame — but a batch can land between the two, so a
    // missing row is a possibility rather than an impossibility.
    let Some(track) = library.rows().get(row_index) else {
        return div().w_full().h(TRACK_ROW_HEIGHT).into_any_element();
    };

    let ids = library.queue_ids();
    let unlike_id = track.id.clone();

    TrackRow::new(
        SharedString::from(format!("liked-{}", track.id)),
        track.title.clone(),
    )
    .artist(track.artists.clone())
    .duration(track.duration)
    // `Row` (100×100) covers the 40 px box at 2×. Resolving here rather than in
    // the model keeps one URL per slot size, so the row and the player bar do
    // not share a cache entry and neither pays for the other's pixels. Only the
    // rows the windowed list builds for the current range reach this line, so
    // the request count follows the viewport, not the library.
    .cover(
        track
            .cover_uri
            .as_deref()
            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
    )
    // Every row here is, by construction, a liked track.
    .liked(true)
    .on_activate(cx.listener(move |this, _, _, cx| {
        let queue = Rc::clone(&ids);
        this.player
            .update(cx, |player, cx| player.play_queue(queue, row_index, cx));
    }))
    .on_toggle_like(cx.listener(move |this, _, _, cx| {
        let id = unlike_id.clone();
        this.vm.update(cx, |vm, cx| vm.unlike(&id, cx));
    }))
    .into_any_element()
}

/// Tabs on the left, count and play-all on the right (design §5).
fn toolbar(
    tab: CollectionTab,
    library: &LibraryState,
    cx: &mut Context<Collection>,
) -> impl IntoElement + use<> {
    let tokens = theme::tokens(cx);
    let count = library.count();
    // The cluster is absent entirely when there is nothing to play — no dimmed
    // pill, no greyed count.
    let playable = tab.is_implemented() && library.has_playable_rows();
    // Shared, not copied: the pill needs the whole list, and the state already
    // holds it behind an `Rc`.
    let ids = library.queue_ids();

    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_L)
        .child(h_flex().items_center().gap(px(4.)).children(
            CollectionTab::ALL.iter().copied().map(|candidate| {
                let active = candidate == tab;

                h_flex()
                    .id(ElementId::Name(SharedString::from(candidate.label())))
                    .items_center()
                    .px(px(12.))
                    .py(theme::SPACE_XS)
                    .rounded(theme::RADIUS_M)
                    // Active is a filled pill, not only a darker label —
                    // the same reasoning the nav rail records.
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
                    .child(candidate.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_tab(candidate, cx);
                    }))
            }),
        ))
        .when(playable, |this| {
            this.child(
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .when_some(count, |this, count| {
                        this.child(
                            div()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_tertiary)
                                .child(track_count(count)),
                        )
                    })
                    .child(
                        h_flex()
                            .id("play-all")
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
                                    // `accent` is theme-independent, so its
                                    // foreground has to be too.
                                    .text_color(theme::Tokens::light().text_primary),
                            )
                            .child(
                                div()
                                    .type_scale(theme::TEXT_BODY_STRONG)
                                    .text_color(theme::Tokens::light().text_primary)
                                    .child(PLAY_ALL),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // A refcount bump. `cx.listener` hands back an
                                // `Fn`, so the handle cannot be moved out of the
                                // closure — but cloning an `Rc` is not copying a
                                // list.
                                let ids = Rc::clone(&ids);
                                this.player
                                    .update(cx, |player, cx| player.play_queue(ids, 0, cx));
                            })),
                    ),
            )
        })
}

/// The visible tab's body.
fn body(
    tab: CollectionTab,
    library: &LibraryState,
    _notice: Option<&'static str>,
    signed_in: bool,
    cx: &mut Context<Collection>,
) -> AnyElement {
    let tokens = theme::tokens(cx);

    if !tab.is_implemented() {
        // Never dressed up as an empty collection: the tab has no
        // implementation, which is a different thing from having no content.
        return two_lines(
            UNIMPLEMENTED_TITLE,
            tab.provisional_subtitle().unwrap_or_default(),
            &tokens,
        )
        .into_any_element();
    }

    if tab.requires_account() && !signed_in {
        // Removal, not a disabled list: the account-bound content is absent and
        // an invitation with a route into sign-in takes its place.
        return v_flex()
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
            .into_any_element();
    }

    if library.is_loading() {
        return div()
            .type_scale(theme::TEXT_BODY)
            .text_color(tokens.text_secondary)
            .child(LOADING)
            .into_any_element();
    }

    if library.has_failed() {
        return v_flex()
            .w_full()
            .items_start()
            .gap(theme::SPACE_S)
            .child(
                div()
                    .type_scale(theme::TEXT_BODY_MEDIUM)
                    .text_color(tokens.text_primary)
                    .child(FAILED_TITLE),
            )
            .child(
                BorderedButton::new("collection-retry", RETRY).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.vm.update(cx, |vm, cx| vm.retry(cx));
                        // A retry loads the list again, so the offset the
                        // failure was scrolled to means nothing.
                        this.reset_scroll();
                    },
                )),
            )
            .into_any_element();
    }

    if library.is_empty_collection() {
        // Empty, and not offered a retry: nothing failed.
        return two_lines(EMPTY_TITLE, EMPTY_DETAIL, &tokens).into_any_element();
    }

    // A loaded, non-empty list is not reachable here: `render` sends that case
    // to the windowed form, which owns its own scrolling. Reaching this point
    // means the row count and the branch that chose this body disagree, which is
    // a defect rather than a state — so it draws nothing rather than a second,
    // unwindowed copy of the list.
    debug_assert!(
        !library.has_playable_rows(),
        "a loaded library reached the scrolling column instead of the windowed list"
    );

    div().into_any_element()
}

/// A title line over a supporting line — the shape the empty, unimplemented and
/// invitation bodies share.
fn two_lines(
    title: &'static str,
    detail: &'static str,
    tokens: &theme::Tokens,
) -> impl IntoElement + use<> {
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(
            div()
                .type_scale(theme::TEXT_BODY_MEDIUM)
                .text_color(tokens.text_primary)
                .child(title),
        )
        .child(
            div()
                .type_scale(theme::TEXT_SMALL)
                .text_color(tokens.text_tertiary)
                .child(detail),
        )
}

#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    LOADING,
    EMPTY_TITLE,
    EMPTY_DETAIL,
    FAILED_TITLE,
    RETRY,
    ANONYMOUS_TITLE,
    SIGN_IN,
    UNIMPLEMENTED_TITLE,
    crate::viewmodel::UNLIKE_FAILED,
    PLAY_ALL,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The vector `v_virtual_list` consumes is one `Size` per item, so rebuilding
    /// it in `render` would be a row-count-sized allocation on every frame. The
    /// memo is pinned on pointer identity rather than on contents, because a
    /// rebuilt vector with the same contents behaves identically and costs.
    #[test]
    fn the_size_vector_is_not_rebuilt_per_frame() {
        let mut memo = ItemSizes::default();

        let first = memo.get(1370, false);
        let second = memo.get(1370, false);

        assert!(
            Rc::ptr_eq(&first, &second),
            "the size vector was rebuilt for an unchanged list"
        );
    }

    /// The item count *is* the vector's length, so it has to be the rows plus the
    /// one header item — a list told the wrong count scrolls to the wrong place.
    #[test]
    fn the_size_vector_is_one_header_plus_every_row() {
        let mut memo = ItemSizes::default();
        let sizes = memo.get(1370, false);

        assert_eq!(sizes.len(), 1371);
        assert_eq!(sizes[0].height, TOOLBAR_HEIGHT + BODY_GAP);
        assert_eq!(sizes[1].height, TRACK_ROW_HEIGHT);
        assert_eq!(sizes[1370].height, TRACK_ROW_HEIGHT);
    }

    /// A change in either input has to rebuild, or the list would be told the old
    /// shape and lay rows out at the wrong offsets.
    #[test]
    fn a_changed_shape_rebuilds_the_size_vector() {
        let mut memo = ItemSizes::default();

        let base = memo.get(10, false);
        let more_rows = memo.get(11, false);
        assert!(
            !Rc::ptr_eq(&base, &more_rows),
            "a new row count reused sizes"
        );
        assert_eq!(more_rows.len(), 12);

        let with_notice = memo.get(11, true);
        assert!(
            !Rc::ptr_eq(&more_rows, &with_notice),
            "the notice appearing reused the sizes that had no room for it"
        );
        assert_eq!(
            with_notice[0].height,
            TOOLBAR_HEIGHT + BODY_GAP + NOTICE_HEIGHT,
            "the header item must make room for the notice line"
        );
    }

    /// An empty list still hands back a usable vector, and the memo does not
    /// treat "no rows" as "not built yet" forever.
    #[test]
    fn an_empty_list_still_has_a_header_item() {
        let mut memo = ItemSizes::default();
        let sizes = memo.get(0, false);

        assert_eq!(sizes.len(), 1);
        assert_eq!(sizes[0].height, TOOLBAR_HEIGHT + BODY_GAP);
    }
}
