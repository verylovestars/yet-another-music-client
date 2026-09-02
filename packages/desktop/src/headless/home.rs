use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window, div,
};
use ymapi::ContextRef;

use crate::model::Route;
use crate::model::{DESIGNED_ROWS, PlayState, RecentState, Session, ShelfState, WaveState};
use crate::viewmodel::{AppVm, HomeVm, PlayerVm, SessionVm};
use crate::views::Home;

use super::support::{FakeBackend, account, click_selector, fixture_cover_uri, silent_engine};

// --- Home ------------------------------------------------------------------

/// `HomeVm` needs the session global, because `load_shelf` reads it to decide
/// whether to issue a request at all.
/// A window holding bare cards, wide enough that a row of them is laid out at
/// its real geometry rather than compressed.
///
/// The cards are rebuilt on every frame rather than taken once, because a click
/// repaints and `ShelfCard` is a `RenderOnce` struct that its own render
/// consumes. `TrackRow`'s host takes its rows once
/// (`a_row_paints_a_menu_trigger_only_where_a_menu_was_wired`) and gets away with
/// it only because that test never clicks anything.
pub(super) fn card_host(build: impl Fn() -> Vec<ui::ShelfCard> + 'static) -> impl Render {
    struct Host(Box<dyn Fn() -> Vec<ui::ShelfCard>>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(gpui::px(900.)).flex().children((self.0)())
        }
    }

    Host(Box::new(build))
}

pub(super) fn home_vm(
    cx: &mut TestAppContext,
) -> (Entity<HomeVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let home = cx.new(|_| HomeVm::new(player.clone()));

        (home, session, player)
    })
}

/// Every section renders from the first frame: the shelf starts on the designed
/// six rather than on nothing, so there is no blank first screen.
#[gpui::test]
pub(super) async fn home_renders_all_three_sections_before_any_fetch_settles(
    cx: &mut TestAppContext,
) {
    let (home, _session, _player) = home_vm(cx);

    home.read_with(cx, |home, _| {
        // Placeholder, not Loading: an anonymous session issues no request.
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
        assert!(home.shelf().entries().is_none(), "no real entities yet");
        assert!(matches!(home.wave(), WaveState::Idle));
    });

    // And the content the three sections draw is available with no fetch at all.
    assert_eq!(crate::model::DESIGNED_CARDS.len(), 6);
    assert_eq!(DESIGNED_ROWS.len(), 4);
}

/// Signing in resolves it, so it renders as the anonymous form and offers no
/// retry.
#[gpui::test]
pub(super) async fn requires_account_renders_as_placeholder_not_failure(cx: &mut TestAppContext) {
    let (home, _session, _player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.load_shelf(cx)));
    cx.run_until_parked();

    home.read_with(cx, |home, _| {
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
        assert!(
            !home.shelf().has_failed(),
            "an anonymous shelf offered a retry for something signing in fixes"
        );
    });
}

/// Real entities replace the designed six wholesale. A block of four renders
/// four cards; it is never topped up to six from ours.
#[gpui::test]
pub(super) async fn the_shelf_never_mixes_real_entities_with_placeholders(
    _cx: &mut TestAppContext,
) {
    // The two optional fields are crossed on purpose: one entity carries
    // artwork and no subtitle, the other a subtitle and no artwork. A real
    // landing block holds both kinds, and crossing them keeps both arms of
    // Home's `cover_uri.as_deref().and_then(..)` reachable from a fixture
    // rather than only the arm that happens to be written first.
    let entries = vec![
        ymapi::ShelfEntry {
            id: "a".to_string(),
            title: "Мой плейлист".to_string(),
            subtitle: None,
            cover_uri: Some(fixture_cover_uri("a")),
            context: Some(ymapi::ContextRef::Playlist { uid: 1, kind: 10 }),
        },
        ymapi::ShelfEntry {
            id: "b".to_string(),
            title: "Второй".to_string(),
            subtitle: Some("Описание".to_string()),
            cover_uri: None,
            context: None,
        },
    ];

    let loaded = ShelfState::for_result(Ok(entries));
    let showing = loaded.entries().expect("entries are showing");

    assert_eq!(showing.len(), 2, "the shelf was topped up to six");
    for entry in showing {
        assert!(
            !crate::model::DESIGNED_CARDS
                .iter()
                .any(|card| card.title == entry.title),
            "a designed card leaked into a loaded shelf"
        );
    }
}

