use std::rc::Rc;

use gpui::AppContext as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px, svg,
};
use gpui::{ClipboardItem, ElementId};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_GAP, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton, ContextMenu,
    ContextMenuItem, EmptyState, FILTER_HEIGHT, FilterChip, FilterField, PageHeader, PillButton,
    SKELETON_ROWS, SkeletonList, TRACK_ROW_HEIGHT, TrackRow, TypeScaleExt as _, theme,
};
use ymapi::{CoverSize, TrackSummary};

use super::{
    MenuState, TrackMenuContext, crumb_page, dislikeable, track_menu_items, windowed_crumb_page,
};
use crate::copy::{CONNECTION_HINT, COPY_LINK, PLAY_NEXT, RETRY};
use crate::model::{GenreChip, LibraryState};
use crate::viewmodel::{AppVm, LikedVm, LikesVm, PlayerVm, SessionVm};
use crate::windowed::ItemSizes;

/// The hero, verbatim from `Screen - Liked` (`Jl2FO`).
const KICKER: &str = "ПЛЕЙЛИСТ";
const HERO_TITLE: &str = "Мне нравится";
const DESCRIPTION: &str = "Все треки, которые вам понравились — в одном плейлисте";
const PLAY: &str = "Слушать";

/// The hero's key in the screen's [`MenuState`].
///
/// The hero shares the rows' state rather than carrying a `bool` of its own, so
/// "at most one menu is open on this surface" covers the hero and the rows
/// together: opening the hero's closes an open row's, and opening a row's
/// closes the hero's, with nothing to keep in step.
const HERO_MENU: &str = "liked-hero";

/// The filter's own placeholder. Not `ui::FILTER_PLACEHOLDER`, which is
/// Collection's `Поиск в коллекции`: the placeholder lives in the caller's
/// `InputState`, so two screens name their own without the widget branching.
const FILTER_PLACEHOLDER: &str = "Поиск в любимых треках";

/// Copy beyond the design, carried over with the list from the `Треки` tab so
/// the two states cannot start reading differently.
const EMPTY_TITLE: &str = "В коллекции пока нет треков";
const EMPTY_DETAIL: &str = "Отмечайте треки сердечком, чтобы они появились здесь";
const FAILED_TITLE: &str = "Не удалось загрузить коллекцию";
const ANONYMOUS_TITLE: &str = "Войдите, чтобы увидеть свою коллекцию";
const SIGN_IN: &str = "Войти";
const NO_MATCHES: &str = "Ничего не найдено";
const NO_MATCHES_DETAIL: &str = "Попробуйте изменить запрос";

/// Every Russian string this view draws, for the copy audit.
#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    KICKER,
    HERO_TITLE,
    DESCRIPTION,
    PLAY,
    PLAY_NEXT,
    COPY_LINK,
    FILTER_PLACEHOLDER,
    EMPTY_TITLE,
    EMPTY_DETAIL,
    FAILED_TITLE,
    CONNECTION_HINT,
    RETRY,
    ANONYMOUS_TITLE,
    SIGN_IN,
    NO_MATCHES,
    NO_MATCHES_DETAIL,
    ALL_GENRES,
    crate::viewmodel::UNLIKE_FAILED,
];

/// Hero geometry, from the design: a 152 px square cover beside the info column.
const HERO_SIZE: Pixels = px(152.);
/// The `heart` the cover carries instead of artwork.
const HERO_GLYPH: Pixels = px(56.);
/// Action pill radius (design: 17, half of the 34 px pill).
const PILL_RADIUS: Pixels = px(17.);

/// The hero's two round action buttons — Shuffle and More — are 34 × 34, so
/// width and height are one number.
const ROUND_ACTION: Pixels = px(34.);

/// The `⋯` inside the More button, 16 (design). One px larger than the Shuffle
/// glyph, which the design draws at 15.
const MORE_ICON: Pixels = px(16.);
/// The filter field's designed width. Explicit rather than `flex_1` so that
/// `liked-genre-chips`, filling the slot beside it, does not *shrink* a designed
/// geometry as a side effect.
const FILTER_WIDTH: Pixels = px(280.);

/// The unlike-failed line's height, declared because the windowed list is told
/// item heights before it builds items. `TEXT_SMALL` is 12 × 1.35 = 16.2; 17 is
/// the next whole pixel.
const NOTICE_HEIGHT: Pixels = px(17.);

