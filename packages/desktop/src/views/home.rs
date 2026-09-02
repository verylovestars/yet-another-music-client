use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    div, linear_color_stop, linear_gradient, px, rgb, rgba, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{
    AppIcon, BorderedButton, LoadingLine, PROVISIONAL_NOTE, SPINNER_SIZE_SMALL, ShelfCard,
    TrackRow, TypeScaleExt as _, theme,
};
use ymapi::CoverSize;

use super::route_page;
use crate::copy::RETRY;
use crate::model::{DESIGNED_CARDS, DESIGNED_ROWS, RecentState, Route, ShelfState, WaveState};
use crate::viewmodel::{AppVm, HomeVm, PlayerVm, SessionVm};

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Главное";

/// Hero copy (§4.1).
const HERO_TITLE: &str = "Моя волна";
const HERO_SUBTITLE: &str = "Бесконечный поток, который подстраивается под вас";
const HERO_PLAY: &str = "Слушать";
const CHIP_MOOD: &str = "Под настроение";
const CHIP_GENRE: &str = "По жанру";

/// Shelf copy (§4.2).
const SHELF_TITLE: &str = "Собрано для вас";
const SHELF_ALL: &str = "Все";

/// Recent copy (§4.3).
const RECENT_TITLE: &str = "Недавно прослушанное";

/// Copy this change adds beyond the design, recorded in its `design.md`.
/// The marking an inert control carries. Distinct from `PROVISIONAL_NOTE`,
/// which marks placeholder *content*: a chip is a control that does not work
/// yet, not data standing in for the user's own.
const CHIP_SOON: &str = "Скоро";
const WAVE_LOADING: &str = "Включаем волну…";
const WAVE_FAILED: &str = "Не удалось включить волну";
const SHELF_LOADING: &str = "Собираем подборку…";
const SHELF_FAILED: &str = "Не удалось загрузить подборку";
const RECENT_LOADING: &str = "Смотрим историю прослушиваний…";
const RECENT_FAILED: &str = "Не удалось загрузить историю";

/// Hero geometry (§4.1).
const HERO_HEIGHT: gpui::Pixels = px(126.);
/// The card width the Home row uses (§4.2); the component's own is 158.
const SHELF_CARD_WIDTH: gpui::Pixels = px(140.);
/// Pill radius (§4.1, §5). Larger than any radius token, so it is the design's
/// value used directly.
const PILL_RADIUS: gpui::Pixels = px(20.);

pub struct Home {
    vm: Entity<HomeVm>,
    /// Navigation, held rather than reached for: a recent card opens the entity
    /// it stands for, and this is the one command that does it.
    app: Entity<AppVm>,
    /// Render-local, and the reason the body's offset survives navigating away:
    /// GPUI drops the element state of an element it did not render last frame.
    scroll_handle: ScrollHandle,
    /// The recent rail's own horizontal offset, held for the same reason as the
    /// body's — element state does not survive a frame the element missed, and
    /// this rail is missed on every visit to another route.
    rail_scroll: ScrollHandle,
    /// Retained: dropping a `Subscription` unsubscribes it.
    _session: Subscription,
}

impl Home {
    pub fn new(app: Entity<AppVm>, player: Entity<PlayerVm>, cx: &mut Context<Self>) -> Self {
        let vm = cx.new(|_| HomeVm::new(player.clone()));
        let session = SessionVm::global(cx);

        // Started from a command, not from `render`: a redraw requested during
        // the draw phase is silently discarded.
        vm.update(cx, |vm, cx| {
            vm.load_shelf(cx);
            vm.load_recent(cx);
        });

        // The shelf is account-bound, and this view is built once during
        // `AppLayout::new` (`main.rs:171`) — before `SessionVm::restore` has read
        // the keychain, because that read is blocking and may prompt, so it is
        // deliberately deferred so "the main screen paints first and this settles
        // behind it" (`session_vm.rs:112-113`). The load above therefore always
        // runs anonymous on a cold launch and always resolves to the designed
        // cards. Without this observation nothing ever asked again, so a
        // signed-in user's own shelf never appeared at all — and because the
        // anonymous rendering is six tinted squares with no artwork, the symptom
        // was "Home has no covers" rather than "Home never loaded".
        //
        // The same shape `Collection` already uses (`views/collection.rs:146-167`)
        // and for the same reason: the session is the only thing that decides
        // whether there is a shelf at all, so a change in it reloads in place,
        // with no navigation. `load_shelf` covers both directions on its own — it
        // returns to the placeholder state when there is no token — so there is no
        // second command to branch to here.
        //
        // No scroll reset, unlike Collection's: this replaces six cards with a few
        // cards in a row that does not scroll, and the page offset still describes
        // the same page.
        //
        // Only the sign-in transition counts. `SessionVm` also notifies when a
        // playback limit is recorded after an activation, and reloading both
        // rows on that made a click on a track refetch the page.
        let mut was_signed_in = session.read(cx).is_authenticated();
        let _session = cx.observe(&session, {
            let vm = vm.clone();
            move |_this: &mut Self, session, cx| {
                let signed_in = session.read(cx).is_authenticated();
                if signed_in == was_signed_in {
                    return;
                }
                was_signed_in = signed_in;

                vm.update(cx, |vm, cx| {
                    vm.load_shelf(cx);
                    // Both, because both are account-bound and both are wrong
                    // for the session that just ended. Loading only the shelf
                    // here is the defect that kept a signed-in user's own shelf
                    // off the screen entirely until it was noticed.
                    vm.load_recent(cx);
                });
            }
        });

        Self {
            vm,
            app,
            scroll_handle: ScrollHandle::new(),
            rail_scroll: ScrollHandle::new(),
            _session,
        }
    }

