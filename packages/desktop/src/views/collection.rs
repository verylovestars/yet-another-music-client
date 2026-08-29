use std::rc::Rc;

use gpui::AppContext as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Render, ScrollHandle, SharedString, Size, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px, size, svg,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_GAP, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton, FILTER_HEIGHT,
    FILTER_PLACEHOLDER, FilterField, TRACK_ROW_HEIGHT, TrackRow, TypeScaleExt as _, theme,
};
use ymapi::{CoverSize, TrackSummary};

use super::{route_page, windowed_route_page};
use crate::copy::RETRY;
use crate::model::{CollectionTab, LibraryState, track_count};
use crate::viewmodel::{CollectionVm, LikesVm, PlayerVm, SessionVm};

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

/// The filter's no-match state. Copy this change adds beyond the design, which
/// draws no such state; `design.md` Decision 6 records why it may not reuse the
/// empty-collection copy.
const NO_MATCHES: &str = "Ничего не найдено";
const NO_MATCHES_DETAIL: &str = "Попробуйте изменить запрос";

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

/// The no-match block's height, declared for the same reason: it lives inside
/// the windowed list's header item, which has to be measured before it is built.
/// `TEXT_BODY_MEDIUM` is 13 × 1.35 = 17.55 → 18, the gap is 4, `TEXT_SMALL` is
/// 16.2 → 17.
const NO_MATCHES_HEIGHT: Pixels = px(39.);

pub struct Collection {
    vm: Entity<CollectionVm>,
    player: Entity<PlayerVm>,
    /// The filter field's buffer.
    ///
    /// Owned by the view rather than by an element, so it survives the header
    /// item being unmounted when the list is scrolled past it. Nothing writes
    /// into it — `InputEvent::Change` is the only path from the field to the
    /// ViewModel, and there is no path back (`design.md` Decision 2).
    input: Entity<InputState>,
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
    /// Retained for the same reason: dropping it would stop typing reaching the
    /// ViewModel, with nothing reporting it.
    _typing: Subscription,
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
    no_matches: bool,
    sizes: Rc<Vec<Size<Pixels>>>,
}

impl ItemSizes {
    /// Sizes for `rows` track rows below the header block, sharing the previous
    /// allocation when nothing about the shape moved.
    fn get(&mut self, rows: usize, notice: bool, no_matches: bool) -> Rc<Vec<Size<Pixels>>> {
        if self.sizes.is_empty()
            || self.rows != rows
            || self.notice != notice
            || self.no_matches != no_matches
        {
            // Item 0 is the header block: the toolbar, the filter field beneath
            // it, the gaps the scrolling column used to draw between them, the
            // notice line when there is one, and the no-match block when the
            // filter leaves nothing to list. Making it an item rather than a
            // sibling is what keeps the shipped requirement that the toolbar
            // scrolls away with the list — and the field, which the design draws
            // inside the same scroll area, scrolls with it for the same reason.
            let mut header = TOOLBAR_HEIGHT + BODY_GAP + FILTER_HEIGHT + BODY_GAP;
            if notice {
                header += NOTICE_HEIGHT;
            }
            if no_matches {
                header += NO_MATCHES_HEIGHT;
            }

            let mut sizes = Vec::with_capacity(rows + 1);
            sizes.push(size(px(0.), header));
            sizes.extend(std::iter::repeat_n(size(px(0.), TRACK_ROW_HEIGHT), rows));

            self.rows = rows;
            self.notice = notice;
            self.no_matches = no_matches;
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

        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(FILTER_PLACEHOLDER)
                // Escape empties the buffer, which emits `Change` — so Escape
                // clears the filter along the one path a keystroke takes, and
                // only while the field owns focus.
                .clean_on_escape()
        });