/// The no-match block's height, declared for the same reason.
/// `TEXT_BODY_MEDIUM` is 13 × 1.35 = 17.55 → 18, the gap is 4, `TEXT_SMALL` is
/// 16.2 → 17.
const NO_MATCHES_HEIGHT: Pixels = px(39.);

/// Item 0's height: the hero, the body gap, the filter row, and the gap before
/// the first track row.
///
/// **Declared, not derived.** `v_virtual_list` is told every item's height
/// before it builds any of them, so every child inside item 0 is bounded by this
/// number — which is why the description is one line that ellipses rather than a
/// paragraph that wraps: a second line would silently overflow the size the list
/// was promised.
const HEADER_HEIGHT: Pixels = px(152. + 19. + 34. + 19.);

/// The header item's height, with room for whatever it is carrying this frame.
fn header_height(notice: bool, no_matches: bool) -> Pixels {
    let mut header = HEADER_HEIGHT;

    if notice {
        header += NOTICE_HEIGHT;
    }
    if no_matches {
        header += NO_MATCHES_HEIGHT;
    }

    header
}

/// `Screen - Liked` (`Jl2FO`): the account's liked tracks as a route of their
/// own.
pub struct Liked {
    /// The liked library, **shared** with the `Треки` tab until
    /// `collection-overview-tab` removes it. Not constructed here: one liked
    /// library is fetched once per session and an unlike is applied once.
    vm: Entity<LikedVm>,
    /// The navigator, for the header's back control and for a row menu's
    /// `Перейти к альбому`.
    app: Entity<AppVm>,
    /// Retained for the row menus, which route `Слушать далее` at the player.
    /// The ViewModel holds its own handle for the queue commands; this one exists
    /// so the menu does not reach through it for a command that is not this
    /// screen's.
    player: Entity<PlayerVm>,
    /// The focus an open row menu takes, so Escape reaches it.
    menu_focus: FocusHandle,
    /// Which row's context menu is open.
    ///
    /// View-owned rather than ViewModel-owned: signing out or refetching has no
    /// opinion about an open menu, and a ViewModel that carried it would have to.
    menu: MenuState,
    /// The filter field's buffer.
    ///
    /// Owned by the view rather than by an element, so it survives the header
    /// item being unmounted when the list is scrolled past it. The only writer
    /// in production is the user's keystroke; `InputEvent::Change` is the one
    /// path from the field to the ViewModel, and there is no path back.
    input: Entity<InputState>,
    /// The row-less bodies' scroll position.
    scroll_handle: ScrollHandle,
    /// The windowed list's own scroll position. A windowed list handles its own
    /// wheel events, so it cannot share the handle above — and it must not be
    /// nested inside anything that scrolls, or one notch would move two.
    list_scroll: VirtualListScrollHandle,
    /// Item sizes for the windowed list, memoised on what they describe.
    item_sizes: ItemSizes,
    /// Test-only: how many row items the windowed builder was asked to build on
    /// the last frame. The window bound is otherwise checkable only by eye.
    #[cfg(test)]
    built_rows: std::cell::Cell<usize>,
    /// Retained: dropping it would stop typing reaching the ViewModel, with
    /// nothing reporting it.
    _typing: Subscription,
    /// Retained: the scroll offset has to return to the top when the list about
    /// to render is a different list. Following the session is the *library's*
    /// job — `LikedVm` owns that watch, so two surfaces reading it do not each
    /// reload on the same transition.
    _session: Subscription,
}