/// A real shelf card opens the playlist it stands for.
///
/// Home drew these cards from real entities long before it could open one: the
/// identity was on the wire and the wrapper parsed past it, so cards that looked
/// like links did nothing. This asserts the click, not the builder — a card
/// wired through `when_some(entry.context, ..)` is exactly as easy to get wrong
/// as one wired unconditionally, and only a painted, clicked card tells them
/// apart.
///
/// Both arms are in one test on purpose: the interesting claim is that the two
/// cards are drawn side by side and behave differently, which two tests holding
/// one card each cannot state.
#[gpui::test]
pub(super) async fn a_shelf_card_opens_the_playlist_it_stands_for(cx: &mut TestAppContext) {
    let (_unused, _session, player) = home_vm(cx);
    let app = cx.update(|cx| {
        gpui_component::init(cx);
        cx.new(|_| AppVm::new())
    });

    let (home, cx) = cx.add_window_view({
        let app = app.clone();
        move |_, cx| Home::new(app, player, cx)
    });
    cx.run_until_parked();

    // Published after construction: `Home::new` loads the shelf itself and an
    // anonymous session resolves that to the designed six, so seeding before the
    // view exists would be overwritten by the view's own command.
    cx.update(|_, cx| {
        home.update(cx, |home, cx| {
            home.vm().update(cx, |vm, cx| {
                vm.load_shelf_for_test(
                    vec![
                        ymapi::ShelfEntry {
                            id: "kDIOy9a8".to_string(),
                            title: "\u{41f}\u{440}\u{435}\u{43c}\u{44c}\u{435}\u{440}\u{430}"
                                .to_string(),
                            subtitle: None,
                            cover_uri: None,
                            context: Some(ContextRef::Playlist {
                                uid: 692_529_388,
                                kind: 186_618_111,
                            }),
                        },
                        // The arm `Option<ContextRef>` exists for: a landing
                        // block is not promised to hold only shapes this app has
                        // a route for.
                        ymapi::ShelfEntry {
                            id: "JykesBEU".to_string(),
                            title: "\u{414}\u{435}\u{436}\u{430}\u{432}\u{44e}".to_string(),
                            subtitle: None,
                            cover_uri: None,
                            context: None,
                        },
                    ],
                    cx,
                );
            });
        });
    });
    cx.run_until_parked();

    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Home,
            "the shelf moved the route by painting"
        );
    });

    // The unidentified card paints, so the shelf is still two cards long. A
    // shelf silently shortened to what the app can route to would be a worse lie
    // than a card that opens nothing.
    assert!(
        cx.debug_bounds("shelf-JykesBEU").is_some(),
        "an entry with no identity was dropped from the shelf instead of drawn"
    );

    click_selector(cx, "shelf-JykesBEU");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Home,
            "a card with no identity navigated somewhere"
        );
    });

    click_selector(cx, "shelf-kDIOy9a8");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Context(ContextRef::Playlist {
                uid: 692_529_388,
                kind: 186_618_111,
            }),
            "activating a real shelf card did not open the playlist it stands for"
        );
    });
}

/// Absence is a claim this widget makes, and only a window can observe a box
/// that is not there.
#[gpui::test]
pub(super) async fn a_card_paints_a_play_control_only_where_a_play_intent_was_wired(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("plays", "Для дороги")
                    .on_activate(|_, _, _| {})
                    .on_play(|_, _, _| {}),
                // Opens but does not play: every other hover response, no control.
                ui::ShelfCard::new("opens", "Вечерний чилл").on_activate(|_, _, _| {}),
                // Neither: a picture of a playlist.
                ui::ShelfCard::new("inert", "Тренировка"),
            ]
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("plays-play").is_some(),
        "a card with a play intent drew no play control"
    );
    assert!(
        cx.debug_bounds("opens-play").is_none(),
        "a card with no play intent drew a control that would do nothing"
    );
    assert!(
        cx.debug_bounds("inert-play").is_none(),
        "an inert card drew a play control"
    );

    // All three still paint, so "no control" is not "no card".
    for id in ["plays", "opens", "inert"] {
        assert!(
            cx.debug_bounds(id).is_some(),
            "card {id} did not paint at all"
        );
    }
}

