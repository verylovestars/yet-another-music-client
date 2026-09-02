use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{AppContext as _, BackgroundExecutor, Entity, TestAppContext, VisualTestContext};
use std::time::Duration;
use ymapi::{AccessToken, ApiError, ContextRef, PlaybackLimit, TrackSummary};

use crate::features::Player;
use crate::model::Route;
use crate::model::{CollectionTab, LibraryState, PlayState, PreferencesStore};
use crate::viewmodel::{
    AppVm, CollectionVm, EntityBackend, LibraryVm, LikedVm, LikesVm, PlayerVm, PlaylistCreateVm,
    PreferencesVm, SessionVm,
};
use crate::views::{Collection, Liked};

use super::support::{
    FakeBackend, FakeGenres, account, click_selector, silent_engine, track_with_id,
};

// --- The real views --------------------------------------------------------

use super::library::{FakeLibrary, sign_in};
use super::likes::FakeLikes;
use super::player::summary;
use super::playlists::FakeCreate;
use super::track_rows::{install_likes, liked};

/// The player bar renders, and the play/pause command repaints it. This is the
/// click-through that used to need a mouse.
#[gpui::test]
pub(super) async fn the_player_renders_and_repaints_on_toggle(cx: &mut TestAppContext) {
    let executor = cx.executor();

    let (player_vm, _session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // The bar's NowPlaying zone reads the liked set to decide its heart, so
        // that global has to stand before the view is built — exactly as it
        // does in `AppLayout::new`.
        let likes = cx.new(|_| LikesVm::new(FakeLikes::new(executor)));
        LikesVm::set_global(likes, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // A track, because the transport does not start what it does not have.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });

        (player, session)
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    // `set_track` left the transport playing, which is what a resolved
    // activation does.
    assert_eq!(
        player_vm.read_with(cx, |vm, _| vm.play_state()),
        PlayState::Playing
    );

    cx.update(|_, cx| player_vm.update(cx, |vm, cx| vm.toggle_play(cx)));
    cx.run_until_parked();

    assert_eq!(
        player_vm.read_with(cx, |vm, _| vm.play_state()),
        PlayState::Paused,
        "the command did not reach the ViewModel"
    );
}

/// Everything the Collection route reads, wired to fakes.
///
/// Every one of these is a *global* the page reaches for — the session, the
/// liked set, the preferences an activation reads — plus the two entities the
/// view is handed. Installed together because the page has two sources and a
/// test that installed one would exercise a state the app never renders.
pub(super) type CollectionFixtures = (
    Entity<CollectionVm>,
    Entity<LibraryVm>,
    Entity<PlayerVm>,
    Entity<SessionVm>,
    Rc<FakeLikes>,
    Rc<FakeLibrary>,
    Rc<FakeEntities>,
);

pub(super) fn collection_globals(cx: &mut TestAppContext) -> CollectionFixtures {
    let executor = cx.executor();

    cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // The card reads the liked ids from this global and previews six of
        // them; the shelves read the snapshot from that one.
        let likes = install_likes(executor.clone(), cx);

        let backend = FakeLibrary::new(executor.clone());
        let library = cx.new(|_| LibraryVm::new(backend.clone()));
        LibraryVm::set_global(library.clone(), cx);

        // The `Плейлисты` body reaches this global in its constructor, so a
        // test that built the page without it would panic before rendering.
        let create = cx.new(|_| PlaylistCreateVm::new(FakeCreate::new(executor)));
        PlaylistCreateVm::set_global(create, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        let entities = FakeEntities::new();

        (
            cx.new(|_| CollectionVm::new(entities.clone())),
            library,
            player,
            session,
            likes,
            backend,
            entities,
        )
    })
}

/// Collection renders in both session states, and signing in while it is open
/// changes what it renders — with no navigation and no restart.
#[gpui::test]
pub(super) async fn collections_renders_in_both_session_states(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);

    let (_, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.run_until_parked();

    // Anonymous: the tab row is designed structure and renders whole, while the
    // account-bound body is the invitation — and neither source issued a
    // request to draw it.
    assert_eq!(CollectionTab::ALL.len(), 4, "a tab left the header");
    assert_eq!(CollectionTab::default(), CollectionTab::Overview);
    assert_eq!(
        likes.fetches.get(),
        0,
        "an anonymous open fetched liked ids"
    );
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "an anonymous open fetched the collection snapshot"
    );
    for tab in CollectionTab::ALL {
        assert!(
            cx.debug_bounds(tab.label()).is_some(),
            "{tab:?} is missing from the anonymous header"
        );
    }
    assert!(
        cx.debug_bounds("collection-liked-cover").is_none(),
        "the anonymous body drew the Liked card"
    );

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Signing in fills both sources with no navigation: the view's session
    // observation loads in place.
    assert_eq!(
        likes.fetches.get(),
        1,
        "signing in with Collection open did not load the liked ids"
    );
    assert_eq!(
        snapshots.snapshots.get(),
        1,
        "signing in with Collection open did not load the snapshot"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            vm.is_watching_likes(),
            "the preview is not following the liked set"
        );
    });
    assert!(
        cx.debug_bounds("collection-liked-cover").is_some(),
        "signing in did not draw the Liked card, so the anonymous assertion \
         above proves nothing"
    );
}

/// The tab row is the same four tabs over every body, and pressing one both
/// selects it and returns the body to the top.
///
/// The header is a *sibling* of the scroll area, so the tabs cannot scroll away
/// — but nothing about a body says so, and a body drawn as the page's whole
/// content would take them with it.
#[gpui::test]
pub(super) async fn the_tab_row_is_identical_over_every_body(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);
    likes.answer_with(&["1", "2"]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.run_until_parked();

    let all_tabs_present = |cx: &mut VisualTestContext, state: &str| {
        for tab in CollectionTab::ALL {
            assert!(
                cx.debug_bounds(tab.label()).is_some(),
                "{tab:?} is missing from the header while {state}"
            );
        }
    };

    all_tabs_present(cx, "anonymous");

    // Loading: the snapshot and the ids are both still in flight.
    snapshots.delay.set(Some(Duration::from_secs(5)));
    likes.delay.set(Some(Duration::from_secs(5)));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    all_tabs_present(cx, "loading");

    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    all_tabs_present(cx, "loaded");

    // And every one of them is still a control: pressing the last tab selects
    // it, and the provisional body it lands on draws no card.
    view.update(cx, |view, _| {
        view.scroll_to_for_test(gpui::Point {
            x: gpui::px(0.),
            y: gpui::px(400.),
        });
    });
    click_selector(cx, CollectionTab::Artists.label());

    // Asserted on the selected tab rather than on the card's absence:
    // `debug_bounds` accumulates across frames, so an element that has ever been
    // painted in this window keeps answering.
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Artists);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.offset_for_test(),
            gpui::Point::default(),
            "a tab switch left the previous tab's scroll offset in place"
        );
    });
    all_tabs_present(cx, "the artists grid");

    // And the last of the four, which has a grid of its own now: the tab row is
    // identical over it too.
    click_selector(cx, CollectionTab::Playlists.label());
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Playlists);
    });
    all_tabs_present(cx, "the playlists grid");
}

/// The Overview's preview, drawn and hydrated: six liked ids, six real rows.
///
/// The metadata is handed over rather than fetched — `CollectionVm` asks the
/// service for it, and these tests are about what the *rows* do once it is
/// there.
pub(super) fn preview_page<'a>(
    cx: &'a mut TestAppContext,
    ids: &[&str],
) -> (
    Entity<Collection>,
    Entity<PlayerVm>,
    Rc<FakeLikes>,
    &'a mut VisualTestContext,
) {
    let (vm, library, player, session, likes, _snapshots, _entities) = collection_globals(cx);
    likes.answer_with(ids);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        let player = player.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.hydrate_for_test(rows, cx);
            // The real metadata request is in flight against a service that is
            // not there; dropping it keeps the test off the network.
            vm.clear_task_for_test();
        })
    });
    cx.run_until_parked();

    (view, player, likes, cx)
}