impl Liked {
    pub fn new(
        vm: Entity<LikedVm>,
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
                // nothing.
                this.reset_scroll();
            }
        });

        // The transition, not every notify: `SessionVm` also carries the
        // playback limit, and recording one after an activation notifies this
        // observer too. Resetting there would throw the list back to the top
        // while the track was starting.
        let mut was_signed_in = session.read(cx).is_authenticated();
        let session_watch = cx.observe(&session, move |this: &mut Self, session, cx| {
            let signed_in = session.read(cx).is_authenticated();
            if signed_in == was_signed_in {
                return;
            }
            was_signed_in = signed_in;

            this.reset_scroll();
        });

        Self {
            vm,
            app,
            player,
            menu: MenuState::default(),
            menu_focus: cx.focus_handle(),
            input,
            scroll_handle: ScrollHandle::new(),
            list_scroll: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            #[cfg(test)]
            built_rows: std::cell::Cell::new(0),
            _typing: typing,
            _session: session_watch,
        }
    }

    /// Command: the route became this screen.
    ///
    /// Called by the shell from `RouteChanged`, which is the only thing this
    /// screen has to go on: the route carries no identity, so arrival *is* the
    /// event. Starting the load from `render` instead would request a redraw
    /// during the draw phase, where it is silently discarded.
    ///
    /// The field is cleared with the filter it was applying, for the reason
    /// `Playlist::open` clears its own: returning to a screen that silently
    /// shows 3 of 128 rows is a screen that looks broken.
    pub fn arrive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.reset_scroll();
        self.vm.update(cx, |vm, cx| vm.load(cx));
    }

    /// The header: a back control and the name of the destination it returns to.
    ///
    /// The crumb is **derived** from the rail's route rather than written out, so
    /// the title, the lit pill and back all read one value and cannot disagree —
    /// which is what stops a second entry point from making the crumb lie.
    fn header(&self, cx: &Context<Self>) -> PageHeader {
        let title = self.app.read(cx).rail_route().title();
        let app = self.app.clone();

        PageHeader::new(title).back(move |_, _, cx| {
            app.update(cx, |app, cx| app.back(cx));
        })
    }

    /// Command: the trigger's own click, which is a toggle.
    ///
    /// Takes the window because opening moves focus to the popup: Escape is
    /// dispatched from the focused element outwards, and a row inside a windowed
    /// list is not on that path otherwise.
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

    /// Send both bodies back to the top.
    ///
    /// Both handles, because which one is in force depends on what is rendering.
    /// This is the only place either offset is written, so no hydration batch and
    /// no unlike can move the list — the three callers are an arrival, a session
    /// change and a change of filter, which are exactly the cases where the
    /// previous offset means nothing.
    fn reset_scroll(&mut self) {
        self.scroll_handle.set_offset(Point::default());
        self.list_scroll.set_offset(Point::default());
    }

    /// Forward a chip's intent, then reset the offset.
    ///
    /// The same two steps a keystroke takes, for the same reason: the list about
    /// to render is a different list, so the previous offset describes nothing.
    /// The command itself belongs to the ViewModel; this method is the forward
    /// and the scroll, which is the part that really is the view's.
    fn select_genre(&mut self, genre: Option<String>, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.select_genre(genre, cx));
        self.reset_scroll();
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
    /// The only writer of the buffer besides [`Self::arrive`]'s clear, and it is
    /// test-only: it exists so a test exercises the real path — buffer,
    /// `InputEvent::Change`, the view's subscription, the command — rather than
    /// calling the command directly and proving nothing about the wiring.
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
}

impl Render for Liked {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Both reads are subscriptions: a command's notify repaints this screen,
        // and so does a session change.
        let (library, notice) = {
            let vm = self.vm.read(cx);
            (vm.library().clone(), vm.notice())
        };
        let signed_in = SessionVm::global(cx).read(cx).is_authenticated();
        let header = self.header(cx);

        // The library decides the branch, not the filtered set: a filter that
        // matches nothing still draws the hero and the field, because the field
        // is the only way out of that state.
        if signed_in && library.has_playable_rows() {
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

            return windowed_crumb_page(
                header,
                "liked-body",
                &self.list_scroll,
                cx,
                move |cx: &mut Context<Self>| {
                    let mut list = v_virtual_list(
                        cx.entity(),
                        "liked-tracks",
                        sizes,
                        move |this, range, _window, cx| {
                            // Test-only, and not observable state: the window bound
                            // is what windowing exists to deliver, and nothing else
                            // can see it. Index 0 is the header item, so only
                            // indices past it are rows.
                            #[cfg(test)]
                            this.built_rows
                                .set(range.clone().filter(|index| *index > 0).count());

                            // Read through rather than capture: the closure outlives
                            // this frame, and the library it should describe is
                            // whichever one is current when it runs.
                            let (notice, filtered, rows, chips, genre, ids, meta) = {
                                let vm = this.vm.read(cx);
                                (
                                    vm.notice(),
                                    vm.is_filtered(),
                                    vm.visible_rows(),
                                    vm.genre_chips(),
                                    vm.genre().map(ToString::to_string),
                                    vm.visible_ids(),
                                    vm.meta_parts(cx),
                                )
                            };
                            let view = Visible {
                                filtered,
                                rows: &rows,
                                chips: &chips,
                                genre: genre.as_deref(),
                                ids: &ids,
                                app: &this.app,
                                player: &this.player,
                                menu: &this.menu,
                                menu_focus: &this.menu_focus,
                            };

                            range
                                .map(|index| item(index, notice, &meta, &view, &input, cx))
                                .collect::<Vec<_>>()
                        },
                    )
                    // The padding a scrolling column would have applied. It lives on
                    // the list so the list's own scrollbar sits at the edge of the
                    // card rather than inside the inset.
                    .px(BODY_PADDING_X)
                    .pb(BODY_PADDING_BOTTOM)
                    .track_scroll(&list_scroll);

                    // Vertical only. `v_virtual_list` installs `overflow_scroll`
                    // on *both* axes and measures item 0 at min-content width
                    // (`virtual_list.rs:365`, `:310`) to size its content — and
                    // the header item's min-content is the field plus every
                    // `flex_none` chip, wider than a narrow window. Left as is,
                    // a horizontal wheel over the chips dragged the whole list
                    // sideways by that excess. There is no fluent setter for one
                    // axis of an existing refinement, so it is written directly,
                    // as the Home rail writes `restrict_scroll_to_axis`.
                    list.style().overflow.x = Some(gpui::Overflow::Hidden);

                    list.into_any_element()
                },
            )
            .into_any_element();
        }

