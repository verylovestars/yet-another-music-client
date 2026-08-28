use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{h_flex, v_flex};
use ui::{
    BorderedButton, FilterChip, PROVISIONAL_NOTE, PageContainer, PageContent, PageHeader,
    SEARCH_PLACEHOLDER, SearchField, ShelfCard, TrackRow, TrailingControl, TypeScaleExt as _,
    theme,
};
use ymapi::{CoverSize, TrackSummary};

use crate::copy::RETRY;
use crate::model::{self, SearchHistoryEntry, SearchHistoryStore, SearchState};
use crate::viewmodel::{PlayerVm, SearchBackend, SearchHistoryVm, SearchVm};

/// Copy the design draws.
const TITLE: &str = "Поиск";
const HISTORY_TITLE: &str = "История поиска";
const HISTORY_CLEAR: &str = "Очистить";
const POPULAR_TITLE: &str = "Часто ищут";

/// Copy this change adds beyond what the design draws. Recorded in the change's
/// `design.md`; every string here is reproduced from that table verbatim.
const RESULTS_TITLE: &str = "Треки";
const PENDING: &str = "Ищем…";
const EMPTY_TITLE: &str = "Ничего не нашлось";
const EMPTY_DETAIL: &str = "Попробуйте другой запрос";
const FAILED_TITLE: &str = "Не удалось выполнить поиск";
const FAILED_DETAIL: &str = "Проверьте подключение и попробуйте ещё раз";
const PROVISIONAL_TITLE: &str = "Пока ищем только треки";
/// `{}` takes the selected chip's own label, so the body names the filter the
/// user picked rather than apologising in general.
const PROVISIONAL_DETAIL: &str = "Фильтр «{}» ещё не готов";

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

/// Gap between the type chips (design §11).
///
/// The design's own 8, written out because it is deliberately not a value in
/// the numeric scale — the nearest token, `SPACE_XS`, is 7.
const CHIP_GAP: gpui::Pixels = px(8.);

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
    history: Entity<SearchHistoryVm>,
    input: Entity<InputState>,
    /// Where an activated result goes. Search does not decide what playing
    /// means; it hands the track over and the player applies its own rules.
    player: Entity<PlayerVm>,
    /// Render-local: a scroll position belongs to this instance of the view, and
    /// it is the only thing that carries the offset across a route switch.
    scroll_handle: ScrollHandle,
    /// Retained: dropping it silently stops delivery, and typing would then stop
    /// reaching the ViewModel with nothing reporting it.
    _typing: Subscription,
}

impl Search {
    pub fn new(player: Entity<PlayerVm>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(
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
        player: Entity<PlayerVm>,
        backend: SearchBackend,
        store: SearchHistoryStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(player, backend, store, window, cx)
    }

    fn build(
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

            move |_: &mut Self, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value().to_string();
                    vm.update(cx, |vm, cx| vm.query_changed(query, cx));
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
            vm,
            history,
            input,
            player,
            scroll_handle: ScrollHandle::new(),
            _typing: typing,
        }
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
        let mut children = vec![self.chip_row(scope).into_any_element()];

        match state {
            SearchState::Idle => children.extend(self.discovery_body(&tokens, cx)),

            SearchState::Pending => children.push(
                div()
                    .type_scale(theme::TEXT_BODY)
                    .text_color(tokens.text_secondary)
                    .child(PENDING)
                    .into_any_element(),
            ),

            SearchState::Results(tracks) => {
                children.push(
                    div()
                        .type_scale(theme::TEXT_SECTION_TITLE)
                        .text_color(tokens.text_primary)
                        .child(RESULTS_TITLE)
                        .into_any_element(),
                );

                children.push(self.results(&tracks, cx).into_any_element());
            }

            SearchState::Empty => {
                children.push(notice(EMPTY_TITLE, EMPTY_DETAIL.into(), &tokens).into_any_element());
            }

            // Not a failure and not an empty result: nothing was asked. The same
            // treatment Collection's three unimplemented tabs already carry.
            SearchState::Provisional => children.push(
                notice(PROVISIONAL_TITLE, provisional_detail(scope).into(), &tokens)
                    .into_any_element(),
            ),

            SearchState::Failed(_) => {
                let vm = self.vm.clone();

                children.push(
                    v_flex()
                        .w_full()
                        .items_start()
                        .gap(theme::SPACE_S)
                        .child(notice(FAILED_TITLE, FAILED_DETAIL.into(), &tokens))
                        .child(BorderedButton::new("search-retry", RETRY).on_click(
                            move |_, _, cx| {
                                vm.update(cx, |vm, cx| vm.retry(cx));
                            },
                        ))
                        .into_any_element(),
                );
            }
        }

        children
    }

    /// The six type chips, in the design's order.
    fn chip_row(&self, active: model::SearchScope) -> impl IntoElement + use<> {
        let vm = self.vm.clone();

        // Scrolls with the body rather than being pinned above it: GPUI has no
        // sticky positioning and no backdrop filter, so pinning would mean an
        // opaque absolutely positioned element over scrolling content — the
        // substitute `page-header` exists to have deleted.
        h_flex()
            .w_full()
            .gap(CHIP_GAP)
            .children(model::SearchScope::ALL.iter().copied().map(move |scope| {
                let vm = vm.clone();

                // The label is unique across the row, so it is also the id.
                FilterChip::new(scope.label(), scope.label())
                    .active(active == scope)
                    .on_click(move |_, _, cx| {
                        vm.update(cx, |vm, cx| vm.scope_changed(scope, cx));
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
                };

                player.update(cx, |player, cx| player.play_track(track, cx));
            }
        }
    }

    /// The result rows.
    ///
    /// Un-windowed on purpose: the response is a single un-paged page of roughly
    /// 20 tracks, so nothing here introduces a self-scrolling child inside the
    /// route's one scrolling body.
    fn results(&self, tracks: &[TrackSummary], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let player = self.player.clone();
        let history = self.history.clone();
        let query = self.vm.read(cx).committed_query().map(str::to_string);

        v_flex().w_full().children(tracks.iter().map(|track| {
            TrackRow::new(
                SharedString::from(format!("search-{}", track.id)),
                track.title.clone(),
            )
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
                let player = player.clone();
                let history = history.clone();
                let query = query.clone();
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
            })
        }))
    }
}

impl Render for Search {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let children = self.body(cx);

        PageContainer::new()
            .child(PageHeader::new(TITLE).below(SearchField::new(&self.input).tab_index(0)))
            .child(PageContent::new("search-body", &self.scroll_handle).children(children))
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
    PENDING,
    EMPTY_TITLE,
    EMPTY_DETAIL,
    FAILED_TITLE,
    FAILED_DETAIL,
    PROVISIONAL_TITLE,
    PROVISIONAL_DETAIL,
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
}