/// A preview row is a real `ui::TrackRow`, and activating one starts the whole
/// liked list from *that* row — the same queue the card's `Слушать` starts, at a
/// different index.
///
/// The card previews six of a longer list, so "the queue is the liked set" and
/// "the start is this row" are two separate claims: the upcoming count answers
/// the first and could only be right for one index.
#[gpui::test]
pub(super) async fn a_preview_row_plays_the_liked_queue_from_its_own_index(
    cx: &mut TestAppContext,
) {
    let (_view, player, _likes, cx) = preview_page(cx, &["1", "2", "3", "4", "5", "6", "7", "8"]);

    // The fifth row: the second column's second entry, which no off-by-one over
    // the column chunking can reach by accident.
    click_selector(cx, "collection-preview-5-activate");

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            3,
            "the row did not start the whole liked list from its own index"
        );
    });

    // And the first row starts the same list from the top, which is what the
    // card's own `Слушать` does.
    click_selector(cx, "collection-preview-1-activate");
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            7,
            "the first preview row did not start the list from the top"
        );
    });
}

/// The heart is drawn filled — every preview row is a liked track by
/// construction — and pressing it routes to `LikesVm`, so the row leaves the
/// preview with no bookkeeping of its own.
#[gpui::test]
pub(super) async fn a_preview_rows_heart_toggles_through_the_likes_viewmodel(
    cx: &mut TestAppContext,
) {
    let (_view, _player, likes, cx) = preview_page(cx, &["1", "2", "3"]);

    let first_row = cx
        .debug_bounds("collection-preview-1-trailing")
        .expect("a preview row drew no trailing control, so it is not a real TrackRow");
    let second_row = cx
        .debug_bounds("collection-preview-2-trailing")
        .expect("a preview row drew no trailing control, so it is not a real TrackRow");
    // The slot is measured from the first row, not from the window: the card
    // centres its contents vertically, so losing a row moves every row a little.
    let second_slot = second_row.origin.y - first_row.origin.y;

    click_selector(cx, "collection-preview-2-trailing");

    assert_eq!(
        likes.mutations(),
        vec![("2".to_string(), false)],
        "the heart did not ask `LikesVm` to unlike this track"
    );

    // The derive is the removal: the unliked id leaves the set, so the row below
    // it takes its place with nothing having removed anything.
    cx.update(|_, cx| {
        assert_eq!(
            LikesVm::global(cx).read(cx).liked().shared_ids().as_ref(),
            ["1".to_string(), "3".to_string()],
            "the unlike never reached the liked set"
        );
    });
    cx.run_until_parked();

    let first_row = cx
        .debug_bounds("collection-preview-1-trailing")
        .expect("the first row left the preview");
    let promoted = cx
        .debug_bounds("collection-preview-3-trailing")
        .expect("the row below the unliked one left the preview too");
    assert_eq!(promoted.origin.x, second_row.origin.x);
    assert_eq!(
        promoted.origin.y - first_row.origin.y,
        second_slot,
        "the unliked row is still holding its place in the preview"
    );
}

/// The preview's menus obey the shared `MenuState`: at most one is open, a
/// second row's opening moves the slot, and a row's own trigger closes it.
#[gpui::test]
pub(super) async fn a_preview_rows_menu_opens_and_closes_under_the_shared_state(
    cx: &mut TestAppContext,
) {
    let (view, _player, _likes, cx) = preview_page(cx, &["1", "2", "3", "4"]);

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row(),
            None,
            "a preview menu was open before anything was clicked"
        );
    });

    // The lower row first: an open popup occludes what is under it, so the
    // second trigger has to be one the first popup is not sitting on.
    click_selector(cx, "collection-preview-3-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("collection-preview-3"),
            "the trigger did not open its own row's menu"
        );
    });
    assert!(
        cx.debug_bounds("collection-preview-3-popup").is_some(),
        "the trigger opened no popup"
    );

    click_selector(cx, "collection-preview-1-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("collection-preview-1"),
            "opening a second row's menu did not move the open slot to it"
        );
    });

    // The trigger is a toggle, so the same row closes rather than reopening.
    click_selector(cx, "collection-preview-1-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row(),
            None,
            "clicking the open row's own trigger did not close its menu"
        );
    });
}

/// The Liked card's three responsive states, from `Board - Liked Card Responsive
/// States`: the preview sits beside the info block on a wide card, beneath it on
/// a medium one, and collapses to one column under a 72 px cover on a narrow
/// one.
///
/// Driven from the *window*, which is the only input the card has: the state is
/// decided before layout runs, from `body_content_width(viewport)`.
///
/// One test rather than three, because the claim is that the same card moves
/// between the states as the window resizes — three separate windows would each
/// prove only that one width draws something.
#[gpui::test]
pub(super) async fn the_liked_card_takes_its_three_responsive_states(cx: &mut TestAppContext) {
    let (_view, _player, _likes, cx) = preview_page(cx, &["1", "2", "3", "4", "5", "6"]);

    // Wide. `body_content_width(1400) = 1257`, comfortably over the 959 the
    // board's own wide screen draws the card at.
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(1080.)));
    cx.run_until_parked();

    let cover = cx
        .debug_bounds("collection-liked-cover")
        .expect("the wide card drew no cover");
    let play = cx
        .debug_bounds("collection-liked-play")
        .expect("the wide card drew no play pill");
    let first = cx
        .debug_bounds("collection-preview-1-activate")
        .expect("the wide card drew no preview row");

    assert_eq!(
        cover.size.width,
        gpui::px(96.),
        "the wide card did not draw the designed 96 px cover"
    );
    assert!(
        first.origin.x > cover.origin.x + cover.size.width,
        "the wide preview is not to the right of the cover ({:?} vs {:?})",
        first.origin.x,
        cover.origin.x + cover.size.width
    );
    assert!(
        first.origin.x > play.origin.x + play.size.width,
        "the wide preview is not to the right of the info column's actions"
    );

    // Medium. `body_content_width(900) = 757`: under 959 and over 560, so the
    // card stacks but keeps two preview columns and the 96 px cover.
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(1080.)));
    cx.run_until_parked();

    let cover = cx
        .debug_bounds("collection-liked-cover")
        .expect("the medium card drew no cover");
    let play = cx
        .debug_bounds("collection-liked-play")
        .expect("the medium card drew no play pill");
    let first = cx
        .debug_bounds("collection-preview-1-activate")
        .expect("the medium card drew no preview row");
    let fourth = cx
        .debug_bounds("collection-preview-4-activate")
        .expect("the medium card drew no fourth preview row");

    assert_eq!(
        cover.size.width,
        gpui::px(96.),
        "the medium card resized the cover, which only the compact state does"
    );
    assert!(
        first.origin.y >= play.origin.y + play.size.height,
        "the medium preview is not below the actions row"
    );
    assert!(
        fourth.origin.x > first.origin.x,
        "the medium preview lost its second column"
    );

    // Compact. `body_content_width(600) = 457`, under 560.
    cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(1080.)));
    cx.run_until_parked();

    let cover = cx
        .debug_bounds("collection-liked-cover")
        .expect("the compact card drew no cover");
    let play = cx
        .debug_bounds("collection-liked-play")
        .expect("the compact card drew no play pill");
    let rows: Vec<gpui::Bounds<gpui::Pixels>> = [
        "collection-preview-1-activate",
        "collection-preview-2-activate",
        "collection-preview-3-activate",
        "collection-preview-4-activate",
        "collection-preview-5-activate",
        "collection-preview-6-activate",
    ]
    .into_iter()
    .map(|selector| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("the compact card drew no {selector}"))
    })
    .collect();

    assert_eq!(
        cover.size.width,
        gpui::px(72.),
        "the compact card did not step the cover down to 72"
    );
    assert!(
        rows[0].origin.y >= play.origin.y + play.size.height,
        "the compact preview is not below the actions row"
    );
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(
            row.origin.x,
            rows[0].origin.x,
            "compact row {} is not in the single column",
            index + 1
        );
        if index > 0 {
            assert!(
                row.origin.y > rows[index - 1].origin.y,
                "compact row {} is not stacked under the one before it",
                index + 1
            );
        }
    }
}