        // Loading, failed, empty and the anonymous invitation: each is a fixed
        // amount of content, so they take the ordinary scrolling column.
        // `render-performance` requires windowing for exactly the surfaces whose
        // length a service decides, and no more.
        crumb_page(header, "liked-body", &self.scroll_handle, cx, move |cx| {
            vec![body(&library, signed_in, cx)]
        })
        .into_any_element()
    }
}

/// What the filter leaves on screen, as the header item and the rows both read
/// it.
struct Visible<'a> {
    /// Whether either filter is in force. Decides which number the metadata line
    /// states and which ids the actions queue.
    filtered: bool,
    rows: &'a Rc<[TrackSummary]>,
    /// The genre chips to draw after `"Всё"`. Empty draws **no** chip row: a
    /// lone `"Всё"` is a control that filters nothing.
    chips: &'a Rc<[GenreChip]>,
    /// The selected genre id, `None` for `"Всё"`.
    genre: Option<&'a str>,
    /// The ids the hero's actions queue. Not derivable from `rows`: metadata is
    /// hydrated in batches, so an unfiltered list holds every id long before it
    /// holds every row, and `Слушать далее` queues ids.
    ids: &'a Rc<[String]>,
    /// Borrowed for the row's menu, which routes `Перейти к альбому` at the
    /// navigator and `Слушать далее` at the player.
    app: &'a Entity<AppVm>,
    player: &'a Entity<PlayerVm>,
    /// Which row's menu is open, so the row that owns it draws its open form.
    menu: &'a MenuState,
    /// The focus an open menu takes.
    menu_focus: &'a FocusHandle,
}

/// One item of the windowed list: the header block, then one track row each.
fn item(
    index: usize,
    notice: Option<&'static str>,
    meta: &[String],
    view: &Visible<'_>,
    input: &Entity<InputState>,
    cx: &mut Context<Liked>,
) -> AnyElement {
    if index == 0 {
        return header_item(notice, meta, view, input, cx);
    }

    let row_index = index - 1;

    // The item count comes from the size vector, which is built from the row
    // count in the same frame — but a batch can land between the two, so a
    // missing row is a possibility rather than an impossibility.
    let Some(track) = view.rows.get(row_index) else {
        return div().w_full().h(TRACK_ROW_HEIGHT).into_any_element();
    };

    row(track, row_index, view, cx)
}

/// The chip row's own height. Shorter than the Filter Row it sits in, so it
/// centres inside it and adds nothing to [`header_height`].
const CHIP_ROW_HEIGHT: Pixels = px(28.);

/// `"Всё"`: the label for no genre at all.
///
/// The view's, not the model's. It is not a genre, and putting it among the
/// chips would make every caller strip it back out to ask whether there is
/// anything to filter by.
const ALL_GENRES: &str = "Всё";