        // The field is the only writer of the filter, exactly as the Search
        // route wires its own. The reverse direction does not exist: see
        // `design.md` Decision 2.
        let typing = cx.subscribe(&input, {
            let vm = vm.clone();

            move |this: &mut Self, input: Entity<InputState>, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }

                let query = input.read(cx).value().to_string();
                vm.update(cx, |vm, cx| vm.filter_changed(query, cx));

                // The list about to render is a different list — shorter, and
                // starting somewhere else — so the previous offset describes
                // nothing, exactly as after a tab switch.
                this.reset_scroll();
            }
        });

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
            player,
            input,
            scroll_handle: ScrollHandle::new(),
            list_scroll: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            #[cfg(test)]
            built_rows: std::cell::Cell::new(0),
            _session: subscription,
            _typing: typing,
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

    /// Type into the filter field, as a keystroke would.
    ///
    /// The only writer of the buffer in the whole crate, and it is test-only:
    /// production code writes the field from nowhere (`design.md` Decision 2).
    /// It exists so a test exercises the real path — buffer, `InputEvent::Change`,
    /// the view's subscription, the command — rather than calling the command
    /// directly and proving nothing about the wiring.
    #[cfg(test)]
    pub(crate) fn type_filter_for_test(
        &self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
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
    /// list — the four callers are a tab switch, a session change, a retry and a
    /// change of filter, which are exactly the cases where the previous offset
    /// means nothing.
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
        // `Треки` by name, not by implication. `is_implemented` happens to be
        // true for that tab alone today, so the three conditions below are
        // equivalent to naming it — but the header item hardcodes
        // `CollectionTab::Tracks` for its toolbar and now also draws the filter
        // field, which `collection-library` gives to that tab and no other. A
        // second implemented tab would silently inherit both.
        let has_rows = tab == CollectionTab::Tracks
            && tab.is_implemented()
            && (!tab.requires_account() || signed_in)
            && library.has_playable_rows();

        if has_rows {
            // Read through the same subscription: a filter change notifies the
            // ViewModel, which repaints this page.
            let (filtered, visible_rows) = {
                let vm = self.vm.read(cx);
                (vm.is_filtered(), vm.visible_rows())
            };
            // Only a filter can produce "no matches". An unfiltered list with no
            // rows is a library whose ids have landed and whose metadata has
            // not, which is hydration, not a failed search.
            let no_matches = filtered && visible_rows.is_empty();

            let sizes = self
                .item_sizes
                .get(visible_rows.len(), notice.is_some(), no_matches);
            let list_scroll = self.list_scroll.clone();
            let input = self.input.clone();

            return windowed_route_page(
                "collection-body",
                TITLE,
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
                            let (library, notice, filtered, rows, ids) = {
                                let vm = this.vm.read(cx);
                                (
                                    vm.library().clone(),
                                    vm.notice(),
                                    vm.is_filtered(),
                                    vm.visible_rows(),
                                    vm.visible_ids(),
                                )
                            };
                            let view = Visible {
                                filtered,
                                rows: &rows,
                                ids: &ids,
                            };

                            range
                                .map(|index| item(index, &library, notice, &view, &input, cx))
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

        // This branch draws no rows at all — it is the loading, failed, empty,
        // anonymous and unimplemented bodies — so the toolbar reads the library
        // rather than a filtered set, and the field is not drawn.
        let empty_rows: Rc<[TrackSummary]> = Rc::from([]);
        let empty_ids: Rc<[String]> = Rc::from([]);

        route_page(
            "collection-body",
            TITLE,
            &self.scroll_handle,
            cx,
            move |cx| {
                let view = Visible {
                    filtered: false,
                    rows: &empty_rows,
                    ids: &empty_ids,
                };

                vec![
                    toolbar(tab, &library, &view, cx).into_any_element(),
                    body(tab, &library, notice, signed_in, cx),
                ]
            },
        )
        .into_any_element()
    }
}

/// What the filter leaves on screen, as the header item and the rows both read
/// it.
///
/// Borrowed rather than cloned: it is read once per built item, and the handles
/// it borrows are the ViewModel's memo.
struct Visible<'a> {
    /// Whether a query is in force. Decides which number the count states and
    /// which ids the play-all pill queues.
    filtered: bool,
    rows: &'a Rc<[TrackSummary]>,
    ids: &'a Rc<[String]>,
}

/// One item of the windowed list: the header block, then one track row each.
///
/// Item 0 carries the toolbar, the filter field, and — when there is one — the
/// unlike-failed line and the no-match block. So both the toolbar and the field
/// are part of the scrolling content and scroll away with it, which is what
/// `collection-library` requires and what a uniform-height element could not
/// have given us.
fn item(
    index: usize,
    library: &LibraryState,
    notice: Option<&'static str>,
    view: &Visible<'_>,
    input: &Entity<InputState>,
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
                    .child(toolbar(CollectionTab::Tracks, library, view, cx)),
            )
            .child(
                // The design's own placement: inside the scroll area, below the
                // toolbar, at the list's width and inset. It is drawn in every
                // state this branch renders — including the one where it matches
                // nothing, because it is the only way out of that state.
                h_flex()
                    .w_full()
                    .h(FILTER_HEIGHT + BODY_GAP)
                    .items_start()
                    .child(FilterField::new(input)),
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
            .when(view.filtered && view.rows.is_empty(), |this| {
                // Not the empty-collection copy: the collection is not empty,
                // and nothing failed, so no retry is offered either.
                this.child(div().w_full().h(NO_MATCHES_HEIGHT).child(two_lines(
                    NO_MATCHES,
                    NO_MATCHES_DETAIL,
                    &tokens,
                )))
            })
            .into_any_element();
    }

    let row_index = index - 1;

    // The list's item count comes from the size vector, which is built from the
    // row count in the same frame — but a batch can land between the two, so a
    // missing row is a possibility rather than an impossibility.
    let Some(track) = view.rows.get(row_index) else {
        return div().w_full().h(TRACK_ROW_HEIGHT).into_any_element();
    };

    // The visible ids, in the order these rows are drawn, so activating the
    // second visible row plays the second visible row rather than the second
    // liked track.
    let ids = Rc::clone(view.ids);
    let like_id = track.id.clone();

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
    // The heart is not a Collection command. `LikesVm` owns the answer to "is
    // this liked" for the whole app, so the toggle goes there and this list
    // takes the row out when the event comes back — which is what makes an
    // unlike made here, in search or on the player bar the same operation.
    .on_trailing_click(cx.listener(move |_, _, _, cx| {
        let id = like_id.clone();
        LikesVm::global(cx).update(cx, |likes, cx| likes.toggle(&id, cx));
    }))
    .into_any_element()
}