// --- The `Артисты` tab ------------------------------------------------------

/// The whole Collection route, wired to fakes and handed a `LibraryVm` whose
/// backend a test can steer.
///
/// A helper rather than the four lines repeated in every test below: every one
/// of them opens the same window on the same fixtures and differs only in what
/// the fake was told to answer.
pub(super) fn open_collection(
    cx: &mut TestAppContext,
) -> (
    Entity<Collection>,
    Entity<CollectionVm>,
    Entity<SessionVm>,
    Rc<FakeLibrary>,
    &mut VisualTestContext,
) {
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });

    (view, vm, session, snapshots, cx)
}

/// Select `Артисты` on an open Collection view, as a click on the tab does.
pub(super) fn select_artists(view: &Entity<Collection>, cx: &mut VisualTestContext) {
    click_selector(cx, CollectionTab::Artists.label());
    cx.run_until_parked();
    let _ = view;
}

/// Anonymity is the invitation, and nothing was asked of the service to draw
/// it — not the snapshot and not one artist.
#[gpui::test]
pub(super) async fn the_artists_tab_invites_an_anonymous_user_to_sign_in(cx: &mut TestAppContext) {
    let (view, vm, _session, snapshots, cx) = open_collection(cx);
    cx.run_until_parked();

    select_artists(&view, cx);

    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Artists));
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "an anonymous Артисты issued a snapshot request"
    );
    assert!(
        snapshots.artist_chunks.borrow().is_empty(),
        "an anonymous Артисты hydrated an artist"
    );
    // Asserted on absence rather than on the invitation's own bounds: neither
    // `BorderedButton` nor `PillButton` carries a debug selector, and
    // `debug_bounds` accumulates across frames anyway — so "no card from an
    // account has ever been painted in this window" is the checkable form, and
    // it holds only because this window has drawn nothing else.
    assert!(
        cx.debug_bounds("collection-liked-cover").is_none(),
        "an anonymous Артисты drew account-bound content"
    );
    assert_eq!(
        crate::views::collection_copy()
            .iter()
            .filter(|line| line.contains("Войдите"))
            .count(),
        1,
        "the invitation is written twice, so the two bodies can drift apart"
    );
}

/// Selecting the tab asks the library to load, and asking twice loads once:
/// `ensure_loaded` is idempotent, which is what makes calling it on every
/// selection safe.
#[gpui::test]
pub(super) async fn selecting_the_artists_tab_loads_the_library_exactly_once(
    cx: &mut TestAppContext,
) {
    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&[11, 22, 33], &[]);

    sign_in(&session, cx);
    cx.run_until_parked();
    let after_sign_in = snapshots.snapshots.get();
    assert_eq!(after_sign_in, 1, "signing in did not load the collection");

    select_artists(&view, cx);
    select_artists(&view, cx);
    click_selector(cx, CollectionTab::Overview.label());
    select_artists(&view, cx);

    assert_eq!(
        snapshots.snapshots.get(),
        after_sign_in,
        "selecting the tab issued a second snapshot request"
    );
}

/// The four bodies that are not the grid, each reached from the library's own
/// state and each distinct from the others.
#[gpui::test]
pub(super) async fn the_artists_tab_draws_a_failure_and_an_empty_collection_differently(
    cx: &mut TestAppContext,
) {
    // A failed snapshot offers the retry, and the retry reloads.
    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.refuse_snapshot.set(true);

    sign_in(&session, cx);
    cx.run_until_parked();
    select_artists(&view, cx);

    // The tab still renders and the failure is a state, not a panic.
    cx.update(|_, cx| {
        assert!(
            LibraryVm::global(cx).read(cx).artists().has_failed(),
            "a refused snapshot did not fail the artists part"
        );
    });

    // `Повторить`'s command, invoked where the button invokes it. The button's
    // own bounds are not clickable in a test — neither `PillButton` nor
    // `EmptyState` carries a debug selector — so the command and the reset it
    // is paired with are exercised through the view's own method.
    snapshots.refuse_snapshot.set(false);
    snapshots.answer_with(&[], &[]);
    let before = snapshots.snapshots.get();

    view.update(cx, |view, _| {
        view.scroll_grid_to_for_test(gpui::point(gpui::px(0.), gpui::px(-160.)));
    });
    cx.update(|_, cx| view.update(cx, |view, cx| view.retry_library(cx)));
    cx.run_until_parked();

    assert_eq!(
        snapshots.snapshots.get(),
        before + 1,
        "`Повторить` did not ask the library to load again"
    );
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.grid_offset_for_test(),
            gpui::Point::default(),
            "a retry left the grid's previous offset in place"
        );
    });

    // And the reloaded, genuinely empty collection is not a failure.
    cx.update(|_, cx| {
        let artists = LibraryVm::global(cx).read(cx).artists().clone();

        assert!(!artists.has_failed(), "the retry did not clear the failure");
        assert!(
            artists.is_empty_collection(),
            "an account that likes no artist is not reported as empty"
        );
    });
}

/// The empty collection and the failure are different words with different
/// controls: nothing on the empty body suggests a request failed.
#[gpui::test]
pub(super) async fn an_empty_artist_collection_is_not_a_failure(_cx: &mut TestAppContext) {
    let copy = crate::views::collection_copy();

    let empty = "В коллекции пока нет исполнителей";
    let failed = "Не удалось загрузить исполнителей";

    assert!(copy.contains(&empty), "the empty title is not in the copy");
    assert!(
        copy.contains(&failed),
        "the failure title is not in the copy"
    );
    assert!(copy.contains(&"Отмечайте исполнителей сердечком, чтобы они появились здесь"));

    assert!(!empty.contains("Не удалось"), "{empty}");
    assert!(!failed.contains("пока нет"), "{failed}");
    assert!(!empty.contains("ещё не готов"), "{empty}");
    assert!(!failed.contains("ещё не готов"), "{failed}");
}

/// The whole point of windowing: the per-frame row count is bounded by the
/// viewport, and a collection several times larger builds no more rows.
#[gpui::test]
pub(super) async fn the_artists_grid_builds_a_bounded_number_of_rows(cx: &mut TestAppContext) {
    // Both counts are far past what one viewport of rows can hold, which is
    // what makes the comparison below about windowing rather than about a grid
    // that happens to fit.
    let small: Vec<u64> = (1..=200).collect();

    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&small, &[]);

    sign_in(&session, cx);
    cx.run_until_parked();
    select_artists(&view, cx);

    let built = view.read_with(cx, |view, _| view.built_rows());
    assert!(built > 0, "the grid built no rows at all");
    assert!(
        built <= small.len(),
        "the grid built more rows than it has artists"
    );

    // Five times the collection, in a window of the same height.
    let large: Vec<u64> = (1..=1000).collect();
    snapshots.answer_with(&large, &[]);
    cx.update(|_, cx| {
        LibraryVm::global(cx).update(cx, |library, cx| library.retry(cx));
    });
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.built_rows()),
        built,
        "the per-frame row count grew with the collection, so the grid is not \
         windowed"
    );
}