/// The design's Genre Chips (`Jl2FO`), drawn only when there is a genre to name.
///
/// `min_w_0()` behind `flex_none` chips, and the row scrolls **itself** along
/// x: on a window too narrow for every chip the overflow clips inside the row
/// rather than pushing the Filter Row past the content card, and a horizontal
/// wheel over the row brings the clipped chips in — the same shape as the Home
/// rail. `restrict_scroll_to_axis`, for the reason the rail records: without
/// it GPUI turns a vertical notch over the row into sideways travel, and the
/// list beneath scrolls too. The cap is a count rather than a measurement, for
/// the reason [`crate::model::GENRE_CHIP_CAP`] records.
fn genre_row(
    chips: &Rc<[GenreChip]>,
    selected: Option<&str>,
    cx: &mut Context<Liked>,
) -> impl IntoElement {
    let mut row = h_flex()
        .id("genre-chips")
        .min_w_0()
        .h(CHIP_ROW_HEIGHT)
        .items_center()
        .gap(theme::SPACE_XS)
        .child(
            // The ids are the service's genre ids, never the titles: two
            // catalogue entries can share a title, and an `ElementId` that
            // collided would give one chip another's click.
            FilterChip::new("genre-all", ALL_GENRES)
                .raised()
                .active(selected.is_none())
                .on_click(cx.listener(|this, _, _window, cx| this.select_genre(None, cx))),
        );

    for chip in chips.iter() {
        let id = chip.id.clone();

        row = row.child(
            FilterChip::new(
                SharedString::from(format!("genre-{id}")),
                SharedString::from(chip.title.clone()),
            )
            .raised()
            .active(selected == Some(id.as_str()))
            .on_click(
                cx.listener(move |this, _, _window, cx| this.select_genre(Some(id.clone()), cx)),
            ),
        );
    }

    row.style().restrict_scroll_to_axis = Some(true);
    row.overflow_x_scroll()
        // A trackpad swipe is never purely horizontal: a few px of vertical
        // noise ride along, and GPUI's scroll listeners are bubble-phase with
        // no stop of their own, so the list beneath applied that noise on every
        // sideways swipe over the chips. Dispatch runs the row's own offset
        // listener before this one (`div.rs` registers `on_scroll_wheel`
        // listeners before `paint_scroll_listener`, and bubble iterates in
        // reverse), so by the time this runs the row has scrolled and what is
        // stopped is only the ancestors' turn. A vertical-dominant gesture
        // still propagates, so a notch over the row scrolls the list.
        .on_scroll_wheel(|event, window, cx| {
            let delta = event.delta.pixel_delta(window.line_height());
            if delta.x.abs() >= delta.y.abs() {
                cx.stop_propagation();
            }
        })
}

/// The hero and the filter row, plus whatever else item 0 is carrying.
fn header_item(
    notice: Option<&'static str>,
    meta: &[String],
    view: &Visible<'_>,
    input: &Entity<InputState>,
    cx: &mut Context<Liked>,
) -> AnyElement {
    let tokens = theme::tokens(cx);

    v_flex()
        .w_full()
        .child(
            h_flex()
                .w_full()
                .h(HERO_SIZE + BODY_GAP)
                .items_start()
                .child(hero(meta, view, cx)),
        )
        .child(
            // The design's own Filter Row: the field, then the genre chips.
            h_flex()
                .w_full()
                .h(FILTER_HEIGHT + BODY_GAP)
                .items_start()
                .child(
                    h_flex()
                        .w_full()
                        .h(FILTER_HEIGHT)
                        .items_center()
                        .gap(theme::SPACE_M)
                        .child(
                            div()
                                .flex_none()
                                .w(FILTER_WIDTH)
                                .child(FilterField::new(input)),
                        )
                        .when(!view.chips.is_empty(), |this| {
                            this.child(genre_row(view.chips, view.genre, cx))
                        }),
                ),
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
            // Not the empty-library copy: the library is not empty, and nothing
            // failed, so no retry is offered either.
            this.child(div().w_full().h(NO_MATCHES_HEIGHT).child(two_lines(
                NO_MATCHES,
                NO_MATCHES_DETAIL,
                &tokens,
            )))
        })
        .into_any_element()
}