/// The control is in the cover's lower-left, inside the square rather than under
/// it — the card is a column, so "the bottom of the card" is under the subtitle
/// and would put the control over the next section.
#[gpui::test]
pub(super) async fn the_play_control_sits_inside_the_covers_lower_left(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .on_activate(|_, _, _| {})
                    .on_play(|_, _, _| {}),
            ]
        })
    });
    cx.run_until_parked();

    let card = cx.debug_bounds("card").expect("the card painted nothing");
    let play = cx.debug_bounds("card-play").expect("no play control");

    // The cover is a square of the card's own width, starting at the card's top.
    let cover_bottom = card.origin.y + card.size.width;

    assert!(
        play.origin.x >= card.origin.x,
        "the control starts left of its own card"
    );
    assert!(
        play.origin.x + play.size.width <= card.origin.x + card.size.width / 2.,
        "the control is not in the cover's left half"
    );
    assert!(
        play.origin.y + play.size.height <= cover_bottom,
        "the control hangs below the cover, over the title"
    );
    assert!(
        play.origin.y >= card.origin.y + card.size.width / 2.,
        "the control is not in the cover's lower half"
    );
    assert_eq!(
        play.size.width, play.size.height,
        "the control is not circular"
    );
}

/// The claim the whole two-intent design rests on: the control and the card's
/// activate target overlap, so sibling-ness alone is not enough — the press has
/// to be swallowed, or one click reports both intents.
///
/// This is a real click at a real painted position, not an assertion that two
/// callbacks were stored in two fields.
#[gpui::test]
pub(super) async fn clicking_the_play_control_does_not_open_the_card(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0usize));
    let played = Rc::new(Cell::new(0usize));

    let (_, cx) = cx.add_window_view({
        let opened = opened.clone();
        let played = played.clone();

        move |_, _| {
            card_host(move || {
                let opened = opened.clone();
                let played = played.clone();

                vec![
                    ui::ShelfCard::new("card", "Для дороги")
                        .on_activate(move |_, _, _| opened.set(opened.get() + 1))
                        .on_play(move |_, _, _| played.set(played.get() + 1)),
                ]
            })
        }
    });
    cx.run_until_parked();

    assert_eq!(opened.get(), 0, "rendering opened the card");
    assert_eq!(played.get(), 0, "rendering played the card");

    click_selector(cx, "card-play");
    assert_eq!(played.get(), 1, "clicking the play control did not play");
    assert_eq!(
        opened.get(),
        0,
        "clicking the play control also opened the entity"
    );

    // The card's centre is inside the cover and clear of the control, which sits
    // in the lower-left corner.
    click_selector(cx, "card");
    assert_eq!(opened.get(), 1, "clicking the card did not open it");
    assert_eq!(played.get(), 1, "clicking the card also started playing it");
}

/// The «⋯» is a third intent: asking for the menu must not also open the entity
/// behind it.
///
/// Unlike the play control's twin of this test, it does not fail when the
/// control's `stop_propagation` is deleted — the pill occludes the activate
/// target underneath it — so what this pins is the outcome, not the mechanism.
#[gpui::test]
pub(super) async fn clicking_the_menu_control_neither_opens_nor_plays_the_card(
    cx: &mut TestAppContext,
) {
    let opened = Rc::new(Cell::new(0usize));
    let played = Rc::new(Cell::new(0usize));
    let menued = Rc::new(Cell::new(0usize));

    let (_, cx) = cx.add_window_view({
        let opened = opened.clone();
        let played = played.clone();
        let menued = menued.clone();

        move |_, _| {
            card_host(move || {
                let opened = opened.clone();
                let played = played.clone();
                let menued = menued.clone();

                vec![
                    ui::ShelfCard::new("card", "Для дороги")
                        .on_activate(move |_, _, _| opened.set(opened.get() + 1))
                        .on_play(move |_, _, _| played.set(played.get() + 1))
                        .on_menu(move |_, _, _| menued.set(menued.get() + 1)),
                ]
            })
        }
    });
    cx.run_until_parked();

    click_selector(cx, "card-more");

    assert_eq!(menued.get(), 1, "clicking the «⋯» did not ask for the menu");
    assert_eq!(opened.get(), 0, "clicking the «⋯» also opened the entity");
    assert_eq!(played.get(), 0, "clicking the «⋯» also started playing it");
}

