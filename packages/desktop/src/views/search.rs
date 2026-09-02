use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton, EmptyState, FilterChip,
    LoadingLine, PROVISIONAL_NOTE, PageContainer, PageContent, PageHeader, PillButton,
    SEARCH_PLACEHOLDER, SKELETON_ROWS, SearchField, ShelfCard, SkeletonList, TRACK_ROW_HEIGHT,
    TrackRow, TrailingControl, TypeScaleExt as _, VerticalOnly as _, theme,
};
use ymapi::{CoverSize, TrackSummary};

// The failure detail is shared: the remedy is the same on every surface that
// can fail, so `copy.rs` owns the sentence and this view names it locally.
use super::{MenuState, TrackMenuContext, dislikeable, track_menu_items};
use crate::copy::{CONNECTION_HINT as FAILED_DETAIL, RETRY};
use crate::model::{self, MoreState, Route, SearchHistoryEntry, SearchHistoryStore, SearchState};
use crate::viewmodel::{
    AppVm, LikesVm, PlayerVm, SearchBackend, SearchHistoryVm, SearchVm, SessionVm,
};
use crate::windowed::{ItemSizes, reached_end};

/// Copy the design draws.
const TITLE: &str = "Поиск";
const HISTORY_TITLE: &str = "История поиска";
const HISTORY_CLEAR: &str = "Очистить";
const POPULAR_TITLE: &str = "Часто ищут";

/// Copy this change adds beyond what the design draws. Recorded in the change's
/// `design.md`; every string here is reproduced from that table verbatim.
const RESULTS_TITLE: &str = "Треки";
const EMPTY_TITLE: &str = "Ничего не нашлось";
const EMPTY_DETAIL: &str = "Попробуйте другой запрос";
/// The empty state's one action (design §12.4): it clears the field, which
/// returns the route to its idle body rather than re-running the same query
/// that already matched nothing.
const EMPTY_CLEAR: &str = "Очистить запрос";
const FAILED_TITLE: &str = "Не удалось выполнить поиск";
const PROVISIONAL_TITLE: &str = "Пока ищем только треки";
/// `{}` takes the selected chip's own label, so the body names the filter the
/// user picked rather than apologising in general.
const PROVISIONAL_DETAIL: &str = "Фильтр «{}» ещё не готов";
/// The extension footer's two strings, and the only copy paging adds.
///
/// A footer says what a whole-screen state cannot: the skeleton list the
/// pending state renders describes a screen with no rows on it, and drawing it
/// under twenty visible results would claim the results were gone.
const MORE_LOADING: &str = "Загружаем ещё";
const MORE_FAILED: &str = "Не удалось загрузить ещё";

/// The `"Часто ищут"` cards: designed content with no source behind it.
///
/// The vendored crate's search API is `get_search` and `get_search_suggestion`
/// and nothing else (`yandex-music-0.7.0/src/api/search/mod.rs:1-2`) — there is
/// no trending or popular-queries endpoint anywhere in it — so these six are
/// drawn with the provisional treatment and issue no request, exactly as
/// `"Недавно прослушанное"` does on Home.
const POPULAR: [(&str, &str); 6] = [
    ("Скриптонит", "Исполнитель"),
    ("Хиты 2020-х", "Плейлист"),
    ("Земфира", "Исполнитель"),
    ("Инди-волна", "Плейлист"),
    ("Aigel", "Исполнитель"),
    ("Новинки недели", "Плейлист"),
];

/// The card width Home uses, not the design's `fill_container`.
///
/// `ShelfCard`'s text column is laid out at an absolute width on purpose:
/// `w_full()` triggers the taffy aspect-ratio collapse the component documents
/// (`packages/ui/src/shelf_card.rs:200-245`).
const POPULAR_CARD_WIDTH: gpui::Pixels = px(140.);

/// Gap between the six cards (design §11).
const POPULAR_GAP: gpui::Pixels = px(19.);

/// Album and playlist results are laid out as the same six-across grid the
/// discovery cards use, at the same width and gap: a result card and a
/// `"Часто ищут"` card are the same card, and a user's eye should not have to
/// re-learn the row when the chip changes.
const ENTITIES_PER_ROW: usize = 6;
const ENTITY_GAP: gpui::Pixels = POPULAR_GAP;
const ENTITY_ROW_GAP: gpui::Pixels = px(24.);

/// Gap between the type chips (design §11).
///
/// The design's own 8, written out because it is deliberately not a value in
/// the numeric scale — the nearest token, `SPACE_XS`, is 7.
const CHIP_GAP: gpui::Pixels = px(8.);

/// One chip's height (design §11), declared here because the windowed list has
/// to be told item 0's height in advance and `FilterChip` draws it as a literal
/// (`packages/ui/src/filter_chip.rs:124`) rather than exporting it.
///
/// Restated rather than reached for across the crate boundary because
/// `packages/ui` is untouched by this change. The test
/// `the_declared_item_heights_are_the_drawn_geometry` is what ties the two
/// together and fails if the widget moves.
const CHIP_HEIGHT: Pixels = px(28.);

/// Item 0's height: the chip row, the `"Треки"` heading, and the gaps the
/// scrolling column used to draw around them.
///
/// Making the chip row an item rather than a sibling above the list is what
/// keeps the shipped requirement that it scrolls away with the content — and it
/// is the whole reason this list is `v_virtual_list` and not `uniform_list`,
/// which would have forced an item that is not row-height outside the scroller
/// and pinned it.
///
/// 28 chips + 19 gap + 18 heading (`TEXT_SECTION_TITLE` is 15 × 1.2) + 19 gap
/// before the first row = 84.
const HEADER_HEIGHT: Pixels = px(84.);

/// The extension footer's height, the same in both states it is drawn in.
///
/// One declared height, so it is one constant: the loading line and the failure
/// line with its retry control occupy the same box, and the taller of the two
/// sets it. The retry control is 8 + 8 padding, a 1 px border either side and a
/// 17.55 line box — 35.55, so 36 — under the 19 px gap that separates it from
/// the last row. A footer that drew taller than this would not panic; the
/// scroll extent would simply drift, which is why it is pinned by a test.
const FOOTER_HEIGHT: Pixels = px(55.);