    /// The ViewModel this view built for itself.
    ///
    /// `#[cfg(test)]` and read-only. `Collection` is handed its ViewModel by the
    /// shell, so its tests already hold one (`main.rs:172`); `Home` constructs its
    /// own (`main.rs:171`), so there is no other way for a test to assert that
    /// *the view* issued a command. Asserting on the ViewModel a test created
    /// itself proves the command works and says nothing about the wiring, which is
    /// the gap that let the missing session observation ship.
    #[cfg(test)]
    pub(crate) fn vm(&self) -> &Entity<HomeVm> {
        &self.vm
    }
}

impl Render for Home {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        route_page("home-body", TITLE, &self.scroll_handle, cx, |cx| {
            // Reading the ViewModel here is the subscription: a command's
            // notify repaints the feed. Both states are cheap to clone.
            let vm = self.vm.read(cx);
            let shelf = vm.shelf().clone();
            let recent = vm.recent().clone();
            let wave = vm.wave().clone();

            vec![
                hero(&wave, &self.vm, cx).into_any_element(),
                shelf_section(&shelf, &self.vm, &self.app, cx).into_any_element(),
                recent_section(&recent, &self.vm, &self.app, &self.rail_scroll, cx)
                    .into_any_element(),
            ]
        })
    }
}

/// The wave hero (§4.1).
fn hero(wave: &WaveState, vm: &Entity<HomeVm>, cx: &mut Context<Home>) -> impl IntoElement + use<> {
    let tokens = theme::tokens(cx);
    let vm = vm.clone();
    let status = if wave.is_loading() {
        Some(WAVE_LOADING)
    } else if wave.has_failed() {
        Some(WAVE_FAILED)
    } else {
        None
    };

    h_flex()
        .w_full()
        .flex_none()
        .h(HERO_HEIGHT)
        .justify_between()
        .rounded(theme::RADIUS_L)
        // 270 degrees points the gradient line to the left edge, so `hero-a`
        // starts at the right — the design's own angle.
        .bg(linear_gradient(
            270.,
            linear_color_stop(tokens.hero_a, 0.),
            linear_color_stop(tokens.hero_b, 1.),
        ))
        // The hero clips its own content: GPUI has no stacking context to lean
        // on and no sticky positioning to escape.
        .overflow_hidden()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .justify_center()
                .gap(px(12.))
                .px(px(24.))
                .child(
                    div()
                        .type_scale(theme::TEXT_HERO)
                        .text_color(tokens.text_primary)
                        .child(HERO_TITLE),
                )
                .child(
                    div()
                        .type_scale(theme::TEXT_BODY)
                        .text_color(tokens.text_secondary)
                        .child(HERO_SUBTITLE),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(theme::SPACE_S)
                        .child(
                            h_flex()
                                .id("hero-play")
                                .flex_none()
                                .items_center()
                                .gap(theme::SPACE_XS)
                                .px(px(16.))
                                .py(px(9.))
                                .rounded(PILL_RADIUS)
                                .bg(tokens.accent)
                                .cursor_pointer()
                                .hover(|this| this.opacity(0.9))
                                .child(
                                    svg()
                                        .path(AppIcon::Play.path())
                                        .size(px(14.))
                                        .flex_none()
                                        // `accent` is theme-independent, so its
                                        // foreground has to be too.
                                        .text_color(theme::Tokens::light().text_primary),
                                )
                                .child(
                                    div()
                                        .type_scale(theme::TEXT_BODY_STRONG)
                                        .text_color(theme::Tokens::light().text_primary)
                                        .child(HERO_PLAY),
                                )
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    vm.update(cx, |vm, cx| vm.play_wave(cx));
                                })),
                        )
                        .child(chip("hero-chip-mood", CHIP_MOOD, &tokens))
                        .child(chip("hero-chip-genre", CHIP_GENRE, &tokens))
                        .when_some(status, |this, status| {
                            this.child(
                                div()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_secondary)
                                    .child(status),
                            )
                        }),
                ),
        )
        .child(
            // The art's gradient is a background on the div, not an SVG: `svg()`
            // discards colour in the file and keeps only the alpha channel.
            h_flex()
                .flex_none()
                .size(HERO_HEIGHT)
                .items_center()
                .justify_center()
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(rgb(0xFFD02B), 0.),
                    linear_color_stop(rgb(0xFFEFA8), 1.),
                ))
                .child(
                    svg()
                        .path(AppIcon::AudioLines.path())
                        .size(px(52.))
                        // The design records this as a deliberate literal (§1).
                        .text_color(rgba(0x1A1A1ACC)),
                ),
        )
}

