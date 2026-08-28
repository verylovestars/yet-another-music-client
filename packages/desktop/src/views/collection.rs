use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
    svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, BorderedButton, TrackRow, TypeScaleExt as _, theme};

use super::route_page;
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

pub struct Collection {
    vm: Entity<CollectionVm>,
    player: Entity<PlayerVm>,
    search: SearchBar,
    /// Render-local: a scroll position belongs to this instance of the view, and
    /// it is the only thing that carries the offset across a route switch.
    scroll_handle: ScrollHandle,
    /// Retained: the library has to follow the session without a re-navigation,
    /// and a dropped subscription stops delivery silently.
    _session: Subscription,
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
            move |_, session, cx| {
                let signed_in = session.read(cx).is_authenticated();

                vm.update(cx, |vm, cx| {
                    if signed_in {
                        vm.load_tracks(cx);
                    } else {
                        vm.clear(cx);
                    }
                });
            }
        });

        Self {
            vm,
            search: SearchBar::new(player.clone(), window, cx),
            player,
            scroll_handle: ScrollHandle::new(),
            _session: subscription,
        }
    }

    /// Move keyboard focus into this route's search field.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.focus(window, cx);
    }

    fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.select_tab(tab, cx));
        // A new tab starts at the top; the previous tab's offset means nothing
        // here.
        self.scroll_handle.set_offset(gpui::Point::default());
    }
}

impl Render for Collection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        route_page(
            "collection-body",
            TITLE,
            &self.search,
            &self.scroll_handle,
            cx,
            |cx| {
                // Both reads are subscriptions: a command's notify repaints this
                // page, and so does a session change.
                let vm = self.vm.read(cx);
                let tab = vm.tab();
                let library = vm.library().clone();
                let notice = vm.notice();
                let signed_in = SessionVm::global(cx).read(cx).is_authenticated();

                vec![
                    toolbar(tab, &library, cx).into_any_element(),
                    body(tab, &library, notice, signed_in, cx),
                ]
            },
        )
    }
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
    notice: Option<&'static str>,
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
                    },
                )),
            )
            .into_any_element();
    }

    if library.is_empty_collection() {
        // Empty, and not offered a retry: nothing failed.
        return two_lines(EMPTY_TITLE, EMPTY_DETAIL, &tokens).into_any_element();
    }

    // One handle for the whole list, shared into every row. This line and the
    // `Rc::clone` below used to be a `to_vec()` and a per-row deep copy of it:
    // at 1370 liked tracks that was 1371 copies of a 1370-element `Vec<String>`
    // — about 1.88 million string allocations — rebuilt on every frame this
    // page rendered, which while scrolling is every frame.
    let ids = library.queue_ids();

    v_flex()
        .w_full()
        .when_some(notice, |this, notice| {
            this.child(
                div()
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_secondary)
                    .child(notice),
            )
        })
        .children(
            library
                .rows()
                .iter()
                .enumerate()
                .map(|(index, track)| {
                    let queue = Rc::clone(&ids);
                    let unlike_id = track.id.clone();

                    TrackRow::new(
                        SharedString::from(format!("liked-{}", track.id)),
                        track.title.clone(),
                    )
                    .artist(track.artists.clone())
                    .duration(track.duration)
                    // Every row here is, by construction, a liked track.
                    .liked(true)
                    .on_activate(cx.listener(move |this, _, _, cx| {
                        let queue = Rc::clone(&queue);
                        this.player
                            .update(cx, |player, cx| player.play_queue(queue, index, cx));
                    }))
                    .on_toggle_like(cx.listener(move |this, _, _, cx| {
                        let id = unlike_id.clone();
                        this.vm.update(cx, |vm, cx| vm.unlike(&id, cx));
                    }))
                })
                .collect::<Vec<_>>(),
        )
        .into_any_element()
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