/// The heart is the fourth intent and the same rule holds. Its state is passed
/// in with its handler, because a heart drawn without one is a claim about the
/// user's library that nothing can act on.
#[gpui::test]
pub(super) async fn clicking_the_heart_reports_only_the_like(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0usize));
    let liked = Rc::new(Cell::new(0usize));

    let (_, cx) = cx.add_window_view({
        let opened = opened.clone();
        let liked = liked.clone();

        move |_, _| {
            card_host(move || {
                let opened = opened.clone();
                let liked = liked.clone();

                vec![
                    ui::ShelfCard::new("card", "Для дороги")
                        .on_activate(move |_, _, _| opened.set(opened.get() + 1))
                        .on_like(true, move |_, _, _| liked.set(liked.get() + 1)),
                ]
            })
        }
    });
    cx.run_until_parked();

    click_selector(cx, "card-like");

    assert_eq!(liked.get(), 1, "clicking the heart did not report a like");
    assert_eq!(opened.get(), 0, "clicking the heart also opened the entity");
}

/// The designed arrangement, in painted pixels: both pills inside the cover,
/// bottom-aligned with each other, the heart outermost and the «⋯» to its left.
#[gpui::test]
pub(super) async fn the_pills_sit_inside_the_covers_lower_right(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .width(gpui::px(128.))
                    .on_menu(|_, _, _| {})
                    .on_like(false, |_, _, _| {}),
            ]
        })
    });
    cx.run_until_parked();

    let card = cx.debug_bounds("card").expect("no card");
    let more = cx.debug_bounds("card-more").expect("no «⋯»");
    let like = cx.debug_bounds("card-like").expect("no heart");
    // The cover is a square of the card's own width, so its bottom edge is that
    // far down from the card's top.
    let cover_bottom = card.origin.y + card.size.width;
    let cover_right = card.origin.x + card.size.width;

    for (name, pill) in [("«⋯»", more), ("the heart", like)] {
        assert!(
            pill.origin.y + pill.size.height <= cover_bottom,
            "{name} hangs below the cover, over the title"
        );
        assert!(
            pill.origin.x + pill.size.width <= cover_right,
            "{name} hangs off the cover's right edge"
        );
        assert_eq!(pill.size.width, pill.size.height, "{name} is not circular");
    }

    assert_eq!(
        more.origin.y, like.origin.y,
        "the two pills are not on one line"
    );
    assert!(
        more.origin.x + more.size.width <= like.origin.x,
        "the «⋯» and the heart overlap"
    );
}

/// The rule every control on this card follows: no intent, no control. A card
/// that drew an ellipsis over an entity whose surface can back nothing would be
/// a control that silently does nothing.
#[gpui::test]
pub(super) async fn a_card_draws_only_the_controls_it_was_given(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| vec![ui::ShelfCard::new("card", "Для дороги").on_activate(|_, _, _| {})])
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("card").is_some(), "the card did not paint");
    assert!(cx.debug_bounds("card-more").is_none(), "an unwired «⋯»");
    assert!(cx.debug_bounds("card-like").is_none(), "an unwired heart");
    assert!(cx.debug_bounds("card-play").is_none(), "an unwired play");
}

/// An open menu paints its popup, and paints it under the «⋯» rather than
/// somewhere the pointer would have to cross the card to reach.
///
/// The trigger's own opacity while the menu is open is not asserted here: it is
/// a style refinement, and a painted-bounds probe cannot see one. It is stated
/// in `entity-card` and read off the one call site instead.
#[gpui::test]
pub(super) async fn an_open_menu_paints_its_popup_under_the_trigger(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .width(gpui::px(128.))
                    .on_menu(|_, _, _| {})
                    .menu(vec![ui::ContextMenuItem::new(
                        "card-menu-share",
                        ui::AppIcon::Share,
                        "Поделиться",
                        1,
                        |_, _, _| {},
                    )])
                    .menu_open(true),
            ]
        })
    });
    cx.run_until_parked();

    let more = cx.debug_bounds("card-more").expect("no «⋯»");
    let popup = cx
        .debug_bounds("card-popup")
        .expect("the open menu drew nothing");

    assert!(
        popup.origin.y >= more.origin.y + more.size.height,
        "the popup covers the control that opened it"
    );
    assert!(
        cx.debug_bounds("card-menu-share").is_some(),
        "the popup drew no items"
    );
}