/// Every planned id gets a cell in the snapshot's order, whatever has hydrated
/// — and the offset the tab was left at is not moved by an arrival.
#[gpui::test]
pub(super) async fn hydration_fills_the_grid_without_moving_it(cx: &mut TestAppContext) {
    // Long enough that the grid genuinely overflows the test window: a scroll
    // offset is clamped to the content, so a grid that fits would report zero
    // however it was set and this test would pass on nothing.
    let ids: Vec<u64> = (1..=400).collect();

    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&ids, &[]);
    // Held open a chunk at a time, so the tail of the fan-out is still coming
    // while the grid is on screen and scrolled.
    snapshots.delay.set(Some(Duration::from_secs(5)));

    sign_in(&session, cx);
    cx.run_until_parked();

    // The snapshot, then the first chunk of summaries: the plan is known and
    // the grid has something in it, which is the state this test is about.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    select_artists(&view, cx);
    cx.update(|_, cx| {
        let artists = LibraryVm::global(cx).read(cx).artists().clone();

        assert_eq!(artists.keys().len(), ids.len(), "the plan is not the whole");
        assert!(
            !artists.items().is_empty() && artists.items().len() < ids.len(),
            "the fan-out is not part-way through, so this test proves nothing"
        );
    });

    // Negative, because a list scrolled down carries its content upward — a
    // positive offset is clamped away and would make the assertion below pass
    // on a grid that never moved at all.
    let offset = gpui::point(gpui::px(0.), gpui::px(-400.));
    view.update(cx, |view, _| view.scroll_grid_to_for_test(offset));
    assert_ne!(
        view.read_with(cx, |view, _| view.grid_offset_for_test()),
        gpui::Point::default(),
        "the grid never moved, so the assertion below proves nothing"
    );

    // The rest of the fan-out lands, batch after batch.
    cx.executor().advance_clock(Duration::from_secs(600));
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.grid_offset_for_test(),
            offset,
            "an artist summary landing moved the grid's scroll offset"
        );
    });

    // And the plan is intact: one cell per liked id, in the snapshot's order,
    // none dropped and none doubled.
    cx.update(|_, cx| {
        let artists = LibraryVm::global(cx).read(cx).artists().clone();

        assert_eq!(artists.keys(), ids.as_slice(), "the snapshot order moved");
        assert_eq!(
            artists.items().len(),
            ids.len(),
            "the fan-out finished without filling every cell"
        );
    });
}

/// Signing out clears the grid on the same frame, and signing back in fills it
/// again with no re-navigation.
#[gpui::test]
pub(super) async fn the_artists_grid_follows_the_session(cx: &mut TestAppContext) {
    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&[7, 8, 9], &[]);

    sign_in(&session, cx);
    cx.run_until_parked();
    select_artists(&view, cx);

    assert!(
        view.read_with(cx, |view, _| view.built_rows()) > 0,
        "a signed-in Артисты drew no grid"
    );

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    cx.update(|_, cx| {
        assert!(
            !LibraryVm::global(cx).read(cx).artists().is_loaded(),
            "signing out left the previous account's artists in the library"
        );
    });

    sign_in(&session, cx);
    cx.run_until_parked();

    cx.update(|_, cx| {
        assert!(
            LibraryVm::global(cx).read(cx).artists().is_loaded(),
            "signing back in did not refill the grid without a re-navigation"
        );
    });
}

// --- The `Альбомы` tab ------------------------------------------------------

/// Everything an `Альбомы` test drives: the view, the navigator a card
/// activates, the player it must not touch, and the library behind it.
pub(super) struct AlbumsTab<'a> {
    pub(super) view: Entity<Collection>,
    app: Entity<AppVm>,
    pub(super) player: Entity<PlayerVm>,
    library: Entity<LibraryVm>,
    snapshots: Rc<FakeLibrary>,
    pub(super) entities: Rc<FakeEntities>,
    pub(super) cx: &'a mut VisualTestContext,
}

/// A `Collection` showing `Альбомы`, signed in, with `ids` liked albums.
pub(super) fn albums_tab<'a>(cx: &'a mut TestAppContext, ids: &[u64]) -> AlbumsTab<'a> {
    let (vm, library, player, session, _likes, snapshots, entities) = collection_globals(cx);
    snapshots.answer_with(&[], ids);

    let app_out = Rc::new(RefCell::new(None));
    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        let player = player.clone();
        let app_out = app_out.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            *app_out.borrow_mut() = Some(app.clone());
            Collection::new(vm, library, player, app, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    let app = app_out.borrow().clone().expect("the navigator was built");

    // The route the user is actually on when they press a card. Without it the
    // navigator still reports its default, and `rail_route` would answer about a
    // journey nobody made.
    cx.update(|_, cx| {
        app.update(cx, |app, cx| app.navigate(Route::Collection, cx));
    });
    click_selector(cx, CollectionTab::Albums.label());

    AlbumsTab {
        view,
        app,
        player,
        library,
        snapshots,
        entities,
        cx,
    }
}

/// Selecting the tab asks the library to load, and asks exactly once — a second
/// selection with the library already loaded issues nothing, because
/// `ensure_loaded` is idempotent.
#[gpui::test]
pub(super) async fn selecting_the_albums_tab_loads_the_library_exactly_once(
    cx: &mut TestAppContext,
) {
    let (vm, library, _player, session, _likes, snapshots, _entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[11, 22]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "the library loaded before anything asked for it"
    );

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();
    assert_eq!(
        snapshots.snapshots.get(),
        1,
        "selecting `Альбомы` did not load the collection"
    );
    library.read_with(cx, |library, _| {
        assert_eq!(library.albums().keys().len(), 2);
    });

    // Away and back, with the library already loaded.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Artists, cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    assert_eq!(
        snapshots.snapshots.get(),
        1,
        "re-selecting `Альбомы` issued a second request"
    );

    // And a tab that reads nothing asks for nothing, however often it is chosen.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    assert_eq!(snapshots.snapshots.get(), 1);
}

/// The grid builds one item per *row*, and the count it builds in a frame is
/// bounded by the viewport rather than by the size of the collection.
#[gpui::test]
pub(super) async fn the_albums_grid_windows_its_rows(cx: &mut TestAppContext) {
    let small: Vec<u64> = (1..=24).collect();
    let tab = albums_tab(cx, &small);
    let AlbumsTab {
        view,
        library,
        snapshots,
        cx,
        ..
    } = tab;

    let columns = cx.update(|window, _| crate::views::albums_columns_at(window));
    assert!(columns >= 1, "the grid derived no columns at all");

    let built = view.read_with(cx, |view, _| view.albums_built_rows());
    assert!(built > 0, "the grid built no rows at all");
    assert!(
        built <= small.len().div_ceil(columns),
        "the grid built more rows than the collection has"
    );

    // A collection far longer than the viewport, reloaded into the same window.
    let mut reload = |count: u64| {
        snapshots.answer_with(&[], &(1..=count).collect::<Vec<_>>());
        cx.update(|_, cx| library.update(cx, |library, cx| library.retry(cx)));
        cx.run_until_parked();
        library.read_with(cx, |library, _| {
            assert_eq!(
                library.albums().keys().len(),
                count as usize,
                "the reload did not land"
            );
        });

        view.read_with(cx, |view, _| view.albums_built_rows())
    };

    let long = reload(240);
    assert!(
        long < 240_usize.div_ceil(columns),
        "the grid built every one of its {} rows",
        240_usize.div_ceil(columns)
    );

    // And ten times that many albums builds the same number of rows: the bound
    // is the viewport's, not the collection's.
    assert_eq!(
        reload(2400),
        long,
        "ten times the albums changed how many rows a frame builds"
    );
}

