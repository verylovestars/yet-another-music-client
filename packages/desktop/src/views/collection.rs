use std::rc::Rc;

use gpui::AppContext as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, px, svg,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_GAP, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton, EmptyState,
    FILTER_HEIGHT, FILTER_PLACEHOLDER, FilterField, PillButton, SKELETON_ROWS, ShelfCard,
    SkeletonList, TRACK_ROW_HEIGHT, TrackRow, TypeScaleExt as _, theme,
};
use ymapi::{ContextRef, CoverSize, TrackSummary};

use super::{
    EntityMenuActions, MenuState, TrackMenuContext, entity_menu_items, route_page,
    track_menu_items, windowed_route_page,
};
use crate::copy::{CONNECTION_HINT, RETRY};
use crate::model::{self, CollectionTab, LibraryEntries, LibraryState, Route, track_count};
use crate::viewmodel::{AppVm, CollectionVm, LikesVm, PlayerVm, SessionVm};
use crate::windowed::ItemSizes;

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Коллекция";

/// Toolbar copy (§5).
const PLAY_ALL: &str = "Слушать всё";

/// Copy this change adds beyond the design, recorded in its `design.md`.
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

/// The design's card width in the Collection sections (`Screen - Collection`,
/// `Board - Collection Hover States`: a 128 px cover).
const CARD_WIDTH: Pixels = px(128.);

/// The gap between cards in a row, and between rows.
///
/// The design draws 20 between cards, the same value Home's shelf uses. The row
/// gap is larger because a row's own text column sits under it and needs to read
/// as belonging to the card above rather than to the row below.
const CARD_GAP: Pixels = px(20.);
const CARD_ROW_GAP: Pixels = px(24.);

/// How many cards a row holds.
///
/// Fixed rather than measured. Measuring it needs the content card's resolved
/// width during `render`, and a `render` that reads a resolved size and then
/// asks for a redraw is the mutation-in-render the layering forbids
/// (`openspec/specs/app-state/spec.md`). Six 128 px cards at 20 px gaps is
/// 868 px inside a content card that is ~959 px wide at the designed window
/// size, so a row fits with room to spare and the slack collects at its end —
/// the same disposition Home's shelf settled on.
const CARDS_PER_ROW: usize = 6;