/// One of the hero's two chips. Provisional and inert: the design gives the
/// chips' geometry and nothing about the surface they would open, so shipping an
/// invented picker would be worse than shipping a marked stub.
fn chip(id: &'static str, label: &'static str, tokens: &theme::Tokens) -> impl IntoElement + use<> {
    h_flex()
        .id(id)
        .flex_none()
        .items_center()
        .gap(px(4.))
        .px(px(13.))
        .py(px(8.))
        .rounded(PILL_RADIUS)
        .bg(tokens.chip_surface)
        .border_1()
        .border_color(tokens.border_hairline)
        .type_scale(theme::TEXT_SMALL)
        .text_color(tokens.text_secondary)
        .child(label)
        .child(
            div()
                .type_scale(theme::TEXT_MICRO)
                .text_color(tokens.text_tertiary)
                .child(CHIP_SOON),
        )
}

/// The shelf (§4.2).
fn shelf_section(
    shelf: &ShelfState,
    vm: &Entity<HomeVm>,
    app: &Entity<AppVm>,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let tokens = theme::tokens(cx);
    let retry_vm = vm.clone();
    // The same navigator `recent_section` already takes, rather than a second
    // one: "what does opening a card mean" is one answer, and threading it twice
    // is how the two rails would come to disagree.
    let app = app.clone();

    let cards: Vec<AnyElement> = match shelf.entries() {
        // Real entities replace the designed six wholesale — never topped up,
        // so a block of four renders four cards.
        Some(entries) => entries
            .iter()
            .map(|entry| {
                ShelfCard::new(
                    SharedString::from(format!("shelf-{}", entry.id)),
                    entry.title.clone(),
                )
                .subtitle(entry.subtitle.clone())
                .width(SHELF_CARD_WIDTH)
                // The size is a property of the slot, not of the entity: a
                // 140 px card is 280 device px at 2×, so `Card` (400×400) is
                // the smallest named size that is not soft. The service's size
                // template is resolved by `ymapi::cover_url` and nowhere else —
                // Home passes the entity's `cover_uri` through unmodified and
                // chooses only the size.
                .cover(
                    entry
                        .cover_uri
                        .as_deref()
                        .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
                )
                // Opening it, not playing it — the same disposition the recent
                // rail takes and for the same reason: the card stands for a
                // playlist, and the screen it opens is where playing one is
                // decided.
                //
                // Only when the entry resolved an identity. A landing block is
                // not promised to hold only shapes this app has a route for, and
                // `ShelfCard` draws no cursor and no hover for a card with no
                // activation, so an unidentified entry renders as what it is: a
                // picture of a playlist.
                .when_some(entry.context, |card, context| {
                    let app = app.clone();
                    let route = Route::Context(context);

                    card.on_activate(move |_, _, cx| {
                        app.update(cx, |app, cx| app.navigate(route, cx));
                    })
                })
                .into_any_element()
            })
            .collect(),

        None => DESIGNED_CARDS
            .iter()
            .map(|card| {
                // No cover, deliberately: these six stand for data that does
                // not exist, so there is no `cover_uri` to resolve and no
                // address to request. The tint *is* their artwork.
                ShelfCard::new(SharedString::from(card.title), card.title)
                    .subtitle(Some(card.subtitle))
                    .width(SHELF_CARD_WIDTH)
                    .tint(rgb(card.tint))
                    .provisional(true)
                    .into_any_element()
            })
            .collect(),
    };

    // Loading and failure both speak in the section head, and they say it
    // differently: work in flight is the design's spinner beside its hint
    // (§12.3), a failure is a line of copy beside a retry.
    let hint = shelf.is_loading().then_some(SHELF_LOADING);
    let status = shelf.has_failed().then_some(SHELF_FAILED);
    let provisional = shelf.entries().is_none();

    v_flex()
        .w_full()
        .gap(px(12.))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .items_baseline()
                        .gap(theme::SPACE_S)
                        .child(
                            div()
                                .type_scale(theme::TEXT_SECTION_TITLE)
                                .text_color(tokens.text_primary)
                                .child(SHELF_TITLE),
                        )
                        // The precedence is wholesale — either all six cards are
                        // the user's or all six are ours — so the marking belongs
                        // to the section rather than to each card.
                        .when(provisional, |this| {
                            this.child(
                                div()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_tertiary)
                                    .child(PROVISIONAL_NOTE),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(theme::SPACE_S)
                        .when_some(hint, |this, hint| {
                            this.child(
                                LoadingLine::new("shelf-spinner", hint).size(SPINNER_SIZE_SMALL),
                            )
                        })
                        .when_some(status, |this, status| {
                            this.child(
                                div()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_secondary)
                                    .child(status),
                            )
                        })
                        .when(shelf.has_failed(), |this| {
                            this.child(BorderedButton::new("shelf-retry", RETRY).on_click(
                                cx.listener(move |_, _, _, cx| {
                                    retry_vm.update(cx, |vm, cx| vm.retry_shelf(cx));
                                }),
                            ))
                        })
                        .child(
                            div()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_secondary)
                                .child(SHELF_ALL),
                        ),
                ),
        )
        // No CSS grid: the cards are siblings in an `h_flex` at the design's own
        // gap of 20 (§4.2), laid out from the left.
        //
        // `justify_between` was here and is deliberately gone. It was chosen when
        // the row always held exactly six cards, to absorb the 19 px of slack six
        // 140 px cards leave in the ~959 px content card
        // (`archive/2026-08-26-home-feed/design.md:175`). That reasoning does not
        // survive a row whose length the service decides: the landing feed
        // returned *two* entities for a real account, and `space_between` spread
        // them to opposite edges with some 680 px of dead air between them. The
        // spec already promises a short block renders short rather than being
        // topped up with placeholders ("Landing returns fewer than six entities",
        // `archive/2026-08-26-home-feed/specs/home-feed/spec.md:88-92`); two cards
        // have to read as two cards for that promise to mean anything.
        //
        // Left-aligned is also strictly closer to §4.2's stated gap. Under
        // `space_between` six cards sat at an effective ~23.8 px apart, never the
        // 20 the design writes; now every gap is 20 and the slack collects at the
        // end of the row. Nothing is lost on the narrow-window side either: the
        // cards are `flex_none`, so `space_between` could not compress them, and
        // once the row overflows `space_between` degenerates to flex-start — the
        // behaviour that is now simply stated outright.
        .child(
            h_flex()
                .w_full()
                .items_start()
                .justify_start()
                .gap(px(20.))
                .children(cards),
        )
}