/// `Playlist Hero` from `Screen - Liked` (`Jl2FO`).
fn hero(meta: &[String], view: &Visible<'_>, cx: &mut Context<Liked>) -> AnyElement {
    let tokens = theme::tokens(cx);
    let key = SharedString::from(HERO_MENU);
    let menu_open = view.menu.is_open(&key);
    let menu = ContextMenu::new(HERO_MENU, hero_menu_items(view, cx))
        .focus(view.menu_focus.clone())
        .on_dismiss({
            let view = cx.entity();
            let key = key.clone();
            move |window, cx| {
                view.update(cx, |this, cx| this.close_menu(&key, window, cx));
            }
        });

    h_flex()
        .w_full()
        .h(HERO_SIZE)
        .items_end()
        .gap(theme::SPACE_L)
        .child(
            // The cover is the token and the glyph, not an image: the liked
            // library has no `cover_uri` and no request is issued to obtain one.
            div()
                .flex_none()
                .size(HERO_SIZE)
                .rounded(theme::RADIUS_L)
                .bg(tokens.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    // `svg()` rasterises to an alpha mask tinted by the
                    // element's own text colour, and `accent` is
                    // theme-independent — so its foreground has to be too.
                    svg()
                        .path(AppIcon::Heart.path())
                        .size(HERO_GLYPH)
                        .flex_none()
                        .text_color(theme::Tokens::light().text_primary),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .justify_end()
                .gap(theme::SPACE_S)
                .child(
                    div()
                        .type_scale(theme::TEXT_MICRO)
                        .text_color(tokens.text_tertiary)
                        .child(KICKER),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .type_scale(theme::TEXT_HERO)
                        .text_color(tokens.text_primary)
                        .child(HERO_TITLE),
                )
                .child(
                    div()
                        .w_full()
                        // One line, because the hero's height is declared to a
                        // windowed list and a second line would overflow it.
                        .truncate()
                        .type_scale(theme::TEXT_BODY)
                        .text_color(tokens.text_secondary)
                        .child(DESCRIPTION),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .type_scale(theme::TEXT_SMALL)
                        .text_color(tokens.text_tertiary)
                        .child(SharedString::from(meta.join(" · "))),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(theme::SPACE_S)
                        .child(
                            h_flex()
                                .id("liked-play")
                                .flex_none()
                                .items_center()
                                .gap(theme::SPACE_XS)
                                .px(px(18.))
                                .py(px(9.))
                                .rounded(PILL_RADIUS)
                                .bg(tokens.accent)
                                .cursor_pointer()
                                .hover(|this| this.opacity(0.9))
                                .child(
                                    svg()
                                        .path(AppIcon::Play.path())
                                        .size(px(15.))
                                        .flex_none()
                                        .text_color(theme::Tokens::light().text_primary),
                                )
                                .child(
                                    div()
                                        .type_scale(theme::TEXT_BODY_STRONG)
                                        .text_color(theme::Tokens::light().text_primary)
                                        .child(PLAY),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.vm.update(cx, |vm, cx| vm.play(0, cx));
                                })),
                        )
                        // The Shuffle button: 34 round, `bg-sunken`, the
                        // `shuffle` glyph at 15 in `text-primary`. A fresh
                        // random start every time — never a toggle, so it is
                        // drawn in no selected state and carries no active
                        // rendering.
                        .child(
                            div()
                                .id("liked-shuffle")
                                .flex_none()
                                .size(ROUND_ACTION)
                                .rounded_full()
                                .bg(tokens.bg_sunken)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|this| this.opacity(0.9))
                                .child(
                                    svg()
                                        .path(AppIcon::Shuffle.path())
                                        .size(px(15.))
                                        .flex_none()
                                        .text_color(tokens.text_primary),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.vm.update(cx, |vm, cx| vm.play_shuffled(cx));
                                })),
                        )
                        // The More button, and the popup it opens. Drawn only
                        // when the menu has something in it: a trigger that
                        // opens an empty popup is the same defect as a control
                        // that does nothing, which is why the playlist hero
                        // ships without one at all.
                        .when(!menu.is_empty(), |this| {
                            this.child(
                                div()
                                    .id("liked-more")
                                    .debug_selector(|| "liked-more-trigger".to_string())
                                    .relative()
                                    .flex_none()
                                    .size(ROUND_ACTION)
                                    .rounded_full()
                                    .bg(tokens.bg_sunken)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|this| this.opacity(0.9))
                                    .child(
                                        svg()
                                            .path(AppIcon::Ellipsis.path())
                                            .size(MORE_ICON)
                                            .flex_none()
                                            .text_color(tokens.text_secondary),
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_menu(HERO_MENU.into(), window, cx);
                                    }))
                                    // The anchor point, and nothing else: a
                                    // zero-sized box at the button's
                                    // bottom-right, so the popup's top-right
                                    // lands on the button's right edge just
                                    // below it. Every other decision about the
                                    // popup is `ContextMenu`'s.
                                    .when(menu_open, |this| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .right_0()
                                                .bottom_0()
                                                .w(px(0.))
                                                .h(px(0.))
                                                .child(menu),
                                        )
                                    }),
                            )
                        }),
                ),
        )
        .into_any_element()
}