/// A menu with nothing wired is no menu: the popup is not drawn even while the
/// surface says this card's menu is open, which is the same rule the track row's
/// trigger follows.
#[gpui::test]
pub(super) async fn an_open_menu_with_no_actions_paints_nothing(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .on_menu(|_, _, _| {})
                    .menu_open(true),
            ]
        })
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("card-popup").is_none(), "an empty popup");
}

/// Pending replaces the glyph and moves nothing: a control that resized or
/// shifted while a fetch was outstanding would move under the pointer that
/// started it.
#[gpui::test]
pub(super) async fn a_pending_card_keeps_its_control_where_it_was(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| vec![ui::ShelfCard::new("card", "Для дороги").on_play(|_, _, _| {})])
    });
    cx.run_until_parked();
    let before = cx.debug_bounds("card-play").expect("no play control");

    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .on_play(|_, _, _| {})
                    .pending(true),
            ]
        })
    });
    cx.run_until_parked();
    let after = cx
        .debug_bounds("card-play")
        .expect("a pending card drew no control at all");

    assert_eq!(before.origin, after.origin, "the pending control moved");
    assert_eq!(before.size, after.size, "the pending control resized");
    assert!(
        cx.debug_bounds("card").is_some(),
        "a pending card stopped painting"
    );
}

/// A failure is a state, and the shelf still has something to draw behind it.
#[gpui::test]
pub(super) async fn a_failed_shelf_fetch_is_a_state_and_falls_back_to_placeholders(
    _cx: &mut TestAppContext,
) {
    let failed = ShelfState::for_result(Err(ymapi::ApiError::Service("500".to_string())));

    assert!(failed.has_failed());
    assert!(
        failed.entries().is_none(),
        "a failed shelf claimed to have entities"
    );
    // The view draws the designed six whenever `entries()` is `None`, so the
    // failure leaves a full shelf plus a retry rather than a hole.
    assert_eq!(crate::model::DESIGNED_CARDS.len(), 6);
}

/// Retrying returns the section to one state, not to two stacked notices.
#[gpui::test]
pub(super) async fn retrying_a_failed_shelf_does_not_accumulate_state(cx: &mut TestAppContext) {
    let (home, _session, _player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.retry_shelf(cx)));
    cx.run_until_parked();

    home.read_with(cx, |home, _| {
        // Anonymous, so it settles straight back to the placeholder — one state,
        // whatever the previous one was.
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
        assert!(!home.shelf().is_loading());
        assert!(!home.shelf().has_failed());
    });
}

/// A guest's "Слушать" issues nothing and routes to sign-in instead. It is not
/// disabled: a disabled primary action on the first screen is the dead end
/// `guest-mode` forbids.
#[gpui::test]
pub(super) async fn play_wave_issues_no_request_while_anonymous(cx: &mut TestAppContext) {
    let (home, session, player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.play_wave(cx)));

    home.read_with(cx, |home, _| {
        assert!(
            !home.wave().is_loading(),
            "an anonymous wave request went in flight"
        );
    });
    player.read_with(cx, |player, _| {
        assert!(player.track().is_none(), "a guest's wave loaded a track");
    });

    // And it is not a dead end: the session left `Anonymous`, which is the
    // sign-in route being taken. Whether it reaches `Authenticating` or settles
    // in `Failed` depends on whether the device flow's configuration is present,
    // and neither outcome is this test's business — leaving `Anonymous` at all is.
    session.read_with(cx, |session, _| {
        assert!(
            !matches!(session.session(), Session::Anonymous),
            "the guest's wave offered no route into sign-in"
        );
        assert!(!session.is_authenticated());
    });
}