/// This list's shape, in the form [`ItemSizes`] takes it: a header item, one
/// item per row, and the footer when there is one.
///
/// Named rather than spelled out at the call site, so `render` and the tests
/// that pin the vector's contents cannot describe different lists.
fn item_shape(footer: bool) -> (&'static [Pixels], &'static [Pixels]) {
    const HEADER: &[Pixels] = &[HEADER_HEIGHT];
    const FOOTER: &[Pixels] = &[FOOTER_HEIGHT];
    const NONE: &[Pixels] = &[];

    (HEADER, if footer { FOOTER } else { NONE })
}

/// A row's activation handler, handed to a test that has no element to click.
#[cfg(test)]
type ClickHandler = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

/// The Search route: one field, one query, one answer, in a place of its own.
///
/// Root-owned by `AppLayout`, so the query, the chip and the results survive
/// leaving the route and coming back. The editing buffer is view-owned rather
/// than ViewModel state, the way a focus handle is; the query is state on a
/// ViewModel. The one-way sync between
/// them is the single rule here — the field is the source of truth for what is
/// displayed, the ViewModel for what was searched, and only the field writes to
/// the ViewModel.
pub struct Search {
    vm: Entity<SearchVm>,
    /// Where an activated album or playlist result goes. Held rather than
    /// reached for, exactly as `Collection` holds it: "what does opening an
    /// entity mean" is one answer, and two navigators would be two.
    app: Entity<AppVm>,
    /// The focus an open row menu takes, so Escape reaches it.
    menu_focus: FocusHandle,
    /// Which result row's context menu is open.
    menu: MenuState,
    history: Entity<SearchHistoryVm>,
    input: Entity<InputState>,
    /// Where an activated result goes. Search does not decide what playing
    /// means; it hands the track over and the player applies its own rules.
    player: Entity<PlayerVm>,
    /// Render-local: a scroll position belongs to this instance of the view, and
    /// it is the only thing that carries the offset across a route switch.
    ///
    /// **One handle, both body forms.** The results state scrolls through the
    /// windowed list and the five design-length states scroll through
    /// `PageContent`'s column, and this serves each: `VirtualListScrollHandle`
    /// `Deref`s to `ScrollHandle` (`gpui-component-0.5.1/src/virtual_list.rs:74`),
    /// so `PageContent::new(id, &handle)` compiles unchanged by coercion and
    /// sending the body back to the top stays one `set_offset` call rather than
    /// becoming an item-index operation. Element state is dropped for an element
    /// not rendered last frame, so the offset has to live here to survive a form
    /// swap at all.
    scroll_handle: VirtualListScrollHandle,
    /// Item sizes for the windowed list, memoised on what they describe. See
    /// [`ItemSizes`]; not observable state.
    item_sizes: ItemSizes,
    /// Test-only: how many row items the windowed builder was asked to build on
    /// the last frame.
    ///
    /// Not observable state — nothing reads it but a `#[gpui::test]`, and
    /// writing it cannot change what anything renders. It exists because the
    /// window bound is otherwise checkable only by eye: the point of windowing
    /// is that this number stays small however many pages have accumulated, and
    /// that is exactly the kind of property that regresses silently.
    #[cfg(test)]
    built_rows: std::cell::Cell<usize>,
    /// Retained: dropping it silently stops delivery, and typing would then stop
    /// reaching the ViewModel with nothing reporting it.
    _typing: Subscription,
}

impl Search {
    pub fn new(
        app: Entity<AppVm>,
        player: Entity<PlayerVm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(
            app,
            player,
            SearchBackend::live(),
            SearchHistoryStore::new(),
            window,
            cx,
        )
    }

    /// The same view against a backend and a store the caller supplies.
    ///
    /// The two seams a headless test needs: the network, and the file. Without
    /// the store seam a test would record into the developer's own
    /// `search-history.json`.
    #[cfg(test)]
    pub(crate) fn with_parts(
        app: Entity<AppVm>,
        player: Entity<PlayerVm>,
        backend: SearchBackend,
        store: SearchHistoryStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(app, player, backend, store, window, cx)
    }