/// "Недавно прослушанное" (§4.3), and the account's own listening.
///
/// Two forms, chosen by what there is to show. With history: one horizontally
/// scrolling rail of covered cards, as many as the service returned. Without —
/// anonymous, in flight, failed, or an account that has played nothing — the four
/// designed rows, marked provisional, which is the same rendering this section
/// had before it had a source.
fn recent_section(
    recent: &RecentState,
    vm: &Entity<HomeVm>,
    app: &Entity<AppVm>,
    rail_scroll: &ScrollHandle,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let tokens = theme::tokens(cx);
    let retry_vm = vm.clone();
    let app = app.clone();

    let hint = recent.is_loading().then_some(RECENT_LOADING);
    let status = recent.has_failed().then_some(RECENT_FAILED);
    let provisional = recent.contexts().is_none();

    let body = match recent.contexts() {
        Some(contexts) => {
            let cards: Vec<_> = contexts
                .iter()
                .map(|context| {
                    // Keyed by the identity, not by the title: two playlists may
                    // share a title, and GPUI keeps hover and scroll state per
                    // element id.
                    ShelfCard::new(
                        SharedString::from(format!("recent-{}", context.context.element_key())),
                        context.title.clone(),
                    )
                    .subtitle(context.subtitle.clone())
                    .width(SHELF_CARD_WIDTH)
                    // The size is the slot's, not the entity's: 140 px is 280
                    // device px at 2x, so `Card` (400x400) is the smallest named
                    // size that is not soft. `ymapi::cover_url` is the one
                    // resolver; the path is passed through unmodified.
                    .cover(
                        context
                            .cover_uri
                            .as_deref()
                            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
                    )
                    // Opening it, not playing it: the card stands for a playlist
                    // or an album, and the screen it opens is where playing one
                    // is decided. The player, the queue and the transport are
                    // untouched by this.
                    .on_activate({
                        let app = app.clone();
                        let route = Route::Context(context.context);

                        move |_, _, cx| {
                            app.update(cx, |app, cx| app.navigate(route, cx));
                        }
                    })
                    .into_any_element()
                })
                .collect();

            let mut rail = h_flex()
                .id("recent-rail")
                .w_full()
                .items_start()
                .justify_start()
                .gap(px(20.));

            // GPUI converts a *vertical* wheel delta into horizontal travel on
            // an element that scrolls only in x, unless this is set — and
            // `Style::default()` leaves it `false`
            // (`gpui-0.2.2/src/style.rs:741`, `src/elements/div.rs:2424-2437`).
            // The listener is bubble-phase and does not stop propagation, so
            // without this a wheel over the rail would scroll the page *and*
            // drag the rail sideways at once. GPUI's own comment calls it
            // "hijacked" (`src/style.rs:172-179`). There is no fluent setter for
            // it in 0.2.2, so the refinement is written directly.
            rail.style().restrict_scroll_to_axis = Some(true);

            rail.overflow_x_scroll()
                .track_scroll(rail_scroll)
                .children(cards)
                .into_any_element()
        }

        // The designed rows, unchanged: two columns of two. They are not
        // reshaped into cards, because four fake covered cards in a rail read as
        // real history at a glance, while these already read as the app's own
        // filler and are marked as such.
        None => {
            let column = |indices: std::ops::Range<usize>, cx: &mut Context<Home>| {
                let children: Vec<_> = indices
                    .map(|index| {
                        let row = &DESIGNED_ROWS[index];

                        TrackRow::new(SharedString::from(row.title), row.title)
                            .artist(row.artist)
                            .duration(Some(row.duration()))
                            .provisional(true)
                            .on_activate(cx.listener(move |this, _, _, cx| {
                                this.vm.update(cx, |vm, cx| vm.play_recent(index, cx));
                            }))
                    })
                    .collect();

                v_flex().flex_1().min_w_0().children(children)
            };

            let half = DESIGNED_ROWS.len() / 2;

            h_flex()
                .w_full()
                .items_start()
                .gap(theme::SPACE_L)
                .child(column(0..half, cx))
                .child(column(half..DESIGNED_ROWS.len(), cx))
                .into_any_element()
        }
    };

    v_flex()
        .w_full()
        .gap(px(12.))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .items_baseline()
                        .gap(theme::SPACE_S)
                        .child(
                            div()
                                .type_scale(theme::TEXT_SECTION_TITLE)
                                .text_color(tokens.text_primary)
                                .child(RECENT_TITLE),
                        )
                        // Marked exactly when the rows are ours. Real history
                        // carries no marking, because it is the user's own.
                        .when(provisional, |this| {
                            this.child(
                                div()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_tertiary)
                                    .child(PROVISIONAL_NOTE),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(theme::SPACE_S)
                        .when_some(hint, |this, hint| {
                            this.child(
                                LoadingLine::new("recent-spinner", hint).size(SPINNER_SIZE_SMALL),
                            )
                        })
                        .when_some(status, |this, status| {
                            this.child(
                                div()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_secondary)
                                    .child(status),
                            )
                        })
                        // This section's own retry, separate from the shelf's:
                        // the two requests fail independently, so one notice and
                        // one button per section rather than one for the page.
                        .when(recent.has_failed(), |this| {
                            this.child(BorderedButton::new("recent-retry", RETRY).on_click(
                                cx.listener(move |_, _, _, cx| {
                                    retry_vm.update(cx, |vm, cx| vm.retry_recent(cx));
                                }),
                            ))
                        }),
                ),
        )
        .child(body)
}