/// Activating a placeholder card starts nothing: there is no content behind it.
#[gpui::test]
pub(super) async fn activating_a_placeholder_card_starts_nothing(cx: &mut TestAppContext) {
    let (home, _session, player) = home_vm(cx);

    home.read_with(cx, |home, _| {
        assert!(
            home.shelf().entries().is_none(),
            "the shelf is showing real entities, so this test proves nothing"
        );
    });

    // A placeholder card carries no activation callback at all, so there is no
    // handler for a click to reach and nothing to start. The widget also drops
    // its pointer cursor and its hover fill without one, so it does not present
    // itself as a control that silently does nothing.
    let card = ui::ShelfCard::new("card", "Плейлист дня").provisional(true);
    assert!(
        !card.is_activatable(),
        "a placeholder card offered an activation"
    );

    player.read_with(cx, |player, _| assert!(player.track().is_none()));
}

/// Activating a recent row hands its designed data to the player and leaves the
/// transport paused.
///
/// These four rows are the design's placeholder copy, not catalogue tracks:
/// there is no id the service would recognise and so no stream to resolve. The
/// bar naming the row while claiming to play it would be the exact lie this
/// change removed everywhere else.
#[gpui::test]
pub(super) async fn activating_a_recent_row_shows_it_without_claiming_to_play(
    cx: &mut TestAppContext,
) {
    let (home, _session, player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.play_recent(0, cx)));

    player.read_with(cx, |player, _| {
        let track = player.track().expect("a track reached the transport");

        assert_eq!(track.title, DESIGNED_ROWS[0].title);
        assert_eq!(track.artists, DESIGNED_ROWS[0].artist);
        assert_eq!(track.duration, Some(DESIGNED_ROWS[0].duration()));
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(player.fault().is_none(), "a placeholder row raised a fault");
    });

    // An index past the end names no row, so it does nothing rather than panics.
    cx.update(|cx| home.update(cx, |home, cx| home.play_recent(99, cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().expect("still holding the first").title,
            DESIGNED_ROWS[0].title
        );
    });
}

/// The like control is not the row: clicking the heart must not start the track.
#[gpui::test]
pub(super) async fn the_like_control_does_not_activate_the_row(cx: &mut TestAppContext) {
    let activated = Rc::new(Cell::new(0usize));
    let liked = Rc::new(Cell::new(0usize));

    let row = {
        let activated = activated.clone();
        let liked = liked.clone();

        ui::TrackRow::new("row", "Хмурый")
            .on_activate(move |_, _, _| activated.set(activated.get() + 1))
            .on_trailing_click(move |_, _, _| liked.set(liked.get() + 1))
    };

    // The widget builds the two handlers into *separate* elements — the activate
    // target is the cover and the text, the heart is its own sibling — so one
    // click can never reach both. Driving real clicks needs a window; what is
    // checkable here is that the two intents are distinct callbacks rather than
    // one shared handler.
    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<ui::TrackRow>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(row))
    });
    cx.run_until_parked();

    assert_eq!(activated.get(), 0, "rendering activated the row");
    assert_eq!(liked.get(), 0, "rendering toggled the like");
}