/// Activating a card navigates and does nothing else. The card stands for an
/// album; the screen it opens is where playing one is decided.
#[gpui::test]
pub(super) async fn activating_an_album_card_opens_the_album_and_plays_nothing(
    cx: &mut TestAppContext,
) {
    let AlbumsTab {
        app, player, cx, ..
    } = albums_tab(cx, &[11, 22, 33]);

    let before = player.read_with(cx, |player, _| {
        (
            player
                .queue()
                .iter()
                .map(|track| track.id.clone())
                .collect::<Vec<_>>(),
            player.track().map(|track| track.id.clone()),
            player.play_state(),
        )
    });

    click_selector(cx, "album-card-22");

    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Context(ContextRef::Album { id: 22 }),
            "the card did not open its album"
        );
        assert_eq!(
            app.rail_route(),
            Route::Collection,
            "the rail stopped lighting `Коллекция`"
        );
    });

    let after = player.read_with(cx, |player, _| {
        (
            player
                .queue()
                .iter()
                .map(|track| track.id.clone())
                .collect::<Vec<_>>(),
            player.track().map(|track| track.id.clone()),
            player.play_state(),
        )
    });
    assert_eq!(before, after, "opening an album touched the player");
}

/// A card whose summary has not arrived still opens: the id is the whole of the
/// route, and it is known from the snapshot.
#[gpui::test]
pub(super) async fn an_unhydrated_album_card_still_opens(cx: &mut TestAppContext) {
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[11, 22]);
    // The ids land; the summaries are still in flight behind the clock.
    snapshots.delay.set(Some(Duration::from_secs(5)));

    let app_out = Rc::new(RefCell::new(None));
    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        let app_out = app_out.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            *app_out.borrow_mut() = Some(app.clone());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    click_selector(cx, CollectionTab::Albums.label());

    // The snapshot has landed; the album batch has not.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    snapshots.delay.set(Some(Duration::from_secs(600)));
    library.read_with(cx, |library, _| {
        assert_eq!(library.albums().keys().len(), 2, "the plan is not drawn");
    });

    click_selector(cx, "album-card-11");

    app_out
        .borrow()
        .as_ref()
        .expect("the navigator was built")
        .read_with(cx, |app, _| {
            assert_eq!(app.route(), Route::Context(ContextRef::Album { id: 11 }));
        });
}

/// The four states that are not the grid, and the placeholder that is no longer
/// one of them.
#[gpui::test]
pub(super) async fn the_albums_tab_has_four_states_and_no_placeholder(cx: &mut TestAppContext) {
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.run_until_parked();
    click_selector(cx, CollectionTab::Albums.label());

    // Anonymous: the invitation, and not one request of any kind.
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Albums, "the tab did not switch");
    });
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "an anonymous `Альбомы` fetched the collection"
    );
    assert!(
        cx.debug_bounds("collection-albums-anonymous").is_some(),
        "the anonymous body drew no sign-in invitation"
    );

    // Failure: `cloud-off`, a retry, and no claim that the collection is empty.
    snapshots.refuse_snapshot.set(true);
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    library.read_with(cx, |library, _| assert!(library.albums().has_failed()));
    assert!(
        cx.debug_bounds("collection-albums-failed").is_some(),
        "a failed load drew no failure state"
    );
    assert!(
        cx.debug_bounds("collection-albums-retry").is_some(),
        "a failed load offered no retry"
    );

    // The retry goes through the library's one command and reloads.
    snapshots.refuse_snapshot.set(false);
    snapshots.answer_with(&[], &[11, 22, 33]);
    click_selector(cx, "collection-albums-retry");
    library.read_with(cx, |library, _| {
        assert_eq!(
            library.albums().items().len(),
            3,
            "the retry did not reload"
        );
    });
    assert!(
        cx.debug_bounds("album-card-11").is_some(),
        "the reloaded grid drew no cards"
    );

    // A retry reloads, so the grid it renders is the new one and the offset the
    // failure was scrolled to means nothing.
    view.read_with(cx, |view: &Collection, _| {
        assert_eq!(
            view.albums_offset_for_test(),
            gpui::Point::default(),
            "the retry left the previous grid's scroll offset in place"
        );
    });

    // Empty: an account that likes no album at all. Loaded, complete and
    // holding nothing is not a failure and offers nothing to retry.
    snapshots.answer_with(&[], &[]);
    cx.update(|_, cx| library.update(cx, |library, cx| library.retry(cx)));
    cx.run_until_parked();
    library.read_with(cx, |library, _| {
        let albums = library.albums();

        assert!(
            albums.is_empty_collection(),
            "the empty state is not reached"
        );
        assert!(
            !albums.has_failed(),
            "an empty collection reads as a failure"
        );
    });

    // Signing out puts the invitation back on the same frame, with nothing of
    // the previous account left.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });
    cx.run_until_parked();
    library.read_with(cx, |library, _| {
        assert!(library.albums().keys().is_empty());
        assert!(!library.albums().is_loaded());
    });
}

/// The grid's offset survives hydration and moves only on the tab-selection
/// path, which a retry and a session change also take.
#[gpui::test]
pub(super) async fn the_albums_grid_scrolls_only_on_the_tab_selection_path(
    cx: &mut TestAppContext,
) {
    let AlbumsTab {
        view, library, cx, ..
        // Far more albums than the window can show, so there is something to
        // scroll: an offset past the end of a short grid is clamped away and
        // would leave this testing nothing.
    } = albums_tab(cx, &(1..=2400).collect::<Vec<_>>());

    // Negative, because that is the direction a scrolled-down list's offset
    // takes; a positive one is clamped away and would test nothing.
    let scrolled = gpui::point(gpui::px(0.), gpui::px(-400.));
    view.update(cx, |view: &mut Collection, _| {
        view.albums_scroll_to_for_test(scrolled);
    });

    // A plain re-render moves nothing — nor does a summary or a cover landing,
    // which reach the view along this same notify.
    cx.update(|_, cx| library.update(cx, |_, cx| cx.notify()));
    cx.run_until_parked();
    view.read_with(cx, |view: &Collection, _| {
        assert_eq!(
            view.albums_offset_for_test(),
            scrolled,
            "a re-render returned the grid to the top"
        );
    });

    // Leaving the tab and coming back does.
    click_selector(cx, CollectionTab::Artists.label());
    click_selector(cx, CollectionTab::Albums.label());
    view.read_with(cx, |view: &Collection, _| {
        assert_eq!(
            view.albums_offset_for_test(),
            gpui::Point::default(),
            "returning to `Альбомы` kept the previous offset"
        );
    });
}

/// The tab reports itself account-bound and a reader of the library — and its
/// copy never dresses one state as another.
#[gpui::test]
pub(super) async fn the_albums_tab_is_no_longer_provisional(_cx: &mut TestAppContext) {
    assert!(CollectionTab::Albums.requires_account());
    assert!(CollectionTab::Albums.reads_library());

    // `Раздел ещё не готов` is Collection's own copy, and the `Альбомы` body is
    // built in another file that does not draw it.
    let albums = crate::views::collection_albums_copy();
    assert!(
        !albums.iter().any(|line| line.contains("ещё не готов")),
        "the `Альбомы` body still draws the provisional placeholder"
    );
    assert!(
        !albums.iter().any(|line| line.contains("появятся позже")),
        "the `Альбомы` body still calls itself provisional"
    );

    // The failure never claims the collection is empty, and the empty state
    // never reads as a failure.
    let failure = albums
        .iter()
        .find(|line| line.contains("Не удалось"))
        .expect("the failure title is defined");
    assert!(!failure.contains("пока нет"), "{failure}");

    let empty = albums
        .iter()
        .find(|line| line.contains("пока нет"))
        .expect("the empty title is defined");
    assert!(!empty.contains("Не удалось"), "{empty}");
    assert_eq!(empty, &"В коллекции пока нет альбомов");
}

/// `Показать все` is a tab press by another name: same command, same scroll
/// reset, same destination.
#[gpui::test]
pub(super) async fn showing_all_artists_selects_the_artists_tab(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);
    likes.answer_with(&["1"]);
    snapshots.answer_with(&[11, 22], &[]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    view.update(cx, |view, _| {
        view.scroll_to_for_test(gpui::Point {
            x: gpui::px(0.),
            y: gpui::px(400.),
        });
    });
    click_selector(cx, "collection-artists-all");

    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Artists));
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.offset_for_test(),
            gpui::Point::default(),
            "`Показать все` selected the tab without returning to the top"
        );
    });
}