pub struct Collection {
    vm: Entity<CollectionVm>,
    player: Entity<PlayerVm>,
    /// The navigator, held so a row's menu can open the track's album.
    ///
    /// Collection did not need one before: nothing on this page left it. The
    /// alternative to holding it is a callback threaded down from the shell,
    /// which would put the decision "what does going to an album mean" in two
    /// places instead of one.
    app: Entity<AppVm>,
    /// The focus an open row menu takes, so Escape reaches it and so closing
    /// can give focus back to the filter field it came from.
    menu_focus: FocusHandle,
    /// Which row's context menu is open.
    ///
    /// The one piece of view-owned state on this page — everything else that
    /// repaints lives in a ViewModel. It belongs here rather than in
    /// `CollectionVm` because it is not part of the library: signing out or
    /// refetching does not have an opinion about an open menu, and a ViewModel
    /// that carried it would have to.
    menu: MenuState,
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

/// The header item's height: the toolbar, the filter field beneath it, the gaps
/// the scrolling column used to draw between them, the notice line when there
/// is one, and the no-match block when the filter leaves nothing to list.
///
/// Making that block an item rather than a sibling is what keeps the shipped
/// requirement that the toolbar scrolls away with the list — and the field,
/// which the design draws inside the same scroll area, scrolls with it for the
/// same reason. A windowed list is told each item's height before it is built,
/// so the block's height has to be derivable without laying it out, which is
/// what this is.
fn header_height(notice: bool, no_matches: bool) -> Pixels {
    let mut header = TOOLBAR_HEIGHT + BODY_GAP + FILTER_HEIGHT + BODY_GAP;

    if notice {
        header += NOTICE_HEIGHT;
    }
    if no_matches {
        header += NO_MATCHES_HEIGHT;
    }

    header
}

impl Collection {
    pub fn new(
        vm: Entity<CollectionVm>,
        player: Entity<PlayerVm>,
        app: Entity<AppVm>,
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
        //
        // Reacts to the sign-in *transition*, not to every notify, the way
        // `LikesVm::watch_session` does: `SessionVm` also carries the playback
        // limit, and recording one after an activation notified this observer
        // too. That refetched the whole library on a click and threw the list
        // back to the top while the track was starting.
        let mut was_signed_in = session.read(cx).is_authenticated();
        let subscription = cx.observe(&session, {
            let vm = vm.clone();
            move |this: &mut Self, session, cx| {
                let signed_in = session.read(cx).is_authenticated();
                if signed_in == was_signed_in {
                    return;
                }
                was_signed_in = signed_in;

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
            app,
            menu: MenuState::default(),
            menu_focus: cx.focus_handle(),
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

    /// Command: the trigger's own click, which is a toggle.
    ///
    /// Named and notifying, because an open menu is state the pointer cannot
    /// answer: it has to survive the pointer leaving the row for the menu. It
    /// takes the window because opening moves focus to the popup -- Escape is
    /// dispatched from the focused element outwards, and a row inside a
    /// windowed list is not on that path otherwise.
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

    /// Which row's menu is open, for the tests that assert only one is.
    #[cfg(test)]
    pub(crate) fn open_menu_row(&self) -> Option<SharedString> {
        self.menu.open_row().cloned()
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
        let (tab, library, entries, notice, playing) = {
            let vm = self.vm.read(cx);
            (
                vm.tab(),
                vm.library().clone(),
                vm.entries(vm.tab()).clone(),
                vm.notice(),
                vm.playing(),
            )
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

            let sizes = self.item_sizes.get(
                &[header_height(notice.is_some(), no_matches)],
                visible_rows.len(),
                TRACK_ROW_HEIGHT,
                &[],
            );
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
                                player: &this.player,
                                app: &this.app,
                                menu: &this.menu,
                                menu_focus: &this.menu_focus,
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

        // Cloned before the closure, which outlives the borrow on `self`. The
        // *rows* branch draws none here, so the row menus are handed a closed
        // state — the entities are carried only because `Visible` is one shape
        // for both branches. The card grid is a different matter: it is drawn on
        // this branch, its cards open menus, and so it is handed the real state.
        //
        // Cloned rather than read back inside `render`: the view is borrowed for
        // the whole of its own update, so `cx.entity().read(cx)` from anything
        // `render` reaches aborts the process with "cannot read Collection while
        // it is already being updated". That is not a lint — it is what the card
        // grid did until `the_albums_tab_renders_its_grid_and_opens_a_cards_menu`
        // opened a window on this branch.
        let player = self.player.clone();
        let app = self.app.clone();
        let closed = MenuState::default();
        let menu_focus = self.menu_focus.clone();
        let card_menu = self.menu.clone();
        let card_menu_focus = self.menu_focus.clone();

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
                    player: &player,
                    app: &app,
                    menu: &closed,
                    menu_focus: &menu_focus,
                };

                vec![
                    toolbar(tab, &library, &view, cx).into_any_element(),
                    body(
                        tab,
                        &library,
                        &entries,
                        notice,
                        playing,
                        signed_in,
                        &card_menu,
                        &card_menu_focus,
                        cx,
                    ),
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
    /// Borrowed for the row's menu, which routes `Слушать далее` at the player
    /// and `Перейти к альбому` at the navigator.
    player: &'a Entity<PlayerVm>,
    app: &'a Entity<AppVm>,
    /// Which row's menu is open, so the row that owns it draws its open form.
    menu: &'a MenuState,
    /// The focus an open menu takes.
    menu_focus: &'a FocusHandle,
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

    let row_id = SharedString::from(format!("liked-{}", track.id));
    // Every row in `Треки` is a liked track the user is signed in to have
    // liked, so the menu's like pair is always offered here — the condition the
    // pair is gated on is the one the heart is gated on, and this tab draws a
    // heart on every row by construction.
    let menu = track_menu_items(
        &row_id,
        track,
        TrackMenuContext {
            likeable: true,
            player: view.player,
            app: Some(view.app),
        },
    );
    let menu_row = row_id.clone();
    let dismiss_row = row_id.clone();

    TrackRow::new(row_id.clone(), track.title.clone())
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
        .menu(menu)
        .menu_open(view.menu.is_open(&row_id))
        .menu_focus(view.menu_focus.clone())
        .on_menu(cx.listener(move |this, _, window, cx| {
            this.toggle_menu(menu_row.clone(), window, cx);
        }))
        // A press outside the popup closes it and is swallowed there, so it does
        // not also activate the row it landed on.
        // Not `cx.listener`: a dismissal carries no click event, so the handler
        // takes the window and the app rather than the four arguments a listener
        // does. The view is reached through its own handle instead.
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
                    // Latin, unlike the id: a selector is a test's handle on a
                    // painted control, and the labels are Russian.
                    .debug_selector(move || format!("collection-tab-{}", candidate.key()))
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
#[allow(clippy::too_many_arguments)]
fn body(
    tab: CollectionTab,
    library: &LibraryState,
    entries: &LibraryEntries,
    notice: Option<&'static str>,
    playing: Option<ymapi::ContextRef>,
    signed_in: bool,
    menu: &MenuState,
    menu_focus: &FocusHandle,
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

    if tab.draws_cards() {
        return cards_body(
            tab, entries, notice, playing, signed_in, menu, menu_focus, cx,
        );
    }

    if tab.requires_account() && !signed_in {
        return sign_in_invitation(cx);
    }

    if library.is_loading() {
        // The rows in the shape they will land in (design §12.1), with no
        // sentence beside them: the skeleton already says the list is coming,
        // and it says it in the place the list will occupy.
        return SkeletonList::new("collection-skeleton", SKELETON_ROWS).into_any_element();
    }

    if library.has_failed() {
        // `cloud-off` and a retry (design §12.4). The icon and the action are
        // what separate this from the empty collection below it; the wording
        // alone never was enough.
        return EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
            .detail(CONNECTION_HINT)
            .action(
                PillButton::primary("collection-retry", RETRY).on_click(cx.listener(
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
        // The `heart` specimen (design §12.4), and no action: nothing failed,
        // so there is nothing to retry, and the detail line already says what
        // fills the list.
        return EmptyState::new(AppIcon::Heart, EMPTY_TITLE)
            .detail(EMPTY_DETAIL)
            .into_any_element();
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
/// A card tab's body: the four states, then a grid.
///
/// Not windowed, and `design.md` decision 7 says why: a wrapped or virtualised
/// grid would have to predict its own reflow to tell a windowed list its height,
/// while a liked-album library is tens of entries rather than the 1370 that
/// justified windowing `Треки`. The path out is written down there — window by
/// *row*, because a row of cards has a fixed height — so the next person does
/// not have to rediscover it.
#[allow(clippy::too_many_arguments)]
fn cards_body(
    tab: CollectionTab,
    entries: &LibraryEntries,
    notice: Option<&'static str>,
    playing: Option<ymapi::ContextRef>,
    signed_in: bool,
    menu: &MenuState,
    menu_focus: &FocusHandle,
    cx: &mut Context<Collection>,
) -> AnyElement {
    if tab.requires_account() && !signed_in {
        return sign_in_invitation(cx);
    }

    if entries.is_loading() {
        return SkeletonList::new("collection-cards-skeleton", SKELETON_ROWS).into_any_element();
    }

    if entries.has_failed() {
        return EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
            .detail(CONNECTION_HINT)
            .action(
                PillButton::primary("collection-cards-retry", RETRY).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.vm.update(cx, |vm, cx| vm.retry_entries(tab, cx));
                        this.reset_scroll();
                    },
                )),
            )
            .into_any_element();
    }

    if entries.is_empty_library() {
        // No action: nothing failed, so there is nothing to retry, and the
        // detail line already says what fills the tab. The wording is the tab's
        // own — neither the not-implemented line nor the tracks tab's.
        return EmptyState::new(AppIcon::Heart, tab.empty_title())
            .detail(tab.empty_detail())
            .into_any_element();
    }

    if entries.is_idle() {
        // Signed in and nothing asked for yet: the command runs on tab select,
        // so this is at most one frame. Drawing the skeleton rather than nothing
        // keeps that frame from being a blank body.
        return SkeletonList::new("collection-cards-skeleton", SKELETON_ROWS).into_any_element();
    }

    let entries = entries.entries();
    let tokens = theme::tokens(cx);

    v_flex()
        .w_full()
        .gap(CARD_ROW_GAP)
        // A play that failed is said out loud rather than swallowed. It sits
        // above the grid, in the same channel an unlike failure uses, because
        // the tab is still loaded and still usable — the failure is about one
        // action, not about the library.
        .when_some(notice, |this, notice| {
            this.child(
                div()
                    .w_full()
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_secondary)
                    .child(notice),
            )
        })
        .children(
            model::rows(&entries, CARDS_PER_ROW)
                .into_iter()
                .enumerate()
                .map(|(row, chunk)| {
                    h_flex()
                        .w_full()
                        .items_start()
                        .justify_start()
                        .gap(CARD_GAP)
                        .children(chunk.iter().map(|entry| {
                            card(entry, playing == Some(entry.context), menu, menu_focus, cx)
                        }))
                        // A stable id per row, so hover state does not migrate
                        // between rows when the library changes underneath.
                        .id(SharedString::from(format!("collection-card-row-{row}")))
                }),
        )
        .into_any_element()
}

/// One entity's card.
///
/// The card's anatomy, its states and its two intents are `entity-card`'s and
/// are not restated here; this decides only which entity it draws and what its
/// two intents do.
fn card(
    entry: &ymapi::LibraryEntry,
    pending: bool,
    menu_state: &MenuState,
    menu_focus: &FocusHandle,
    cx: &mut Context<Collection>,
) -> AnyElement {
    let context = entry.context;
    // Keyed by the identity, never by the title: two playlists may share a
    // title, and with hover now carrying visible controls a collision shows one
    // card's play button over another card's artwork. The same key names this
    // card's menu, so the popup and the card cannot disagree about which entity
    // is open.
    let key = SharedString::from(format!("collection-{}", context.element_key()));
    let menu_open = menu_state.is_open(&key);
    let menu_key = key.clone();
    let dismiss_key = key.clone();

    // The heart and «Убрать из любимых» are for entities the account *liked*.
    // A liked album is one, and so is a saved playlist — but the `Плейлисты` tab
    // is the account's own playlists merged with its saved ones, and an own
    // playlist is in the tab because the account created it, not because it
    // liked it. Asking the likes endpoint to remove one succeeds and changes
    // nothing: the reload finds it again, and the user is left with a heart that
    // did nothing. `LibraryEntry::owned` is what separates the two, and this is
    // the reason it is carried.
    //
    // An own playlist therefore keeps play, «Слушать далее», «Перемешать» and
    // «Поделиться», and offers no library action at all — which is the honest
    // menu until «Удалить плейлист» arrives with something to confirm it.
    let removable = !entry.owned;
    let view = cx.entity();
    let entity_action = |run: fn(&mut Collection, ContextRef, &mut Context<Collection>)| {
        let view = view.clone();
        Rc::new(move |cx: &mut gpui::App| {
            view.update(cx, |this, cx| run(this, context, cx));
        }) as Rc<dyn Fn(&mut gpui::App)>
    };

    let menu = entity_menu_items(
        &key,
        EntityMenuActions {
            play_next: entity_action(|this, context, cx| {
                let player = this.player.clone();
                this.vm
                    .update(cx, |vm, cx| vm.play_next_entity(context, &player, cx));
            }),
            shuffle: entity_action(|this, context, cx| {
                let player = this.player.clone();
                this.vm
                    .update(cx, |vm, cx| vm.shuffle_entity(context, &player, cx));
            }),
            share: entity_action(|this, context, cx| {
                this.vm.update(cx, |vm, cx| vm.share_entity(context, cx));
            }),
            unlike: removable.then(|| {
                entity_action(|this, context, cx| {
                    this.vm.update(cx, |vm, cx| vm.unlike_entity(context, cx));
                })
            }),
        },
    );

    ShelfCard::new(key, entry.title.clone())
        .subtitle(entry.subtitle.clone())
        .width(CARD_WIDTH)
        // The size is the slot's, not the entity's. `ymapi::cover_url` is the one
        // resolver and the path is passed through unmodified.
        .cover(
            entry
                .cover_uri
                .as_deref()
                .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
        )
        .on_activate(cx.listener(move |this, _, _, cx| {
            this.app.update(cx, |app, cx| {
                app.navigate(Route::Context(context), cx);
            });
        }))
        // Play, not open: the route stays where it is, and what plays is what the
        // entity's own screen would play.
        .on_play(cx.listener(move |this, _, _, cx| {
            let player = this.player.clone();
            this.vm
                .update(cx, |vm, cx| vm.play_entity(context, &player, cx));
        }))
        .pending(pending)
        // The heart, and the menu item it duplicates. Both act on the library and
        // both go through the one command, so a card unliked from the heart and
        // one unliked from the menu are the same operation — and both are absent
        // on an own playlist, for the reason given above.
        .when(removable, |card| {
            card.on_like(
                true,
                cx.listener(move |this, _, _, cx| {
                    this.vm.update(cx, |vm, cx| vm.unlike_entity(context, cx));
                }),
            )
        })
        .menu(menu)
        .menu_open(menu_open)
        .menu_focus(menu_focus.clone())
        .on_menu(cx.listener(move |this, _, window, cx| {
            this.toggle_menu(menu_key.clone(), window, cx);
        }))
        // Not `cx.listener`: a dismissal carries no click event, so the handler
        // takes the window and the app rather than a listener's four arguments.
        .on_menu_dismiss({
            let view = cx.entity();
            move |window, cx| {
                view.update(cx, |this, cx| this.close_menu(&dismiss_key, window, cx));
            }
        })
        .on_menu_activated({
            let view = cx.entity();
            move |window, cx| {
                view.update(cx, |this, cx| this.close_menu_after_action(window, cx));
            }
        })
        .into_any_element()
}

/// The sign-in invitation, shared by every account-bound tab.
///
/// Removal, not a disabled list: the account-bound content is absent and an
/// invitation with a route into sign-in takes its place.
fn sign_in_invitation(cx: &mut Context<Collection>) -> AnyElement {
    let tokens = theme::tokens(cx);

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
    NO_MATCHES,
    NO_MATCHES_DETAIL,
    EMPTY_TITLE,
    EMPTY_DETAIL,
    FAILED_TITLE,
    CONNECTION_HINT,
    RETRY,
    ANONYMOUS_TITLE,
    SIGN_IN,
    UNIMPLEMENTED_TITLE,
    crate::viewmodel::UNLIKE_FAILED,
    crate::viewmodel::PLAY_FAILED,
    PLAY_ALL,
    // The card tabs' own empty lines. Listed per tab rather than as one string,
    // because the audit's point is that every line the page can paint is
    // findable here, and the two tabs deliberately do not share one.
    CollectionTab::Albums.empty_title(),
    CollectionTab::Albums.empty_detail(),
    CollectionTab::Playlists.empty_title(),
    CollectionTab::Playlists.empty_detail(),
];

#[cfg(test)]
mod tests {
    use gpui::Size;

    use super::*;

    /// The header item with neither a notice nor a no-match block: the toolbar,
    /// the filter field, and the body gap below each.
    const HEADER_BLOCK: Pixels = px(34. + 19. + 34. + 19.);

    /// The size vector this list's shape produces, so a test reads as the row
    /// count and the two header inputs it is really about.
    fn sizes_for(
        memo: &mut ItemSizes,
        rows: usize,
        notice: bool,
        no_matches: bool,
    ) -> Rc<Vec<Size<Pixels>>> {
        memo.get(
            &[header_height(notice, no_matches)],
            rows,
            TRACK_ROW_HEIGHT,
            &[],
        )
    }

    /// The vector `v_virtual_list` consumes is one `Size` per item, so rebuilding
    /// it in `render` would be a row-count-sized allocation on every frame. The
    /// memo is pinned on pointer identity rather than on contents, because a
    /// rebuilt vector with the same contents behaves identically and costs.
    #[test]
    fn the_size_vector_is_not_rebuilt_per_frame() {
        let mut memo = ItemSizes::default();

        let first = sizes_for(&mut memo, 1370, false, false);
        let second = sizes_for(&mut memo, 1370, false, false);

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
        let sizes = sizes_for(&mut memo, 1370, false, false);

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

        let base = sizes_for(&mut memo, 10, false, false);
        let more_rows = sizes_for(&mut memo, 11, false, false);
        assert!(
            !Rc::ptr_eq(&base, &more_rows),
            "a new row count reused sizes"
        );
        assert_eq!(more_rows.len(), 12);

        let with_notice = sizes_for(&mut memo, 11, true, false);
        assert!(
            !Rc::ptr_eq(&more_rows, &with_notice),
            "the notice appearing reused the sizes that had no room for it"
        );
        assert_eq!(
            with_notice[0].height,
            HEADER_BLOCK + NOTICE_HEIGHT,
            "the header item must make room for the notice line"
        );

        let with_no_matches = sizes_for(&mut memo, 0, false, true);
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
        let sizes = sizes_for(&mut memo, 0, false, false);

        assert_eq!(sizes.len(), 1);
        assert_eq!(sizes[0].height, HEADER_BLOCK);
    }
}