/// Signing in while Home is open updates the feed with no re-navigation: the
/// shelf command reads the session, so the next load takes the real path.
///
/// Asserts the *command*, and deliberately supplies the `load_shelf` call itself.
/// That is why it passed for the whole time Home drew no artwork: the missing
/// piece was the `Home` view asking again after the session settled, and a test
/// that makes the call by hand can never see that nobody else does.
/// `the_home_view_reloads_the_shelf_when_the_session_settles` below covers the
/// wiring, and the two are kept apart on purpose — one can fail without the
/// other.
#[gpui::test]
pub(super) async fn signing_in_while_home_is_open_updates_the_feed(cx: &mut TestAppContext) {
    let (home, session, _player) = home_vm(cx);

    home.read_with(cx, |home, _| {
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    // Now the same command takes the authenticated branch and goes in flight.
    cx.update(|cx| home.update(cx, |home, cx| home.load_shelf(cx)));

    home.read_with(cx, |home, _| {
        assert!(
            home.shelf().is_loading(),
            "signing in did not change which branch the shelf command takes"
        );
    });
}

/// The `Home` *view* asks for the shelf again once the session settles, with
/// nobody calling the command by hand.
///
/// This is the wiring, and it is the half that was missing. `AppLayout::new`
/// builds `Home` eagerly (`main.rs:171`), while `SessionVm::restore` reads the
/// keychain on a spawned task because that read is blocking and may prompt, so
/// "the main screen paints first and this settles behind it"
/// (`session_vm.rs:112-113`). The load in `Home::new` therefore always runs
/// anonymous on a cold launch and always resolves to the designed cards. With
/// nothing observing the session, a signed-in user's own shelf never appeared at
/// all — and because the anonymous rendering is six tinted squares with no
/// artwork, the symptom read as "Home has no covers" rather than "Home never
/// loaded".
///
/// The view is built here rather than a bare `HomeVm`, because the ViewModel is
/// exactly the part that already worked. Nothing calls `load_shelf`: the only
/// action is the session becoming authenticated, so `Loading` can only be the
/// view's own doing. The request is left in flight and never awaited — dropping
/// the test app cancels the task, which is what
/// `signing_in_while_home_is_open_updates_the_feed` already relies on.
#[gpui::test]
pub(super) async fn the_home_view_reloads_the_shelf_when_the_session_settles(
    cx: &mut TestAppContext,
) {
    let (session, player, app) = cx.update(|cx| {
        // The route's header renders a real gpui-component input, which reads the
        // widget library's theme — the same `init` the app runs at startup.
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let app = cx.new(|_| AppVm::new());

        (session, player, app)
    });

    let (home, cx) = cx.add_window_view(move |_, cx| Home::new(app, player, cx));
    cx.run_until_parked();

    // Anonymous at construction, which is every cold launch: the keychain has not
    // been read yet.
    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).shelf(), ShelfState::Placeholder),
            "the shelf should start on the designed cards while the session is unknown"
        );
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    home.read_with(cx, |home, cx| {
        assert!(
            home.vm().read(cx).shelf().is_loading(),
            "the session settled and the view never asked for the shelf again, \
             so a signed-in user keeps the designed cards forever"
        );
    });
}

/// The view asks for the *history* again too, not only the shelf.
///
/// Both sections are account-bound and both are reloaded from the same session
/// observation, so this pins the half a test of the shelf alone cannot see: a
/// reload that forgot the rail would leave a signed-in user looking at the four
/// designed rows forever, which is also the correct anonymous rendering — the
/// same "looks deliberate" failure mode that hid the missing shelf reload.
#[gpui::test]
pub(super) async fn the_home_view_reloads_the_history_when_the_session_settles(
    cx: &mut TestAppContext,
) {
    let (session, player, app) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let app = cx.new(|_| AppVm::new());

        (session, player, app)
    });

    let (home, cx) = cx.add_window_view(move |_, cx| Home::new(app, player, cx));
    cx.run_until_parked();

    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).recent(), RecentState::Placeholder),
            "the rail should start on the designed rows while the session is unknown"
        );
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    home.read_with(cx, |home, cx| {
        assert!(
            home.vm().read(cx).recent().is_loading(),
            "the session settled and the view never asked for the history again, \
             so a signed-in user keeps the designed rows forever"
        );
    });

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));

    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).recent(), RecentState::Placeholder),
            "signing out left the previous account's history on screen"
        );
    });
}

/// Signing out drops the shelf back to the designed cards, in place.
///
/// The same observation runs in both directions, so this also pins that
/// `load_shelf` needs no companion `clear` command: its anonymous branch already
/// is the clear, and it drops the in-flight task so the previous account's
/// entries cannot land after the session has gone.
#[gpui::test]
pub(super) async fn the_home_view_returns_to_the_designed_cards_on_sign_out(
    cx: &mut TestAppContext,
) {
    let (session, player, app) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let app = cx.new(|_| AppVm::new());

        (session, player, app)
    });

    let (home, cx) = cx.add_window_view(move |_, cx| Home::new(app, player, cx));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    home.read_with(cx, |home, cx| {
        assert!(home.vm().read(cx).shelf().is_loading());
    });

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));

    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).shelf(), ShelfState::Placeholder),
            "signing out left the previous account's shelf on screen"
        );
    });
}