/// Tabs on the left, count and play-all on the right (design §5).
fn toolbar(
    tab: CollectionTab,
    library: &LibraryState,
    view: &Visible<'_>,
    cx: &mut Context<Collection>,
) -> impl IntoElement + use<> {
    let tokens = theme::tokens(cx);

    // With no filter the count is the loaded id list's length, so it is right
    // from the first frame after the ids land and does not creep upward as
    // metadata arrives. With a filter it is the number of matched rows, which
    // *does* follow hydration — a match can only be found in a row that has
    // arrived — and it is the number the pill will play.
    let count = if view.filtered {
        Some(view.rows.len()).filter(|matched| *matched > 0)
    } else {
        library.count()
    };

    // The cluster is absent entirely when there is nothing to play — no dimmed
    // pill, no greyed count. A filter that matches nothing is such a case.
    let playable = tab.is_implemented()
        && library.has_playable_rows()
        && (!view.filtered || !view.rows.is_empty());

    // Shared, not copied: the pill needs the whole list, and the state already
    // holds it behind an `Rc`. Filtered, it is the visible ids — queueing 128
    // tracks under a label the user narrowed to three would play what they
    // filtered away.
    let ids = if view.filtered {
        Rc::clone(view.ids)
    } else {
        library.queue_ids()
    };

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
    NO_MATCHES,
    NO_MATCHES_DETAIL,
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

    /// The header item with neither a notice nor a no-match block: the toolbar,
    /// the filter field, and the body gap below each.
    const HEADER_BLOCK: Pixels = px(34. + 19. + 34. + 19.);

    /// The vector `v_virtual_list` consumes is one `Size` per item, so rebuilding
    /// it in `render` would be a row-count-sized allocation on every frame. The
    /// memo is pinned on pointer identity rather than on contents, because a
    /// rebuilt vector with the same contents behaves identically and costs.
    #[test]
    fn the_size_vector_is_not_rebuilt_per_frame() {
        let mut memo = ItemSizes::default();

        let first = memo.get(1370, false, false);
        let second = memo.get(1370, false, false);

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
        let sizes = memo.get(1370, false, false);

        assert_eq!(sizes.len(), 1371);
        assert_eq!(sizes[0].height, HEADER_BLOCK);
        assert_eq!(sizes[1].height, TRACK_ROW_HEIGHT);
        assert_eq!(sizes[1370].height, TRACK_ROW_HEIGHT);
    }

    /// A change in either input has to rebuild, or the list would be told the old
    /// shape and lay rows out at the wrong offsets.
    #[test]
    fn a_changed_shape_rebuilds_the_size_vector() {
        let mut memo = ItemSizes::default();

        let base = memo.get(10, false, false);
        let more_rows = memo.get(11, false, false);
        assert!(
            !Rc::ptr_eq(&base, &more_rows),
            "a new row count reused sizes"
        );
        assert_eq!(more_rows.len(), 12);

        let with_notice = memo.get(11, true, false);
        assert!(
            !Rc::ptr_eq(&more_rows, &with_notice),
            "the notice appearing reused the sizes that had no room for it"
        );
        assert_eq!(
            with_notice[0].height,
            HEADER_BLOCK + NOTICE_HEIGHT,
            "the header item must make room for the notice line"
        );

        let with_no_matches = memo.get(0, false, true);
        assert!(
            !Rc::ptr_eq(&with_notice, &with_no_matches),
            "the no-match block appearing reused sizes with no room for it"
        );
        assert_eq!(
            with_no_matches[0].height,
            HEADER_BLOCK + NO_MATCHES_HEIGHT,
            "the header item must make room for the no-match block"
        );
    }

    /// An empty list still hands back a usable vector, and the memo does not
    /// treat "no rows" as "not built yet" forever.
    #[test]
    fn an_empty_list_still_has_a_header_item() {
        let mut memo = ItemSizes::default();
        let sizes = memo.get(0, false, false);

        assert_eq!(sizes.len(), 1);
        assert_eq!(sizes[0].height, HEADER_BLOCK);
    }
}