/// Selecting `Плейлисты` renders the grid rather than the provisional
/// placeholder, and asks for the library exactly once however many times the
/// tab is selected.
#[gpui::test]
pub(super) async fn the_playlists_tab_renders_a_grid_and_loads_once(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);
    likes.answer_with(&["1"]);
    snapshots.answer_with(&[], &[]);
    snapshots.own_playlists_are(&[1000, 1001]);

    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let after_arrival = snapshots.snapshots.get();
    assert_eq!(after_arrival, 1, "arriving on Collection loaded once");

    // Selecting the tab twice must not issue a second load: `ensure_loaded` is
    // idempotent, and `Loading` is what makes that true.
    for _ in 0..2 {
        cx.update(|_, cx| {
            vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx));
            vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Overview, cx));
        });
        cx.run_until_parked();
    }

    assert_eq!(
        snapshots.snapshots.get(),
        after_arrival,
        "selecting the tab issued a second load"
    );

    // The tab has a body, so it is not one of the provisional ones any more.
    assert!(CollectionTab::Playlists.requires_account());
    assert!(CollectionTab::Playlists.reads_library());

    library.read_with(cx, |library, _| {
        assert_eq!(
            library.own_playlists().items().len(),
            2,
            "the grid had nothing to draw"
        );
    });
}

/// The header search field the design draws is dropped by decision, so no trace
/// of it may survive in this view's copy.
#[gpui::test]
pub(super) async fn the_collection_header_carries_no_search_field(_cx: &mut TestAppContext) {
    let copy = crate::views::collection_copy();

    for line in copy {
        assert!(
            !line.contains("Поиск"),
            "a search string is still drawn on Collection: {line}"
        );
    }
    assert!(
        !copy.contains(&ui::FILTER_PLACEHOLDER),
        "the collection filter placeholder is still drawn here"
    );
}

// --- The Overview's preview -------------------------------------------------

/// A `CollectionVm` with the two globals it reads installed, signed in.
///
/// Signed in because the preview's whole job is metadata for ids an account
/// has: anonymous is a separate test, and it is about issuing nothing.
pub(super) fn preview_vm(
    cx: &mut TestAppContext,
    ids: &[&str],
) -> (Entity<CollectionVm>, Entity<LikesVm>, Rc<FakeLikes>) {
    let executor = cx.executor();

    let (vm, session, likes, backend) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let backend = install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeEntities::new())),
            session,
            LikesVm::global(cx),
            backend,
        )
    });

    backend.answer_with(ids);
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.update(|cx| likes.update(cx, |likes, cx| likes.ensure_loaded(cx)));
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    (vm, likes, backend)
}

pub(super) fn preview_titles(vm: &Entity<CollectionVm>, cx: &mut TestAppContext) -> Vec<String> {
    cx.update(|cx| vm.read(cx).preview(cx))
        .into_iter()
        .map(|track| track.id)
        .collect()
}

/// Six rows off the top of the list, in the order the service stated, and
/// exactly one metadata request for them.
#[gpui::test]
pub(super) async fn the_preview_is_the_first_six_liked_ids_in_service_order(
    cx: &mut TestAppContext,
) {
    let ids: Vec<String> = (0..128).map(|n| n.to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (vm, _likes, backend) = preview_vm(cx, &refs);

    assert_eq!(
        backend.fetches.get(),
        1,
        "opening Collection fetched the liked ids a second time"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.requested_ids(),
            ["0", "1", "2", "3", "4", "5"].map(str::to_string).to_vec(),
            "the preview asked about something other than the first six ids"
        );
        assert!(vm.has_task(), "no metadata request was issued");
    });

    // The answer lands.
    let rows: Vec<TrackSummary> = (0..6)
        .map(|n| track_with_id(&n.to_string(), Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));

    assert_eq!(preview_titles(&vm, cx), ["0", "1", "2", "3", "4", "5"]);
}

/// Four liked tracks are four rows and nothing else: no placeholder stands in
/// for the fifth and sixth.
#[gpui::test]
pub(super) async fn a_short_liked_set_previews_only_what_there_is(cx: &mut TestAppContext) {
    let (vm, _likes, _backend) = preview_vm(cx, &["a", "b", "c", "d"]);

    let rows: Vec<TrackSummary> = ["a", "b", "c", "d"]
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));

    assert_eq!(preview_titles(&vm, cx), ["a", "b", "c", "d"]);
}

/// An unlike anywhere in the app takes its row out and promotes the seventh id,
/// with no removal bookkeeping of any kind — the preview is a derive, so this is
/// simply what the next one answers.
#[gpui::test]
pub(super) async fn unliking_a_drawn_track_promotes_the_seventh(cx: &mut TestAppContext) {
    let ids = ["1", "2", "3", "4", "5", "6", "7"];
    let (vm, likes, _backend) = preview_vm(cx, &ids);

    let rows: Vec<TrackSummary> = ids[..6]
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));
    assert_eq!(preview_titles(&vm, cx), ["1", "2", "3", "4", "5", "6"]);

    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("3", cx)));

    // The unliked row is gone on the same frame, and nothing else moved: the
    // seventh id is now sixth but its metadata has not arrived, so the preview
    // is five rows rather than a placeholder.
    assert_eq!(preview_titles(&vm, cx), ["1", "2", "4", "5", "6"]);

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.hydrate_for_test(vec![track_with_id("7", Duration::from_secs(204))], cx)
        });
    });

    assert_eq!(preview_titles(&vm, cx), ["1", "2", "4", "5", "6", "7"]);
}

/// A refused unlike puts the id back, and the row is drawn again from the cache:
/// no second request, because the metadata never left.
#[gpui::test]
pub(super) async fn a_refused_unlike_redraws_the_row_without_asking_again(cx: &mut TestAppContext) {
    let ids = ["1", "2", "3"];
    let (vm, likes, backend) = preview_vm(cx, &ids);

    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));

    let requested = vm.read_with(cx, |vm, _| vm.requested_ids());

    backend.refuse.set(true);
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    assert_eq!(preview_titles(&vm, cx), ["1", "3"]);

    cx.run_until_parked();

    assert_eq!(
        preview_titles(&vm, cx),
        ["1", "2", "3"],
        "a refused unlike did not put the row back"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.requested_ids(),
            requested,
            "the restored row was asked about a second time"
        );
    });
}

/// A second open of an already-hydrated preview asks for nothing.
#[gpui::test]
pub(super) async fn a_second_load_on_a_hydrated_preview_issues_nothing(cx: &mut TestAppContext) {
    let ids = ["1", "2", "3"];
    let (vm, _likes, backend) = preview_vm(cx, &ids);

    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.hydrate_for_test(rows, cx);
            // The task the first load left behind, dropped so its presence
            // afterwards can only be a second one.
            vm.clear_task_for_test();
        });
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    assert_eq!(backend.fetches.get(), 1, "a second open refetched the ids");
    vm.read_with(cx, |vm, _| {
        assert!(
            !vm.has_task(),
            "a second open on a hydrated preview issued a metadata request"
        );
    });
    assert_eq!(preview_titles(&vm, cx), ["1", "2", "3"]);
}

/// An anonymous open issues nothing at all and marks nothing as asked about, so
/// signing in afterwards still asks.
#[gpui::test]
pub(super) async fn an_anonymous_preview_issues_no_request(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (vm, backend) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let backend = install_likes(executor, cx);

        (cx.new(|_| CollectionVm::new(FakeEntities::new())), backend)
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();

    assert_eq!(backend.fetches.get(), 0, "an anonymous open fetched ids");
    vm.read_with(cx, |vm, _| {
        assert!(vm.requested_ids().is_empty());
        assert!(!vm.has_task());
        assert!(
            vm.is_watching_likes(),
            "an anonymous open left nothing waiting for a sign-in"
        );
    });
}