/// The hero's own actions, in the order the design draws them.
///
/// Both are conditional, and an unavailable one is *absent* rather than drawn
/// inert — the rule the track menu already follows and the reason the playlist
/// hero draws no `⋯` at all. Everything a reference client puts on a playlist's
/// menu and this app cannot perform — `Поделиться`, `Добавить в плейлист`,
/// `Скачать`, `Удалить` — is absent for the same reason.
fn hero_menu_items(view: &Visible<'_>, cx: &mut Context<Liked>) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();
    let key = SharedString::from(HERO_MENU);

    // Group 1. Needs something to queue: the ids the hero's `Слушать` plays.
    if !view.ids.is_empty() {
        let view_entity = cx.entity();
        let key = key.clone();
        items.push(ContextMenuItem::new(
            ElementId::Name("liked-hero-play-next".into()),
            AppIcon::PlayNext,
            PLAY_NEXT,
            1,
            move |_, window, cx| {
                let key = key.clone();
                view_entity.update(cx, |this, cx| {
                    let ids = this.vm.read(cx).visible_ids();
                    this.player
                        .update(cx, |player, cx| player.play_next_all(ids, cx));
                    this.close_menu(&key, window, cx);
                });
            },
        ));
    }

    // Group 2. Needs a login: the liked playlist's public address is keyed by
    // it, and a blank one composes `users//playlists/3`, which is not a link.
    if let Some(url) = SessionVm::global(cx)
        .read(cx)
        .account_login()
        .and_then(ymapi::liked_playlist_url)
    {
        let view_entity = cx.entity();
        items.push(ContextMenuItem::new(
            ElementId::Name("liked-hero-copy-link".into()),
            AppIcon::Link,
            COPY_LINK,
            2,
            move |_, window, cx| {
                let key = key.clone();
                let url = url.clone();
                view_entity.update(cx, |this, cx| {
                    // Silent, and stated as such: the app has no toast, no
                    // snackbar and no banner outside a screen's own notice row,
                    // and inventing one under a menu item would be a new
                    // cross-cutting surface arriving as a side effect. Closing
                    // the menu is the same feedback the platform's own menus
                    // give for a copy.
                    cx.write_to_clipboard(ClipboardItem::new_string(url));
                    this.close_menu(&key, window, cx);
                });
            },
        ));
    }

    items
}

/// One liked track, wired exactly as the `Треки` tab wires it.
fn row(
    track: &TrackSummary,
    row_index: usize,
    view: &Visible<'_>,
    cx: &mut Context<Liked>,
) -> AnyElement {
    let like_id = track.id.clone();
    let row_id = SharedString::from(format!("liked-{}", track.id));
    // Every row here is a liked track the user is signed in to have liked, so
    // the menu's like pair is always offered — the condition the pair is gated
    // on is the one the heart is gated on.
    let menu = track_menu_items(
        &row_id,
        track,
        TrackMenuContext {
            likeable: true,
            // The dislike writes the *other* set, which is guarded on its own
            // and can fail while the likes stand.
            dislikeable: dislikeable(cx),
            player: view.player,
            app: Some(view.app),
        },
    );
    let menu_row = row_id.clone();
    let dismiss_row = row_id.clone();

    TrackRow::new(row_id.clone(), track.title.clone())
        .artist(track.artists.clone())
        .duration(track.duration)
        // `Row` (100×100) covers the 40 px box at 2×. Only the rows the windowed
        // list builds for the current range reach this line, so the request
        // count follows the viewport, not the library.
        .cover(
            track
                .cover_uri
                .as_deref()
                .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
        )
        // Every row here is, by construction, a liked track: the outlined heart
        // appears nowhere on this screen.
        .liked(true)
        // The queue is read from the ViewModel at the moment of the click, so a
        // row plays the list as it is then — the visible ids in the rendered
        // order, from this row's index in them.
        .on_activate(cx.listener(move |this, _, _, cx| {
            this.vm.update(cx, |vm, cx| vm.play(row_index, cx));
        }))
        // The heart is not this screen's command. `LikesVm` owns the answer to
        // "is this liked" for the whole app, so the toggle goes there and this
        // list takes the row out when the event comes back.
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
        // not also activate the row it landed on. Not `cx.listener`: a dismissal
        // carries no click event.
        .on_menu_dismiss({
            let view = cx.entity();
            move |window, cx| {
                view.update(cx, |this, cx| this.close_menu(&dismiss_row, window, cx));
            }
        })
        .into_any_element()
}

