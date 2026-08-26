use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::v_flex;
use ui::{SEARCH_PLACEHOLDER, SearchField, TrackRow, TypeScaleExt as _, theme};

use crate::model::SearchState;
use crate::viewmodel::{PlayerVm, SearchBackend, SearchVm};

/// Copy this change adds beyond what the design draws. Recorded in the change's
/// `design.md`; every string here is reproduced from that table verbatim.
const RESULTS_TITLE: &str = "Треки";
const PENDING: &str = "Ищем…";
const EMPTY_TITLE: &str = "Ничего не нашлось";
const EMPTY_DETAIL: &str = "Попробуйте другой запрос";
const FAILED_TITLE: &str = "Не удалось выполнить поиск";
const FAILED_DETAIL: &str = "Проверьте подключение и попробуйте ещё раз";
const RETRY: &str = "Повторить";

/// The search field and the state it drives, for one route.
///
/// Held by a route view, not by an entity of its own: the editing buffer is
/// render-local like a focus handle, and the query is route-scoped state on a
/// ViewModel. The one-way sync between them is the single rule here — the field
/// is the source of truth for what is displayed, the ViewModel for what was
/// searched, and only the field writes to the ViewModel.
pub struct SearchBar {
    vm: Entity<SearchVm>,
    input: Entity<InputState>,
    /// Where an activated result goes. Search does not decide what playing
    /// means; it hands the track over and the player applies its own rules.
    player: Entity<PlayerVm>,
    /// Retained: dropping it silently stops delivery, and typing would then stop
    /// reaching the ViewModel with nothing reporting it.
    _typing: Subscription,
}

impl SearchBar {
    pub fn new<V: 'static>(
        player: Entity<PlayerVm>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(SEARCH_PLACEHOLDER)
                // Escape empties the buffer, which emits `Change` — so Escape
                // travels the same path as deleting the last character by hand,
                // and only while the field owns focus.
                .clean_on_escape()
        });

        let vm = cx.new(|_| SearchVm::new(SearchBackend::live()));

        let typing = cx.subscribe(&input, {
            let vm = vm.clone();
            move |_: &mut V, input, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }

                let query = input.read(cx).value().to_string();
                vm.update(cx, |vm, cx| vm.query_changed(query, cx));
            }
        });

        Self {
            vm,
            input,
            player,
            _typing: typing,
        }
    }

    /// The field, for the header's trailing slot.
    pub fn field(&self) -> impl IntoElement {
        SearchField::new(&self.input).tab_index(0)
    }

    /// Whether the search surface replaces the route's own body.
    pub fn is_active(&self, cx: &App) -> bool {
        self.vm.read(cx).state().is_active()
    }

    /// Move keyboard focus into the field.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// The search surface: pending, results, empty or failure.
    ///
    /// Takes a snapshot of the state so the borrow on the context ends before
    /// the element builder needs it mutably for a listener.
    pub fn body<V: 'static>(&self, cx: &mut Context<V>) -> Vec<AnyElement> {
        let state = self.vm.read(cx).state().clone();
        let tokens = theme::tokens(cx);

        match state {
            SearchState::Idle => Vec::new(),

            SearchState::Pending => vec![
                div()
                    .type_scale(theme::TEXT_BODY)
                    .text_color(tokens.text_secondary)
                    .child(PENDING)
                    .into_any_element(),
            ],

            SearchState::Results(tracks) => {
                let player = self.player.clone();
                let mut children = Vec::with_capacity(tracks.len() + 1);

                children.push(
                    div()
                        .type_scale(theme::TEXT_SECTION_TITLE)
                        .text_color(tokens.text_primary)
                        .child(RESULTS_TITLE)
                        .into_any_element(),
                );

                children.push(
                    v_flex()
                        .w_full()
                        .children(tracks.iter().map(|track| {
                            let handed_over = track.clone();

                            TrackRow::new(
                                SharedString::from(format!("search-{}", track.id)),
                                track.title.clone(),
                            )
                            .artist(track.artists.clone())
                            .duration(track.duration)
                            // A guest's results are not a dead end: activation
                            // hands the track to the player, which then reads the
                            // real limit for this session and offers sign-in if
                            // one applies. Search itself never refuses.
                            .on_activate({
                                let player = player.clone();
                                let track = handed_over.clone();
                                move |_, _, cx| {
                                    // The player resolves the track's limit from
                                    // response fields and hands it to the session,
                                    // so its notice describes this track rather
                                    // than the session in general — and one
                                    // activation costs one fetch, not two.
                                    let track = track.clone();
                                    player.update(cx, |player, cx| {
                                        player.set_track(track, None, cx);
                                    });

                                    let id = handed_over.id.clone();
                                    player.update(cx, |player, cx| player.load_track(&id, cx));
                                }
                            })
                        }))
                        .into_any_element(),
                );

                children
            }

            SearchState::Empty => {
                vec![notice(EMPTY_TITLE, EMPTY_DETAIL, &tokens).into_any_element()]
            }

            SearchState::Failed(_) => {
                let vm = self.vm.clone();

                vec![
                    v_flex()
                        .w_full()
                        .items_start()
                        .gap(theme::SPACE_S)
                        .child(notice(FAILED_TITLE, FAILED_DETAIL, &tokens))
                        .child(
                            div()
                                .id("search-retry")
                                .px(theme::SPACE_M)
                                .py(px(8.))
                                .rounded(theme::RADIUS_M)
                                .border_1()
                                .border_color(tokens.border_hairline)
                                .cursor_pointer()
                                .type_scale(theme::TEXT_BODY)
                                .text_color(tokens.text_primary)
                                .hover(|this| this.bg(tokens.hover_overlay))
                                .child(RETRY)
                                .on_click(move |_, _, cx| {
                                    vm.update(cx, |vm, cx| vm.retry(cx));
                                }),
                        )
                        .into_any_element(),
                ]
            }
        }
    }
}

/// A title and a supporting line — the shape both the empty and the failure
/// states take.
fn notice(title: &'static str, detail: &'static str, tokens: &theme::Tokens) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(
            div()
                .type_scale(theme::TEXT_SECTION_TITLE)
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