/// The windowed list builds a viewport's worth of rows, not a library's worth —
/// and the number does not move when the library grows.
///
/// This is the whole point of the change, and it is the one property that
/// nothing else can see: a list that built all 1369 rows would look identical,
/// render identically and pass every other test, and differ only in costing
/// 830 ms a frame instead of 13. The bound is asserted on the count the builder
/// closure was asked for, because that count *is* the per-frame element budget.
#[gpui::test]
pub(super) async fn the_track_list_lays_out_only_a_window(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    // `Треки` is account-bound, so the windowed branch is only reachable signed
    // in — anonymous renders the invitation on the scrolling column instead.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = (0..1369).map(|n| n.to_string()).collect();
    let rows: Vec<ymapi::TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    let windowed = collection.read_with(cx, |view, _| view.built_rows());

    assert!(
        windowed > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );
    assert!(
        windowed < 60,
        "the list built {windowed} rows for a viewport that can show about a \
         dozen — the window bound is gone"
    );

    // Growing the library must not grow the frame. This is the assertion that
    // fails if someone reverts to a plain `v_flex` of every row: the count would
    // track the library instead of the viewport.
    let more_ids: Vec<String> = (0..5000).map(|n| n.to_string()).collect();
    let more_rows: Vec<ymapi::TrackSummary> = more_ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(more_ids, more_rows, cx));
    });
    cx.run_until_parked();

    let grown = collection.read_with(cx, |view, _| view.built_rows());

    assert_eq!(
        windowed, grown,
        "the library grew from 1369 to 5000 rows and the per-frame row count \
         went from {windowed} to {grown} — the cost is still a function of the \
         data rather than of the viewport"
    );
}

/// Typing narrows the list, and clearing puts it back.
///
/// Driven through the field's own buffer rather than through the command, so
/// what is asserted is the wiring the user meets: buffer → `InputEvent::Change`
/// → the view's subscription → `filter_changed` → the memo the rows are drawn
/// from. Calling the command directly would pass with the subscription deleted.
#[gpui::test]
pub(super) async fn typing_in_the_filter_narrows_the_collection(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = ["1", "2", "3"].iter().map(ToString::to_string).collect();
    let rows = vec![
        TrackSummary {
            id: "1".to_string(),
            title: "Хмурый".to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre: None,
        },
        TrackSummary {
            id: "2".to_string(),
            title: "Кассета".to_string(),
            artists: "Скриптонит".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre: None,
        },
        TrackSummary {
            id: "3".to_string(),
            // Matched through the artist, not the title, so the test covers the
            // second half of the predicate.
            title: "Пыль".to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre: None,
        },
    ];

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Scrolled away from the top, so the reset the filter owes can be observed.
    cx.update(|_, cx| {
        collection.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-400.)));
        });
    });

    cx.update(|window, cx| {
        collection.update(cx, |view, cx| {
            // Capitals and the wrong `е`/`ё` are both what a real query looks
            // like; neither may cost the user their match.
            view.type_filter_for_test("ЛАУД", window, cx);
        });
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(vm.is_filtered());
        assert_eq!(
            vm.visible_rows()
                .iter()
                .map(|row| row.id.clone())
                .collect::<Vec<_>>(),
            vec!["1".to_string(), "3".to_string()],
            "the filter did not reach the rows the page draws"
        );
        assert_eq!(
            vm.visible_ids().as_ref(),
            ["1".to_string(), "3".to_string()],
            "the play-all queue would still play the track the filter excluded"
        );
        assert_eq!(
            vm.library().rows().len(),
            3,
            "filtering removed rows from the library instead of from the view"
        );
    });

    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "a shorter list was drawn at the old offset"
    );

    // Emptying the field — by deleting the text or by Escape, which travels the
    // same path — restores the whole list.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("", window, cx));
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(!vm.is_filtered());
        assert_eq!(vm.visible_rows().len(), 3);
        assert!(
            Rc::ptr_eq(&vm.visible_rows(), &vm.visible_rows()),
            "the unfiltered rows are rebuilt per read"
        );
    });
}

/// A filter matching nothing is a state of its own, and the field survives it.
///
/// The failure this guards is rendering the empty-collection copy: it would tell
/// someone with 128 liked tracks that their collection is empty because they
/// typed four characters.
#[gpui::test]
pub(super) async fn a_filter_matching_nothing_is_not_an_empty_collection(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2", "3"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    cx.update(|window, cx| {
        collection.update(cx, |view, cx| {
            view.type_filter_for_test("нет такого трека", window, cx);
        });
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(
            vm.visible_rows().is_empty(),
            "a row matched a query it cannot"
        );
        assert!(
            vm.library().has_playable_rows(),
            "the library was emptied by a query"
        );
        assert!(
            !vm.library().is_empty_collection(),
            "the collection reports itself empty because of a filter"
        );
        assert!(
            !vm.library().has_failed(),
            "a filter was recorded as a failure"
        );
        assert_eq!(
            vm.filter(),
            "нет такого трека",
            "the field and the state disagree about what is in force"
        );
    });
}

/// A metadata batch landing under an active filter grows the match set and does
/// not move the list.
///
/// The ids arrive before the rows do, so a filter typed mid-hydration can only
/// see what has arrived — and the list must not jump under the reader as the
/// rest lands.
#[gpui::test]
pub(super) async fn a_batch_arriving_under_a_filter_grows_the_match_set(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Long enough that the list scrolls at all: an offset on a list shorter
    // than its viewport is clamped back to zero by the list itself, which would
    // make the assertion below pass for the wrong reason.
    let ids: Vec<String> = (0..80).map(|n| n.to_string()).collect();
    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    let (arrived, pending) = rows.split_at(40);

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| {
            vm.load_for_test(ids.clone(), arrived.to_vec(), cx)
        });
    });
    cx.run_until_parked();

    // `track_with_id` titles every row `Трек {id}`, so this matches every row
    // that has arrived and none of the ids that have not.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_rows().len(),
            40,
            "an id with no metadata was matched against a title it does not have"
        );
    });

    // The reader has scrolled; the batch that lands must not move them.
    cx.update(|_, cx| {
        collection.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-120.)));
        });
    });
    cx.run_until_parked();
    let before = collection.read_with(cx, |view, _| view.list_offset_for_test());
    assert_ne!(
        before,
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, [arrived, pending].concat(), cx)
        });
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_rows().len(),
            80,
            "the batch that landed did not re-derive the match set"
        );
        assert!(vm.is_filtered(), "the batch cleared the filter");
    });

    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        before,
        "a hydration batch moved the list under the reader"
    );
}

/// The window bound survives a filter: the builder is still asked for a
/// viewport's worth, not a match set's worth.
#[gpui::test]
pub(super) async fn a_filtered_list_is_still_windowed(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = (0..1369).map(|n| n.to_string()).collect();
    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Matches every row, so the filtered list is as long as the library and the
    // bound is being measured rather than being satisfied by a short match set.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_rows().len(),
            1369,
            "the fixture matched too few rows"
        );
    });

    let windowed = collection.read_with(cx, |view, _| view.built_rows());
    assert!(
        windowed > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );
    assert!(
        windowed < 60,
        "a filtered list built {windowed} rows for a viewport that shows about a \
         dozen — filtering escaped the window"
    );
}

/// Recording a playback limit is a session notify, but not a session *change*:
/// the library must not reload — and must not jump to the top — because a
/// track was activated. It did, and every click on a track refetched the whole
/// list while the stream was starting.
#[gpui::test]
pub(super) async fn activating_a_track_does_not_reload_the_library(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2", "3", "4", "5"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    let loaded = liked_vm.read_with(cx, |vm, _| vm.visible_rows().len());
    assert_eq!(loaded, 5);

    // What `PlayerVm::apply` does once the activation answers.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.record_playback_limit(PlaybackLimit::Full, cx)
        })
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        // A reload goes through `load_tracks`, whose first act is `Loading`.
        assert!(
            matches!(vm.library(), LibraryState::Loaded { .. }),
            "recording a playback limit reloaded the library: {:?}",
            vm.library()
        );
        assert_eq!(vm.visible_rows().len(), loaded);
    });
    // The view stays where it was; `collection` is held so the observer lives.
    drop(collection);
}