/// The four bodies that draw no rows.
///
/// Each has its own rendering and none is dressed up as another: an empty
/// library never reads as a failure, and a failure never reads as an empty
/// library. The header and its back control are drawn above every one of them,
/// so the screen is always one activation from being left.
fn body(library: &LibraryState, signed_in: bool, cx: &mut Context<Liked>) -> AnyElement {
    let tokens = theme::tokens(cx);

    if !signed_in {
        // Removal, not a disabled list: the account-bound content is absent and
        // an invitation with a route into sign-in takes its place. No hero, no
        // actions, no filter row and no count.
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
                BorderedButton::new("liked-sign-in", SIGN_IN).on_click(cx.listener(
                    |_, _, _, cx| {
                        SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
                    },
                )),
            )
            .into_any_element();
    }

    if library.has_failed() {
        // `cloud-off` and a retry. The icon and the action are what separate
        // this from the empty library below it; the wording alone never was.
        return EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
            .detail(CONNECTION_HINT)
            .action(
                PillButton::primary("liked-retry", RETRY).on_click(cx.listener(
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
        // The `heart` specimen, and no action: nothing failed, so there is
        // nothing to retry, and the detail line already says what fills the list.
        return EmptyState::new(AppIcon::Heart, EMPTY_TITLE)
            .detail(EMPTY_DETAIL)
            .into_any_element();
    }

    // Idle and Loading both mean the list is on its way: the ids are fetched by
    // `LikesVm` and this screen is `Idle` until its own load has run, which the
    // shell starts on arrival. The rows in the shape they will land in, with no
    // sentence beside them — the skeleton already says the list is coming, and
    // it says it in the place the list will occupy.
    debug_assert!(
        !library.has_playable_rows(),
        "a loaded library reached the scrolling column instead of the windowed list"
    );

    SkeletonList::new("liked-skeleton", SKELETON_ROWS).into_any_element()
}

/// A title line over a supporting line — the shape the no-match and invitation
/// bodies share.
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
mod tests {
    use gpui::Size;

    use super::*;

    /// The header item with neither a notice nor a no-match block: the hero, the
    /// filter row, and the body gap below each.
    const HEADER_BLOCK: Pixels = px(152. + 19. + 34. + 19.);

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

    /// The chip row centres inside the Filter Row rather than adding to it. A
    /// row taller than the 34 px it sits in would overflow a size the windowed
    /// list was already promised, and nothing would report it — the list draws
    /// item 0 at the declared height whatever it holds.
    #[test]
    fn the_chip_row_fits_inside_the_filter_row_it_sits_in() {
        assert!(
            CHIP_ROW_HEIGHT <= FILTER_HEIGHT,
            "the chips are taller than the Filter Row, so item 0 now overflows"
        );
        assert_eq!(
            header_height(false, false),
            HEADER_HEIGHT,
            "the chip row changed the header item's declared height"
        );
    }

    /// The hero's declared height is what bounds every child inside it, so it is
    /// the sum of the children's own declared heights and nothing else.
    #[test]
    fn the_header_item_declares_what_it_holds() {
        assert_eq!(
            HEADER_HEIGHT,
            HERO_SIZE + BODY_GAP + FILTER_HEIGHT + BODY_GAP
        );
        assert_eq!(header_height(false, false), HEADER_HEIGHT);
        assert_eq!(header_height(true, false), HEADER_HEIGHT + NOTICE_HEIGHT);
        assert_eq!(
            header_height(false, true),
            HEADER_HEIGHT + NO_MATCHES_HEIGHT
        );
    }

    /// The vector `v_virtual_list` consumes is one `Size` per item, so rebuilding
    /// it in `render` would be a row-count-sized allocation on every frame.
    #[test]
    fn the_size_vector_is_not_rebuilt_per_frame() {
        let mut memo = ItemSizes::default();

        let first = sizes_for(&mut memo, 1370, false, false);
        let second = sizes_for(&mut memo, 1370, false, false);

        assert!(
            Rc::ptr_eq(&first, &second),
            "the size vector was rebuilt for an unchanged list"
        );

        let with_notice = sizes_for(&mut memo, 1370, true, false);
        assert!(
            !Rc::ptr_eq(&first, &with_notice),
            "the notice appearing reused the sizes that had no room for it"
        );
    }
}