    fn build(
        app: Entity<AppVm>,
        player: Entity<PlayerVm>,
        backend: SearchBackend,
        store: SearchHistoryStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(SEARCH_PLACEHOLDER)
                // Escape empties the buffer, which emits `Change` — so Escape
                // travels the same path as deleting the last character by hand,
                // and only while the field owns focus.
                .clean_on_escape()
        });

        let vm = cx.new(|_| SearchVm::new(backend));
        let history = cx.new(|_| SearchHistoryVm::new(store));

        let typing = cx.subscribe(&input, {
            let vm = vm.clone();
            let history = history.clone();

            move |this: &mut Self, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value().to_string();
                    vm.update(cx, |vm, cx| vm.query_changed(query, cx));

                    // The list about to render is a different list, so the old
                    // offset describes nothing — and it survives the swap by
                    // design, so without this a user four hundred rows into one
                    // query would land past the end of a twenty-row one.
                    // Appending never touches the offset; only starting over
                    // does.
                    this.reset_scroll();
                }

                // A commit, not a submit: the debounced search for this exact
                // text has already run or is already scheduled, so this issues
                // nothing. `secondary` is ignored — there is no second Enter
                // behaviour on this screen.
                InputEvent::PressEnter { .. } => {
                    let Some(text) = vm.read(cx).committed_query().map(str::to_string) else {
                        return;
                    };

                    history.update(cx, |history, cx| {
                        history.record(SearchHistoryEntry::Query { text }, cx);
                    });
                }

                InputEvent::Focus | InputEvent::Blur => {}
            }
        });

        Self {
            menu: MenuState::default(),
            menu_focus: cx.focus_handle(),
            vm,
            app,
            history,
            input,
            player,
            scroll_handle: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            #[cfg(test)]
            built_rows: std::cell::Cell::new(0),
            _typing: typing,
        }
    }

    /// Send the body back to the top, whichever form is in force.
    ///
    /// One handle, so one call — and the only place the offset is written, so
    /// no arriving page and no repaint can move the list under the reader.
    fn reset_scroll(&self) {
        self.scroll_handle.set_offset(Point::default());
    }

    /// Command: the user picked a different chip.
    ///
    /// Routed through the view rather than straight to the ViewModel because a
    /// new scope is a new result set, and the offset that described the old one
    /// has to go with it.
    fn scope_changed(&mut self, scope: model::SearchScope, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.scope_changed(scope, cx));
        self.reset_scroll();
    }

    /// Command: run the current query again, from the failure body's retry.
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.retry(cx));
        self.reset_scroll();
    }

    /// The query and its outcome, for a test that drives the route.
    #[cfg(test)]
    pub(crate) fn vm(&self) -> &Entity<SearchVm> {
        &self.vm
    }

    /// The committed history, for a test that drives the route.
    #[cfg(test)]
    pub(crate) fn history(&self) -> &Entity<SearchHistoryVm> {
        &self.history
    }

    /// The editing buffer, for a test that reads what a history row wrote.
    #[cfg(test)]
    pub(crate) fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    /// How many row items the windowed builder was asked for on the last frame.
    #[cfg(test)]
    pub(crate) fn built_rows(&self) -> usize {
        self.built_rows.get()
    }

    /// The body's current scroll offset, for a test that proves a reset.
    #[cfg(test)]
    pub(crate) fn scroll_offset_for_test(&self) -> Point<gpui::Pixels> {
        self.scroll_handle.offset()
    }

    /// Move the body's offset, so a test has something to prove a reset against.
    #[cfg(test)]
    pub(crate) fn scroll_to_for_test(&self, offset: Point<gpui::Pixels>) {
        self.scroll_handle.set_offset(offset);
    }

    /// One history row's activation handler, for a test that fires it without a
    /// rendered element to click.
    ///
    /// Handed back rather than invoked, so the caller's borrow of the app ends
    /// before the handler needs it mutably.
    #[cfg(test)]
    pub(crate) fn history_activation_at(&self, index: usize, cx: &App) -> Option<ClickHandler> {
        let entry = self
            .history
            .read(cx)
            .history()
            .entries()
            .get(index)
            .cloned()?;

        Some(Box::new(self.history_activation(entry)))
    }

    /// Move keyboard focus into the field.
    ///
    /// Called from the navigate path, which is an event handler. Never from
    /// `render`: a focus request issued during the draw phase is discarded.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// The route's body: the chip row, then whatever the state has to show.
    ///
    /// Takes a snapshot of the state so the borrow on the context ends before
    /// the element builder needs it mutably for a listener.
    fn body(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = self.vm.read(cx).state().clone();
        let scope = self.vm.read(cx).scope();
        let tokens = theme::tokens(cx);

        // The chips are drawn in every state, so a scope can be changed with a
        // query active. None is ever disabled, hidden or omitted.
        let mut children = vec![self.chip_row(scope, cx).into_any_element()];

        match state {
            SearchState::Idle => children.extend(self.discovery_body(&tokens, cx)),

            // The rows in the shape they will arrive in, in the place they
            // will arrive at (design §12.1) — not a sentence saying they are
            // coming. It covers the debounce wait as well as the request, so
            // the block does not blink between keystrokes.
            SearchState::Pending => {
                children
                    .push(SkeletonList::new("search-skeleton", SKELETON_ROWS).into_any_element());
            }

            // Entity results are drawn here rather than in the windowed body:
            // that list is told a track row's height per item, and cards are
            // not track rows. `body_form` sends this state to the column form
            // for exactly that reason, so the two agree.
            SearchState::Results { ref entities, .. } if !entities.is_empty() => {
                children.push(entity_results(entities, cx));
            }

            // Track results are unreachable here in practice: `render` routes
            // them to the windowed body before this is called, because a list
            // whose length a service response decides may not be built in full.
            // Stated as an empty arm rather than `unreachable!()` — a panic in
            // `render` takes the window down, and an empty body is a screen
            // someone can report.
            SearchState::Results { .. } => {}

            // Nothing matched, which is not a failure: the `search-x` icon and
            // an action that clears the query, never a retry — re-running a
            // query that matched nothing matches nothing again.
            SearchState::Empty => {
                let input = self.input.clone();

                children.push(
                    EmptyState::new(AppIcon::SearchX, EMPTY_TITLE)
                        .detail(EMPTY_DETAIL)
                        .action(PillButton::secondary("search-clear", EMPTY_CLEAR).on_click(
                            move |_, window, cx| {
                                input.update(cx, |input, cx| {
                                    input.set_value(SharedString::default(), window, cx);
                                });
                            },
                        ))
                        .into_any_element(),
                );
            }

            // Not a failure and not an empty result: nothing was asked. The same
            // treatment Collection's three unimplemented tabs already carry.
            SearchState::Provisional => children.push(
                notice(PROVISIONAL_TITLE, provisional_detail(scope).into(), &tokens)
                    .into_any_element(),
            ),

            // A failure, and drawn as one: `cloud-off` and a retry, which is a
            // different icon and a different action from the empty state above
            // it. The two must never render alike — that is how an outage ends
            // up telling someone their query has no answer.
            SearchState::Failed(_) => {
                let view = cx.entity();

                children.push(
                    EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
                        .detail(FAILED_DETAIL)
                        .action(PillButton::primary("search-retry", RETRY).on_click(
                            move |_, _, cx| {
                                view.update(cx, |this, cx| this.retry(cx));
                            },
                        ))
                        .into_any_element(),
                );
            }
        }

        children
    }

    /// The six type chips, in the design's order.
    fn chip_row(
        &self,
        active: model::SearchScope,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();

        // Scrolls with the body rather than being pinned above it: GPUI has no
        // sticky positioning and no backdrop filter, so pinning would mean an
        // opaque absolutely positioned element over scrolling content — the
        // substitute `page-header` exists to have deleted.
        h_flex()
            .w_full()
            // Stated rather than left to the chips, because item 0 of the
            // windowed list is told its height in advance and this is the part
            // of it the chips contribute.
            .h(CHIP_HEIGHT)
            .gap(CHIP_GAP)
            .children(model::SearchScope::ALL.iter().copied().map(move |scope| {
                let view = view.clone();

                // The label is unique across the row, so it is also the id.
                FilterChip::new(scope.label(), scope.label())
                    .active(active == scope)
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.scope_changed(scope, cx));
                    })
            }))
    }

    /// The idle screen: what the route is worth arriving at before a character
    /// is typed.
    fn discovery_body(&self, tokens: &theme::Tokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut children = Vec::with_capacity(2);

        if let Some(section) = self.history_section(tokens, cx) {
            children.push(section.into_any_element());
        }

        children.push(popular_section(tokens).into_any_element());
        children
    }

    /// `"История поиска"`, or nothing at all.
    ///
    /// Absent rather than empty when the list has no entries: there is no action
    /// the user could take inside it, and a clear control over an empty list is
    /// a dead affordance.
    fn history_section(
        &self,
        tokens: &theme::Tokens,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let entries = self.history.read(cx).history().entries().to_vec();
        if entries.is_empty() {
            return None;
        }

        let clear = self.history.clone();

        Some(
            v_flex()
                .w_full()
                .gap(theme::SPACE_S)
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .type_scale(theme::TEXT_SECTION_TITLE)
                                .text_color(tokens.text_primary)
                                .child(HISTORY_TITLE),
                        )
                        .child(
                            div()
                                .id("search-history-clear")
                                .cursor_pointer()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_secondary)
                                .child(HISTORY_CLEAR)
                                .on_click(move |_, _, cx| {
                                    clear.update(cx, |history, cx| history.clear(cx));
                                }),
                        ),
                )
                .child(
                    v_flex().w_full().gap(px(2.)).children(
                        entries
                            .into_iter()
                            .enumerate()
                            .map(|(index, entry)| self.history_row(index, entry)),
                    ),
                ),
        )
    }

    /// One history row: the designed track row with its trailing control set to
    /// the remove control.
    fn history_row(&self, index: usize, entry: SearchHistoryEntry) -> impl IntoElement + use<> {
        let subtitle = entry.subtitle();
        let remove = self.history.clone();

        let row = match &entry {
            // No duration: the design draws `2:58` beside a `"Запрос"` row and
            // that is mock-up filler. `duration` takes an `Option`, so the
            // column is simply absent rather than invented for a string.
            SearchHistoryEntry::Query { text } => {
                TrackRow::new(SharedString::from(format!("history-{index}")), text.clone())
            }

            SearchHistoryEntry::Track {
                title,
                artist,
                cover_uri,
                duration_ms,
                ..
            } => TrackRow::new(
                SharedString::from(format!("history-{index}")),
                format!("{artist} — {title}"),
            )
            .duration(duration_ms.map(Duration::from_millis))
            .cover(
                cover_uri
                    .as_deref()
                    .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
            ),
        };

        row.artist(subtitle)
            .trailing(TrailingControl::Remove)
            .on_activate(self.history_activation(entry))
            .on_trailing_click(move |_, _, cx| {
                remove.update(cx, |history, cx| history.remove(index, cx));
            })
    }

    /// What activating a history row does.
    ///
    /// A query row writes its text into the field and lets the ordinary `Change`
    /// path run the search — one code path for "the query became X", whatever
    /// caused it. A track row hands the stored summary to the player with no
    /// network round trip, which is why the entry persists the whole summary.
    fn history_activation(
        &self,
        entry: SearchHistoryEntry,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + use<> {
        let input = self.input.clone();
        let player = self.player.clone();

        move |_, window, cx| match &entry {
            SearchHistoryEntry::Query { text } => {
                input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
            }

            SearchHistoryEntry::Track {
                id,
                title,
                artist,
                cover_uri,
                duration_ms,
            } => {
                let track = TrackSummary {
                    id: id.clone(),
                    title: title.clone(),
                    artists: artist.clone(),
                    cover_uri: cover_uri.clone(),
                    duration: duration_ms.map(Duration::from_millis),
                    // History persists what a row draws, and a row draws no
                    // album. Replayed entries therefore offer no album
                    // action, which is the same answer as for a track the
                    // service returned without one.
                    album_id: None,
                    genre: None,
                };

                player.update(cx, |player, cx| player.play_track(track, cx));
            }
        }
    }

    /// Item 0 of the windowed list: the chip row and the `"Треки"` heading.
    ///
    /// Inside the scroller rather than pinned above it, which is the shipped
    /// requirement and the reason the list is `v_virtual_list`: a uniform-height
    /// element cannot hold an item that is not row-height, so it would have
    /// forced this out of the scroll area and back into the pinned-header shape
    /// `page-header` was created to delete.
    ///
    /// Its height is declared as [`HEADER_HEIGHT`], including the gaps around
    /// it, because the list is told each item's height in advance.
    fn header_item(
        &self,
        scope: model::SearchScope,
        tokens: &theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .w_full()
            .h(HEADER_HEIGHT)
            .gap(ui::BODY_GAP)
            .child(self.chip_row(scope, cx))
            .child(
                div()
                    .type_scale(theme::TEXT_SECTION_TITLE)
                    .text_color(tokens.text_primary)
                    .child(RESULTS_TITLE),
            )
            .into_any_element()
    }

    /// The last item of the windowed list, drawn only while a page is in flight
    /// or after one failed.
    ///
    /// There is no `"Показать ещё"` control here and no footer at all when the
    /// next page is merely available: the trigger is the scroll, so a button
    /// would put a click between the user and the rest of their results. When
    /// the results are exhausted there is nothing left to say, so the list ends
    /// at its last row.
    ///
    /// A failure here is emphatically not the whole-screen failure body: every
    /// row already fetched stays above it, and the retry asks for the same page
    /// again rather than starting the query over.
    fn footer_item(&self, more: &MoreState, tokens: &theme::Tokens) -> AnyElement {
        let footer = h_flex().w_full().h(FOOTER_HEIGHT).items_center();

        match more {
            MoreState::Loading => footer
                .child(LoadingLine::new("search-more-spinner", MORE_LOADING).centered())
                .into_any_element(),

            MoreState::Failed(_) => {
                let vm = self.vm.clone();

                footer
                    .gap(theme::SPACE_S)
                    .child(
                        div()
                            .type_scale(theme::TEXT_BODY)
                            .text_color(tokens.text_secondary)
                            .child(MORE_FAILED),
                    )
                    .child(BorderedButton::new("search-extend-retry", RETRY).on_click(
                        move |_, _, cx| {
                            vm.update(cx, |vm, cx| vm.retry_extension(cx));
                        },
                    ))
                    .into_any_element()
            }

            // No footer is built for these; `has_footer` keeps the item count
            // and this branch in step, and an empty element is what an
            // out-of-step frame would draw rather than a panic.
            MoreState::Available | MoreState::Exhausted => div().into_any_element(),
        }
    }

    /// One result row.
    ///
    /// `query`, `liked` and `likeable` are all passed in rather than read here,
    /// for the same reason: this runs inside the windowed list's builder, once
    /// per visible row per frame, and reading a ViewModel per row would be a
    /// borrow per row. The liked set and the session are read once for the whole
    /// frame in [`Self::windowed_results`], and that read is what subscribes
    /// this view to them — an explicit observation next to it would be dead
    /// code.
    ///
    /// `likeable` is the *surface's* answer, not the track's: the session is
    /// authenticated **and** the liked set is loaded. Both halves are required
    /// because a heart can only act when both hold — an anonymous session has
    /// no library to put anything in, and `LikesVm::toggle` is a silent no-op
    /// against a set that is `Idle`, `Loading` or `Failed`, since it has no
    /// membership to flip. When it does not hold the control is *absent*, not
    /// dimmed and not drawn without a handler: a heart that is painted where it
    /// cannot act is the defect, whether or not it also shows a cursor.
    fn result_row(
        &self,
        track: &TrackSummary,
        query: Option<&str>,
        liked: bool,
        likeable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let player = self.player.clone();
        let history = self.history.clone();
        let query = query.map(str::to_string);

        let row_id = SharedString::from(format!("search-{}", track.id));
        // No navigator: Search was never given one, so it offers no album
        // action — the same answer as a track the service named no album for.
        // Wiring it would mean handing this screen an `AppVm`, which is a
        // change to what Search is rather than to what its rows offer.
        let menu = track_menu_items(
            &row_id,
            track,
            TrackMenuContext {
                likeable,
                dislikeable: dislikeable(cx),
                player: &self.player,
                app: None,
            },
        );
        let menu_row = row_id.clone();
        let dismiss_row = row_id.clone();
        let open = self.menu.is_open(&row_id);
        let menu_focus = self.menu_focus.clone();
        let view = cx.entity();
        let toggle_view = view.clone();

        let row = TrackRow::new(row_id, track.title.clone())
            .menu(menu)
            .menu_open(open)
            .on_menu(move |_, window, cx| {
                let row = menu_row.clone();
                toggle_view.update(cx, |this, cx| this.toggle_menu(row, window, cx));
            })
            .on_menu_dismiss({
                let view = view.clone();
                move |window, cx| {
                    view.update(cx, |this, cx| this.close_menu(&dismiss_row, window, cx));
                }
            })
            .on_menu_activated(move |window, cx| {
                view.update(cx, |this, cx| this.close_menu_after_action(window, cx));
            })
            .menu_focus(menu_focus)
            .artist(track.artists.clone())
            .duration(track.duration)
            // The same widget, the same requested size and the same resolved
            // URL Collection uses, so a track already seen there is a cache hit
            // here rather than a second fetch of the same artwork.
            .cover(
                track
                    .cover_uri
                    .as_deref()
                    .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
            )
            // A guest's results are not a dead end: activation hands the track
            // to the player, which then reads the real limit for this session
            // and offers sign-in if one applies. Search itself never refuses.
            .on_activate({
                let track = track.clone();

                move |_, _, cx| {
                    // An activation is the strongest available evidence that
                    // the query was the one the user meant, so it commits the
                    // track and the query that produced it.
                    let entry = SearchHistoryEntry::Track {
                        id: track.id.clone(),
                        title: track.title.clone(),
                        artist: track.artists.clone(),
                        cover_uri: track.cover_uri.clone(),
                        duration_ms: track.duration.map(|duration| {
                            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                        }),
                    };
                    let query = query.clone();

                    history.update(cx, |history, cx| {
                        history.record(entry, cx);
                        if let Some(text) = query {
                            history.record(SearchHistoryEntry::Query { text }, cx);
                        }
                    });

                    // One command: the metadata the row already has goes up
                    // immediately, and the same call resolves the limit and the
                    // stream behind it. The limit reaches the session from
                    // there, so its notice describes this track rather than the
                    // session in general — and one activation costs one fetch,
                    // not two.
                    let track = track.clone();
                    player.update(cx, |player, cx| player.play_track(track, cx));
                }
            });

        if !likeable {
            return row.trailing(TrailingControl::Absent);
        }

        // The one answer to "is this liked", the same one Collection and the
        // player bar read, so the same track cannot disagree with itself across
        // two surfaces that are on screen together.
        row.liked(liked)
            .on_trailing_click(self.like_toggle(&track.id))
    }

    /// Command: the trigger's own click, which is a toggle.
    ///
    /// Takes the window because opening moves focus to the popup: Escape is
    /// dispatched from the focused element outwards, and a row inside a
    /// windowed list is not on that path otherwise.
    fn toggle_menu(&mut self, row: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.menu_focus.clone();
        if self.menu.toggle_focused(row, &focus, window, cx) {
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

    /// Command: close this row's menu, for a press outside it or an Escape.
    fn close_menu(&mut self, row: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_row(row, window, cx) {
            cx.notify();
        }
    }

    /// One result row's like handler.
    ///
    /// A sibling of the activate target rather than a child of it, which is what
    /// keeps the two intents separable: this fires the toggle and nothing else,
    /// and in particular does not reach the player.
    ///
    /// Named rather than written inline only so the intent has a name: the row
    /// below is the one place it is attached, and a test drives it by clicking
    /// the built row's trailing control rather than through a second copy of the
    /// handler that could drift from it.
    fn like_toggle(
        &self,
        track_id: &str,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + use<> {
        let id = track_id.to_string();

        move |_, _, cx| {
            let id = id.clone();
            LikesVm::global(cx).update(cx, |likes, cx| likes.toggle(&id, cx));
        }
    }

    /// Make sure the liked set is on its way, so the hearts drawn this frame are
    /// answering from a real set rather than from `Idle`.
    ///
    /// Only from `Idle`, and deliberately: [`LikesVm::ensure_loaded`] treats a
    /// previous `Failed` as retryable, so calling it unconditionally from
    /// `render` would turn one failed fetch into one request per frame. A
    /// failure is left for the next session transition or for Collection's own
    /// retry to clear — and until it clears these rows carry no like control at
    /// all, because a set that never loaded can answer no click.
    ///
    /// Through `cx.defer`, because this runs inside `render` and updating
    /// another entity there is a mutation during the draw phase.
    fn ensure_likes_loaded(&self, cx: &mut Context<Self>) {
        if !SessionVm::global(cx).read(cx).is_authenticated() {
            return;
        }

        let likes = LikesVm::global(cx);
        let state = likes.read(cx).liked();

        if state.is_loaded() || state.is_loading() || state.has_failed() {
            return;
        }

        cx.defer(move |cx| {
            likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
        });
    }

    /// The results body: one windowed list, and the route's only scroller in
    /// this state.
    ///
    /// Built inside [`PageContent::framed`], which installs no scrolling of its
    /// own — GPUI's scroll listener is bubble-phase with no `stop_propagation`,
    /// so a self-scrolling list inside a scrolling ancestor would apply one
    /// wheel event's delta twice. The absence of the handle *is* the mode there,
    /// so there is no second flag to keep in step with this.
    fn windowed_results(
        &mut self,
        rows: usize,
        footer: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (leading, trailing) = item_shape(footer);
        let sizes = self
            .item_sizes
            .get(leading, rows, TRACK_ROW_HEIGHT, trailing);
        let scroll = self.scroll_handle.clone();

        v_virtual_list(
            cx.entity(),
            "search-results",
            sizes,
            move |this, range, _window, cx| {
                // Read through rather than capture: this closure outlives the
                // frame that built it, and the results it should describe are
                // whichever ones are current when it runs.
                let state = this.vm.read(cx).state().clone();
                let scope = this.vm.read(cx).scope();
                let query = this.vm.read(cx).committed_query().map(str::to_string);
                let tokens = theme::tokens(cx);

                // Hoisted out of the per-row build, like `query` and for the
                // same reason: this closure runs once per frame but its body
                // builds one element per visible row, and a ViewModel read
                // inside that loop is a borrow per row. Cloning the state is a
                // refcount bump — the ids and the membership set both live
                // behind an `Rc` — and the membership answer is then a hash
                // lookup per row rather than a scan.
                let likes = LikesVm::global(cx);
                let liked = likes.read(cx).liked().clone();
                // Both halves of the one condition a heart is drawn under. The
                // set's own state is half of it: `toggle` needs a loaded set to
                // flip, so a row built while the set is `Idle`, `Loading` or
                // `Failed` would carry a heart whose every click is swallowed.
                let likeable =
                    SessionVm::global(cx).read(cx).is_authenticated() && liked.is_loaded();

                let tracks = state.rows();
                let more = state.more().cloned().unwrap_or(MoreState::Exhausted);
                let items = tracks.len() + 1 + usize::from(has_footer(&more));

                // Test-only, and not observable state: the window bound is what
                // windowing exists to deliver, and nothing else can see it.
                // Index 0 is the header and the last may be the footer, so only
                // the indices between them are rows.
                #[cfg(test)]
                this.built_rows.set(
                    range
                        .clone()
                        .filter(|index| *index > 0 && *index <= tracks.len())
                        .count(),
                );

                // The paging trigger, and the whole of it. The visible range is
                // what the windowing element already computes, for every way of
                // scrolling — a wheel notch, a trackpad flick, a keyboard, and a
                // scrollbar drag, which emits no wheel event at all and is why
                // the queue panel's wheel-listener idiom is deliberately not
                // reused here: `Scrollbar` is implemented for
                // `VirtualListScrollHandle`, so a user can reach the end of the
                // loaded rows by a gesture that would never have fired it, and
                // a trigger only some gestures fire is worse than none.
                // Expressed in items rather than pixels, so no margin constant
                // needs tuning.
                //
                // Through `cx.defer`: this runs during prepaint, so spawning a
                // request inline would start work inside the draw phase. The
                // command's own guard makes a duplicate dispatch from two
                // consecutive frames harmless — a burst costs one request.
                if more.is_available() && reached_end(&range, items) {
                    let vm = this.vm.clone();
                    cx.defer(move |cx| {
                        vm.update(cx, |vm, cx| vm.extend(cx));
                    });
                }

                range
                    .map(|index| {
                        if index == 0 {
                            return this.header_item(scope, &tokens, cx);
                        }

                        match tracks.get(index - 1) {
                            Some(track) => this
                                .result_row(
                                    track,
                                    query.as_deref(),
                                    liked.contains(&track.id),
                                    likeable,
                                    cx,
                                )
                                .into_any_element(),
                            None => this.footer_item(&more, &tokens),
                        }
                    })
                    .collect::<Vec<_>>()
            },
        )
        // The padding the scrolling column applies to its children. It lives on
        // the list so the list's own scrollbar sits at the edge of the card
        // rather than inside the inset.
        .px(BODY_PADDING_X)
        .pb(BODY_PADDING_BOTTOM)
        .track_scroll(&scroll)
        .vertical_only()
        .into_any_element()
    }
}

/// Which form the route's body takes in a given state.
///
/// Named, so `render` and the test that pins *exactly one scroller per state*
/// read the same decision rather than two copies of it that could drift. The
/// rule is `render-performance`'s, in both directions: the results list has a
/// length a service response decides and must be windowed, and the other five
/// bodies are design-length and must not be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BodyForm {
    /// `PageContent::new`: the body scrolls and every child is built each frame.
    Column,
    /// `PageContent::framed`: a frame around one self-scrolling child. Installs
    /// no scrolling of its own, so the windowed list inside it is the route's
    /// only scroller and a wheel event's delta is applied once.
    Framed,
}

/// Album or playlist results, as rows of cards.
///
/// The card's anatomy, its states and its intents are `entity-card`'s and are
/// not restated here. These carry **no** provisional treatment: they are the
/// user's real results, not the designed placeholder content `"Часто ищут"`
/// draws — and they carry no play intent either, because search has no queue of
/// its own to hand the player and opening the entity is where playing one is
/// decided.
fn entity_results(entities: &[ymapi::LibraryEntry], cx: &mut Context<Search>) -> AnyElement {
    v_flex()
        .w_full()
        .gap(ENTITY_ROW_GAP)
        .children(
            entities
                .chunks(ENTITIES_PER_ROW)
                .enumerate()
                .map(|(row, chunk)| {
                    h_flex()
                        .id(SharedString::from(format!("search-entity-row-{row}")))
                        .w_full()
                        .items_start()
                        .justify_start()
                        .gap(ENTITY_GAP)
                        .children(chunk.iter().map(|entry| entity_card(entry, cx)))
                }),
        )
        .into_any_element()
}

fn entity_card(entry: &ymapi::LibraryEntry, cx: &mut Context<Search>) -> AnyElement {
    let context = entry.context;

    ShelfCard::new(
        // Keyed by identity with a Search-specific prefix, so the same playlist
        // drawn here and in Collection does not share hover state with itself.
        SharedString::from(format!("search-{}", context.element_key())),
        entry.title.clone(),
    )
    .subtitle(entry.subtitle.clone())
    .width(POPULAR_CARD_WIDTH)
    .cover(
        entry
            .cover_uri
            .as_deref()
            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
    )
    .on_activate(cx.listener(move |this, _, _, cx| {
        this.app
            .update(cx, |app, cx| app.navigate(Route::Context(context), cx));
    }))
    .into_any_element()
}

pub(crate) fn body_form(state: &SearchState) -> BodyForm {
    match state {
        // Entity results are cards, and the windowed list is a *track* list: it
        // is told `TRACK_ROW_HEIGHT` per item, so handing it rows of cards would
        // corrupt the scroll extent with no panic and no warning. A page of
        // cards is at most a page of results, which is the same bound the track
        // list is un-windowed against on the other surfaces.
        SearchState::Results { entities, .. } if !entities.is_empty() => BodyForm::Column,
        SearchState::Results { .. } => BodyForm::Framed,
        SearchState::Idle
        | SearchState::Pending
        | SearchState::Empty
        | SearchState::Failed(_)
        | SearchState::Provisional => BodyForm::Column,
    }
}

/// Whether the extension draws a footer item at all.
///
/// One predicate, so the item count, the size vector and the builder cannot
/// disagree about how many items the list has — and a disagreement there is a
/// silent drift in the scroll extent rather than a panic.
fn has_footer(more: &MoreState) -> bool {
    matches!(more, MoreState::Loading | MoreState::Failed(_))
}

impl Render for Search {
    /// The body's *form* is chosen per state here, and that is a deliberate
    /// exception to the rule `views/page.rs` records.
    ///
    /// Only the results list has a length a service response decides, and
    /// `render-performance` requires exactly that list to be windowed — and
    /// requires the other five not to be. Idle is a chip row, a history list and
    /// six constant cards; pending, empty, failure and provisional are a line or
    /// two apiece. Forcing them through a windowed list to keep one form would
    /// break the rule in the other direction.
    ///
    /// The header is built once for both forms: it carries the search field, so
    /// this route cannot go through `route_page` / `windowed_route_page`, whose
    /// header is a bare title. What it does instead is exactly what those two
    /// do — `PageContent::new` for the scrolling column, `PageContent::framed`
    /// for the frame around a self-scrolling child — so the route holds one
    /// scroller in every state and never two.
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = PageHeader::new(TITLE).below(SearchField::new(&self.input).tab_index(0));

        // Search can be the first surface a signed-in user reaches, and the
        // session watch only fires on a *transition* — an app that restored an
        // authenticated session before this view existed produces none. Without
        // this, every heart here would read unliked until Collection was opened.
        self.ensure_likes_loaded(cx);

        let (form, rows, more) = {
            let state = self.vm.read(cx).state();
            (body_form(state), state.rows().len(), state.more().cloned())
        };

        if let (BodyForm::Framed, Some(more)) = (form, more) {
            let body = self.windowed_results(rows, has_footer(&more), cx);

            return PageContainer::new()
                .child(header)
                .child(PageContent::framed("search-body", &self.scroll_handle).child(body))
                .into_any_element();
        }

        let children = self.body(cx);

        PageContainer::new()
            .child(header)
            // `&self.scroll_handle` is a `&VirtualListScrollHandle` and coerces
            // to the `&ScrollHandle` this takes, so one handle serves both forms
            // and the offset survives a swap between them.
            .child(PageContent::new("search-body", &self.scroll_handle).children(children))
            .into_any_element()
    }
}

/// `"Часто ищут"`: six provisional cards and no `"Все"`.
///
/// Home's `"Все"` heads a shelf with a real source behind it; this section has
/// no source in any session state, so a second inert affordance above six
/// provisional cards would add a dead end and no information.
fn popular_section(tokens: &theme::Tokens) -> impl IntoElement + use<> {
    v_flex()
        .w_full()
        .gap(theme::SPACE_S)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap(theme::SPACE_S)
                .child(
                    div()
                        .type_scale(theme::TEXT_SECTION_TITLE)
                        .text_color(tokens.text_primary)
                        .child(POPULAR_TITLE),
                )
                .child(
                    div()
                        .type_scale(theme::TEXT_SMALL)
                        .text_color(tokens.text_tertiary)
                        .child(PROVISIONAL_NOTE),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .items_start()
                .justify_between()
                .gap(POPULAR_GAP)
                .children(POPULAR.iter().map(|(title, kind)| {
                    // No `on_activate`: there is nothing to activate, so the
                    // card draws no pointer and no hover fill.
                    ShelfCard::new(*title, *title)
                        .subtitle(Some(*kind))
                        .width(POPULAR_CARD_WIDTH)
                        .provisional(true)
                })),
        )
}

/// The provisional body's detail, naming the chip the user picked.
///
/// Named rather than inlined so the copy contract — a detail that names *this*
/// chip, not an apology in general — is assertable without a rendered tree.
pub(crate) fn provisional_detail(scope: model::SearchScope) -> String {
    PROVISIONAL_DETAIL.replace("{}", scope.label())
}

/// A title and a supporting line — the shape the empty, provisional and failure
/// states take.
fn notice(
    title: &'static str,
    detail: SharedString,
    tokens: &theme::Tokens,
) -> impl IntoElement + use<> {
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(
            div()
                .type_scale(theme::TEXT_BODY_STRONG)
                .text_color(tokens.text_primary)
                .child(title),
        )
        .child(
            div()
                .type_scale(theme::TEXT_SMALL)
                .text_color(tokens.text_secondary)
                .child(detail),
        )
}

/// Every Russian string this view renders, for the copy audit.
#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    TITLE,
    HISTORY_TITLE,
    HISTORY_CLEAR,
    POPULAR_TITLE,
    RESULTS_TITLE,
    EMPTY_CLEAR,
    EMPTY_TITLE,
    EMPTY_DETAIL,
    FAILED_TITLE,
    FAILED_DETAIL,
    PROVISIONAL_TITLE,
    PROVISIONAL_DETAIL,
    MORE_LOADING,
    MORE_FAILED,
    RETRY,
    PROVISIONAL_NOTE,
    // The first string a user sees, so it belongs in the audit even though the
    // widget library owns the element that draws it.
    SEARCH_PLACEHOLDER,
    // The kinds the history rows render, from the one place they are declared.
    model::QUERY_SUBTITLE,
    model::TRACK_SUBTITLE,
    // The chip labels, from the enum that fixes the row's order.
    model::SearchScope::All.label(),
    model::SearchScope::Tracks.label(),
    model::SearchScope::Artists.label(),
    model::SearchScope::Albums.label(),
    model::SearchScope::Playlists.label(),
    model::SearchScope::Podcasts.label(),
    // The placeholder cards.
    POPULAR[0].0,
    POPULAR[0].1,
    POPULAR[1].0,
    POPULAR[1].1,
    POPULAR[2].0,
    POPULAR[2].1,
    POPULAR[3].0,
    POPULAR[3].1,
    POPULAR[4].0,
    POPULAR[4].1,
    POPULAR[5].0,
    POPULAR[5].1,
];

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::Size;

    use super::*;

    /// The design draws the chip row at gap 8, which is deliberately not a value
    /// in the numeric scale — so the nearest token is the wrong answer and this
    /// pins it. `SPACE_XS` is 7 and was reached for once already.
    #[test]
    fn the_chip_row_uses_the_designed_gap_not_the_nearest_token() {
        assert_eq!(CHIP_GAP, px(8.));
        assert_ne!(
            CHIP_GAP,
            theme::SPACE_XS,
            "SPACE_XS is 7, the design says 8"
        );
    }

    /// The provisional detail names the chip rather than apologising in general,
    /// so the six are distinguishable from one another.
    #[test]
    fn every_chip_gets_a_detail_of_its_own() {
        let details: std::collections::BTreeSet<_> = model::SearchScope::ALL
            .iter()
            .map(|scope| provisional_detail(*scope))
            .collect();

        assert_eq!(details.len(), model::SearchScope::ALL.len());
    }

    /// The two declared item heights are the geometry they are drawn from.
    ///
    /// `v_virtual_list` lays each item out at `AvailableSpace::Definite` from
    /// the declared size, so an item whose real height disagrees is squeezed or
    /// gapped and the scroll extent drifts — silently, with no panic and no
    /// warning. This is the same tie `the_declared_row_height_is_the_designed_geometry`
    /// makes for `ROW_HEIGHT`, and it fails if any part of either box moves.
    #[test]
    fn the_declared_item_heights_are_the_drawn_geometry() {
        // Item 0: the chip row, the gap, the heading, and the gap before the
        // first row.
        let heading = theme::TEXT_SECTION_TITLE.leading();
        assert_eq!(heading, px(18.), "TEXT_SECTION_TITLE is 15 × 1.2");
        assert_eq!(
            HEADER_HEIGHT,
            CHIP_HEIGHT + ui::BODY_GAP + heading + ui::BODY_GAP
        );

        // The chip row's height is the design's 28 (§11), restated here because
        // `FilterChip` draws it as a literal and exports nothing.
        assert_eq!(CHIP_HEIGHT, px(28.));

        // The footer: the gap above it, plus the retry control — 8 + 8 padding,
        // a 1 px border either side, and a 13 × 1.35 line box rounded up.
        let button = px(8.) + px(8.) + px(1.) + px(1.) + theme::TEXT_BODY.leading();
        assert!(button <= px(36.), "the retry control grew past its box");
        assert_eq!(FOOTER_HEIGHT, ui::BODY_GAP + px(36.));

        // And the loading line fits the same box, which is what lets one
        // constant describe both states.
        assert!(theme::TEXT_BODY.leading() <= FOOTER_HEIGHT);
    }

    /// The size vector this list's shape produces, so a test reads as the row
    /// count and the footer it is really about.
    fn sizes_for(memo: &mut ItemSizes, rows: usize, footer: bool) -> Rc<Vec<Size<Pixels>>> {
        let (leading, trailing) = item_shape(footer);
        memo.get(leading, rows, TRACK_ROW_HEIGHT, trailing)
    }

    /// The vector `v_virtual_list` consumes is one `Size` per item, so
    /// rebuilding it in `render` would be a row-count-sized allocation on every
    /// frame — two thousand of them at the depth this list can reach. Pinned on
    /// pointer identity rather than on contents, because a rebuilt vector with
    /// the same contents behaves identically and costs.
    #[test]
    fn the_size_vector_is_not_rebuilt_per_frame() {
        let mut memo = ItemSizes::default();

        let first = sizes_for(&mut memo, 40, false);
        let second = sizes_for(&mut memo, 40, false);

        assert!(
            Rc::ptr_eq(&first, &second),
            "the size vector was rebuilt for an unchanged list"
        );
    }

    /// The item count *is* the vector's length, so it has to be the header, then
    /// every row, then the footer when there is one. A list told the wrong count
    /// scrolls to the wrong place.
    #[test]
    fn the_size_vector_is_a_header_every_row_and_an_optional_footer() {
        let mut memo = ItemSizes::default();

        let plain = sizes_for(&mut memo, 40, false);
        assert_eq!(plain.len(), 41);
        assert_eq!(plain[0].height, HEADER_HEIGHT);
        assert_eq!(plain[1].height, TRACK_ROW_HEIGHT);
        assert_eq!(plain[40].height, TRACK_ROW_HEIGHT);

        let with_footer = sizes_for(&mut memo, 40, true);
        assert!(
            !Rc::ptr_eq(&plain, &with_footer),
            "the footer appearing reused sizes that had no room for it"
        );
        assert_eq!(with_footer.len(), 42);
        assert_eq!(with_footer[41].height, FOOTER_HEIGHT);
    }

    /// A new row count rebuilds, or the list would lay the appended page out at
    /// the offsets of the page before it.
    #[test]
    fn an_appended_page_rebuilds_the_size_vector() {
        let mut memo = ItemSizes::default();

        let one_page = sizes_for(&mut memo, 20, false);
        let two_pages = sizes_for(&mut memo, 40, false);

        assert!(!Rc::ptr_eq(&one_page, &two_pages));
        assert_eq!(two_pages.len(), 41);
    }

    /// Which states draw a footer, in one place — the item count, the size
    /// vector and the builder all read this, and a disagreement between them is
    /// a silent drift in the scroll extent.
    #[test]
    fn only_a_page_in_flight_or_a_failed_one_draws_a_footer() {
        assert!(has_footer(&MoreState::Loading));
        assert!(has_footer(&MoreState::Failed(std::rc::Rc::new(
            ymapi::ApiError::Service("503".to_string())
        ))));

        // Nothing to say: the trigger is the scroll, so there is no button
        // here, and an exhausted list simply ends at its last row.
        assert!(!has_footer(&MoreState::Available));
        assert!(!has_footer(&MoreState::Exhausted));
    }
}