/// A session change reloads the list, so the offset must return to the top.
///
/// `collection-library` requires this — "Reloading the list returns to the top",
/// after a retry, a sign-in or a sign-out. It used to be automatic: the offset
/// lived in element state, and GPUI dropped that along with the shrinking list.
/// Moving to a windowed list moved the offset onto a handle the **view** owns,
/// which survives the list going away — so signing out and back in would have
/// landed the user mid-library on a freshly loaded list. Pinned because the
/// mechanism that used to guarantee it is gone.
#[gpui::test]
pub(super) async fn reloading_the_library_returns_the_list_to_the_top(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2", "3", "4", "5"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Scroll away from the top, the way a user reading their library would.
    cx.update(|_, cx| {
        collection.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-400.)));
        });
    });

    assert_ne!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    // Signing out clears the library; signing back in loads a different one.
    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "the list kept its old offset across a session change, so a reload can \
         land the user mid-library on a list they have never seen"
    );
}

/// Unliking a row does not move the list, however deep the user has scrolled.
///
/// `collection-library` requires it, and this change moved the trigger: the row
/// no longer goes because Collection removed it, but because `LikesVm` said so
/// and an event arrived. A reset added anywhere on that new path would throw a
/// reader of a long library back to the top for pressing one heart.
#[gpui::test]
pub(super) async fn unliking_a_row_does_not_move_the_list(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let likes = cx.update(|cx| LikesVm::global(cx));

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    // Signed in against an empty account, so the view's reload issues no
    // metadata request; the rows and the ids are then put in by hand.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Long enough that there is genuinely something to scroll: a library that
    // fits the viewport has no offset to keep, and the test would pass on a
    // clamp rather than on the behaviour.
    let ids: Vec<String> = (0..200).map(|n| n.to_string()).collect();
    let rows: Vec<ymapi::TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows, cx));
        likes.update(cx, |likes, cx| likes.load_for_test(ids, cx));
    });
    cx.run_until_parked();

    // Scroll away from the top, the way a user reading their library would.
    let offset = gpui::point(gpui::px(0.), gpui::px(-400.));
    cx.update(|_, cx| {
        collection.update(cx, |view, _| view.scroll_to_for_test(offset));
    });

    assert_ne!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    // The heart, through the command the row's `on_trailing_click` calls.
    cx.update(|_, cx| likes.update(cx, |likes, cx| likes.toggle("3", cx)));
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(vm.library().count(), Some(199), "the count did not drop");
        assert!(
            !vm.library().ids().iter().any(|id| id == "3"),
            "the unliked row did not leave the list"
        );
    });
    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        offset,
        "unliking a row moved the list out from under the reader"
    );
}

// --- Collection ------------------------------------------------------------

/// One command applied to a `LikedVm`, for the table-driven repaint test.
pub(super) type LikedCommand = Box<dyn Fn(&mut Entity<LikedVm>, &mut VisualTestContext)>;

/// What a card's controls get back from the service.
///
/// Every state an entity command has — pending, superseded, done, refused — is a
/// consequence of *when* a response arrives and *what* it said, and none of them
/// is reachable against a live service inside `cargo test`. Same shape as
/// [`FakeLikes`] and [`FakeBackend`].
///
/// It lists nothing: `LibraryVm`'s `collection/sync` snapshot is the app's one
/// answer to what the account has, and [`FakeLibrary`] is the fake for that.
pub(super) struct FakeEntities {
    /// What a card's play control gets back, keyed by the entity asked for.
    /// An entity with nothing staged answers a failure.
    pub(super) details: RefCell<HashMap<ContextRef, ymapi::ContextDetail>>,
    /// Every entity a play control asked about, in order, so "the superseded
    /// response did not reach the player" is checkable.
    detail_requests: RefCell<Vec<ContextRef>>,
    /// Held so a test can keep a response in flight and click a second card
    /// while the first is still outstanding. `None` answers immediately, which
    /// is what every test that is not about the in-flight state wants.
    delay: Cell<Option<Duration>>,
    executor: RefCell<Option<BackgroundExecutor>>,
    /// Every entity a like control or menu item asked about, and the state it
    /// asked for, so «Убрать из любимых» can be checked for having asked the
    /// right thing about the right entity rather than merely for not crashing.
    pub(super) like_calls: RefCell<Vec<(ContextRef, bool)>>,
    /// What the mutation answers. A failure here is how the notice path is
    /// reached without a network.
    pub(super) like_answer: RefCell<Result<(), String>>,
}

impl FakeEntities {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(Self {
            details: RefCell::new(HashMap::new()),
            detail_requests: RefCell::new(Vec::new()),
            delay: Cell::new(None),
            executor: RefCell::new(None),
            like_calls: RefCell::new(Vec::new()),
            like_answer: RefCell::new(Ok(())),
        })
    }

    /// Hold every detail response for `delay`, so a test can click a second card
    /// while the first is still outstanding.
    pub(super) fn holding(self: &Rc<Self>, executor: BackgroundExecutor, delay: Duration) {
        *self.executor.borrow_mut() = Some(executor);
        self.delay.set(Some(delay));
    }
}

impl EntityBackend for FakeEntities {
    fn context_detail(
        &self,
        _token: Option<AccessToken>,
        context: ContextRef,
    ) -> Pin<Box<dyn Future<Output = Result<ymapi::ContextDetail, ApiError>>>> {
        self.detail_requests.borrow_mut().push(context);

        let answer = self.details.borrow().get(&context).cloned();
        let held = self.delay.get().zip(self.executor.borrow().clone());

        Box::pin(async move {
            if let Some((delay, executor)) = held {
                executor.timer(delay).await;
            }

            // An entity nothing was staged for is a failed fetch, which is the
            // state a test wants when it is asking what a failure does.
            answer.ok_or_else(|| ApiError::Service("no detail staged".to_string()))
        })
    }

    fn set_entity_liked(
        &self,
        _token: AccessToken,
        context: ContextRef,
        liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        self.like_calls.borrow_mut().push((context, liked));
        let answer = self.like_answer.borrow().clone();

        Box::pin(async move { answer.map_err(ApiError::Service) })
    }
}

/// A Collection whose cards are wired to a fake service.
///
/// Separate from [`collection_vm`] because those tests want the entity commands
/// to be uninteresting, while these are about them and want to say exactly what
/// the service answers.
pub(super) fn collection_cards(
    cx: &mut TestAppContext,
    entities: Rc<FakeEntities>,
) -> (Entity<CollectionVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        PreferencesVm::set_global(
            cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())),
            cx,
        );
        install_likes(executor, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let vm = cx.new(|_| CollectionVm::new(entities));

        (vm, session, player)
    })
}

pub(super) const ALBUM: ContextRef = ContextRef::Album { id: 9_018_708 };
pub(super) const OTHER_ALBUM: ContextRef = ContextRef::Album { id: 12_747_464 };

pub(super) fn detail_of(context: ContextRef, ids: &[&str]) -> ymapi::ContextDetail {
    ymapi::ContextDetail {
        context,
        kind: ymapi::ContextKind::Album,
        title: "Пыль".to_string(),
        subtitle: None,
        description: None,
        cover_uri: None,
        track_count: Some(ids.len() as u64),
        total: None,
        likes: None,
        year: None,
        tracks: ids
            .iter()
            .map(|id| track_with_id(id, Duration::from_secs(180)))
            .collect(),
    }
}
