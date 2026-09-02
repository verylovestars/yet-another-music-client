use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext as _, BackgroundExecutor, Context, Entity, IntoElement, ParentElement as _, Render,
    TestAppContext, Window, div,
};
use std::time::Duration;
use ymapi::{AccessToken, ContextRef, PlaybackLimit};

use crate::model::{
    CollectionTab, LibraryState, PlayState, PreferencesStore, SearchHistoryEntry,
    SearchHistoryStore, track_count,
};
use crate::viewmodel::{
    AppVm, CollectionVm, LibraryVm, LikedVm, LikesVm, PlayerVm, PreferencesVm, SessionVm,
    UNLIKE_FAILED,
};
use crate::views::{Collection, Liked, Search};

use super::support::{
    FakeBackend, FakeGenres, account, click_selector, fixture_cover_uri, probe_window,
    silent_engine, wired_player,
};

// --- The cards -----------------------------------------------------------
//
use super::collection::{ALBUM, LikedCommand, OTHER_ALBUM};
use super::collection::{
    AlbumsTab, FakeEntities, albums_tab, collection_cards, collection_globals, detail_of,
};
use super::library::FakeLibrary;
use super::likes::{FakeLikes, liked_order, likes_for_search};
use super::player::summary;
use super::search::{found, recording_backend};

// What a card can *do*. The card tabs' four load states are `LibraryVm`'s, and
// pinned with the `collection/sync` snapshot that answers them; what follows is
// the play control, the heart and the «⋯».

#[gpui::test]
pub(super) async fn playing_from_a_card_queues_the_whole_entity(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3"]));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| {
        vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx));
    });

    // The pending form is on the card in the frame the click happened in,
    // before the response.
    vm.read_with(cx, |vm, _| assert_eq!(vm.playing(), Some(ALBUM)));

    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.playing(),
            None,
            "the card stayed pending after the answer"
        );
        assert!(
            vm.notice().is_none(),
            "a successful play reported a failure"
        );
    });
    player.read_with(cx, |player, _| {
        // Counted through what is *after* the current track, because the queue
        // handle hydrates from metadata this fake does not supply: three tracks
        // starting at the first leaves two behind it.
        assert_eq!(
            player.upcoming_count(),
            2,
            "the queue is not the whole entity, in order, from the first track"
        );
    });
}

/// The tab the whole feature is for, rendered in a window.
///
/// Every other card test drives the ViewModel or hosts a bare `ShelfCard`, and
/// none of them opened a window on Collection's own card branch — which is how a
/// `cx.entity().read(cx)` inside `render` shipped: the view is borrowed for the
/// whole of its own update, so reading it from `render` aborts the process with
/// "cannot read Collection while it is already being updated". A ViewModel test
/// cannot see that, and neither can a bare card.
#[gpui::test]
pub(super) async fn the_albums_tab_renders_its_grid_and_opens_a_cards_menu(
    cx: &mut TestAppContext,
) {
    let AlbumsTab { cx, .. } = albums_tab(cx, &[11, 22]);

    let card = cx
        .debug_bounds("album-card-11")
        .expect("the Альбомы tab drew no card");
    assert!(card.size.width > gpui::px(0.), "the card has no width");
    assert!(
        cx.debug_bounds("album-card-22").is_some(),
        "the grid drew one card and not the other"
    );

    // The cluster, and then the menu it opens — the whole path the panic was on.
    assert!(cx.debug_bounds("album-11-play").is_some());
    assert!(cx.debug_bounds("album-11-more").is_some());
    assert!(cx.debug_bounds("album-11-like").is_some());

    click_selector(cx, "album-11-more");

    assert!(
        cx.debug_bounds("album-11-popup").is_some(),
        "the card's «⋯» opened nothing"
    );
    assert!(
        cx.debug_bounds("album-11-menu-share").is_some(),
        "the card's menu drew no actions"
    );
}

/// The item a surface wired is the item that runs, driven through the real
/// popup — the half `views::entity_menu`'s own tests cannot reach, because an
/// item's action is only reachable through a click.
#[gpui::test]
pub(super) async fn a_card_menu_item_runs_the_action_it_was_given(cx: &mut TestAppContext) {
    let AlbumsTab {
        view,
        player,
        entities,
        cx,
        ..
    } = albums_tab(cx, &[11]);
    let album = ContextRef::Album { id: 11 };
    entities
        .details
        .borrow_mut()
        .insert(album, detail_of(album, &["1", "2", "3"]));

    click_selector(cx, "album-11-more");
    click_selector(cx, "album-11-menu-shuffle");
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let mut queued = player.queue_ids_for_test();
        queued.sort();

        assert_eq!(
            queued,
            ["1", "2", "3"],
            "«Перемешать» did not reach the player through the popup"
        );
    });

    // And choosing an action ends the menu, rather than leaving the popup over
    // the surface the action just changed.
    //
    // On the state, not on the painted popup: the last frame drawn during the
    // click still holds it, exactly as `the_heros_menu_opens_under_its_control`
    // records for its own re-press.
    view.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_none(),
            "the popup outlived the action chosen from it"
        );
    });
}

/// A menu does not survive the tab it was opened on.
///
/// Nothing in `select_tab` closes it and nothing needs to: the press on the tab
/// lands outside the popup, so the popup's own dismissal fires first and gives
/// focus back. Written down because that is not obvious from either side —
/// verified by deletion, in the sense that removing the dismissal wiring is what
/// this fails on, not removing anything in `select_tab`.
#[gpui::test]
pub(super) async fn switching_tabs_closes_an_open_card_menu(cx: &mut TestAppContext) {
    let AlbumsTab { view, cx, .. } = albums_tab(cx, &[11]);

    click_selector(cx, "album-11-more");
    view.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_some(),
            "the «⋯» opened nothing, so this test proves nothing"
        );
    });

    // Through the header, because it is the view's own command that has to do
    // the closing — not the ViewModel's.
    click_selector(cx, CollectionTab::Overview.label());

    view.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_none(),
            "a card's menu survived the tab it was opened on"
        );
    });
}

/// The `Плейлисты` tab merges the account's own playlists with the ones it
/// saved, and only the saved ones are *liked*. An own playlist draws no heart
/// and offers no «Убрать из любимых»: the likes endpoint would answer `Ok` and
/// change nothing, leaving a control that visibly did nothing.
#[gpui::test]
pub(super) async fn an_own_playlist_offers_no_library_action(cx: &mut TestAppContext) {
    // The own list's uid is what `model::account_uid` reads the account off, and
    // a saved playlist is by definition somebody else's, so the two carry
    // different owners.
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);
    snapshots.own_playlists_are(&[1003]);
    snapshots.liked_playlists_are(&[(139_954_184, 1632)]);

    let (_, cx) = cx.add_window_view({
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
        });
    });
    cx.run_until_parked();
    click_selector(cx, CollectionTab::Playlists.label());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("playlist-7-1003").is_some(),
        "the own playlist drew no card at all"
    );
    assert!(
        cx.debug_bounds("playlist-7-1003-like").is_none(),
        "an own playlist drew a heart it cannot act on"
    );
    // Not vacuous: the saved playlist beside it draws one.
    assert!(
        cx.debug_bounds("playlist-139954184-1632-like").is_some(),
        "a saved playlist lost its heart"
    );

    click_selector(cx, "playlist-7-1003-more");
    assert!(
        cx.debug_bounds("playlist-7-1003-menu-unlike").is_none(),
        "an own playlist offered «Убрать из любимых»"
    );
    assert!(
        cx.debug_bounds("playlist-7-1003-menu-share").is_some(),
        "an own playlist lost the actions it does have"
    );
}

#[gpui::test]
pub(super) async fn queueing_an_entity_next_keeps_the_current_track_and_the_entitys_order(
    cx: &mut TestAppContext,
) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3"]));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    // Something is already playing, so "next" has a current entry to be next
    // after.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(Rc::from(["a".to_string(), "b".to_string()]), 0, cx)
        });
    });
    cx.run_until_parked();

    cx.update(|cx| {
        vm.update(cx, |vm, cx| vm.play_next_entity(ALBUM, &player, cx));
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue_ids_for_test(),
            ["a", "1", "2", "3", "b"],
            "the entity was not queued after the current track in its own order"
        );
    });
}

/// «Перемешать» starts the entity immediately, and starts all of it: the
/// permutation is pinned in `model::shuffle`, so what this asserts is that the
/// whole entity reached the player and nothing was dropped on the way.
#[gpui::test]
pub(super) async fn shuffling_an_entity_hands_the_player_every_track(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3", "4"]));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| {
        vm.update(cx, |vm, cx| vm.shuffle_entity(ALBUM, &player, cx));
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let mut queued = player.queue_ids_for_test();
        queued.sort();

        assert_eq!(queued, ["1", "2", "3", "4"], "the shuffle lost a track");
    });
}

/// «Убрать из любимых» asks the service, and the grid reloads rather than
/// removing the card locally: there is no undo path here, and a grid that
/// dropped a card the service kept would misreport somebody's library until the
/// next visit.
#[gpui::test]
pub(super) async fn unliking_an_entity_asks_the_service_and_reloads_the_collection(
    cx: &mut TestAppContext,
) {
    let (vm, library, _player, session, _likes, snapshots, entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[9_018_708, 7]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        library.update(cx, |library, cx| library.ensure_loaded(cx));
    });
    cx.run_until_parked();
    let loads = snapshots.snapshots.get();

    // The service agrees, and answers the *next* snapshot without the album —
    // which is what the reload has to pick up.
    snapshots.answer_with(&[], &[7]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.unlike_entity(ALBUM, cx)));
    cx.run_until_parked();

    assert_eq!(
        entities.like_calls.borrow().as_slice(),
        [(ALBUM, false)],
        "the unlike did not reach the service, or asked for the wrong state"
    );
    assert_eq!(
        snapshots.snapshots.get(),
        loads + 1,
        "the collection was not reloaded after the unlike"
    );
    library.read_with(cx, |library, _| {
        assert_eq!(
            library.albums().keys().to_vec(),
            [ContextRef::Album { id: 7 }],
            "the card did not leave"
        );
    });
    vm.read_with(cx, |vm, _| {
        assert!(
            vm.notice().is_none(),
            "a successful unlike reported a failure"
        );
    });
}

/// A refused unlike leaves the grid exactly as it was and says so. The card
/// staying is the point: the entity is still in the library.
#[gpui::test]
pub(super) async fn a_refused_unlike_keeps_the_card_and_reports_it(cx: &mut TestAppContext) {
    let (vm, library, _player, session, _likes, snapshots, entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[9_018_708]);
    *entities.like_answer.borrow_mut() = Err("500".to_string());

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        library.update(cx, |library, cx| library.ensure_loaded(cx));
    });
    cx.run_until_parked();
    let loads = snapshots.snapshots.get();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.unlike_entity(ALBUM, cx)));
    cx.run_until_parked();

    assert_eq!(
        snapshots.snapshots.get(),
        loads,
        "a refused unlike reloaded the collection anyway"
    );
    library.read_with(cx, |library, _| {
        assert_eq!(
            library.albums().keys().len(),
            1,
            "the card left on a failure"
        );
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.notice(), Some(crate::viewmodel::ENTITY_UNLIKE_FAILED));
    });
}

/// «Поделиться» puts the entity's own address on the clipboard and says so.
/// The address is the service's, not an invention: it is the one the web client
/// uses, built from the identity the card already carries.
#[gpui::test]
pub(super) async fn sharing_an_entity_copies_its_address_and_says_so(cx: &mut TestAppContext) {
    let (vm, session, _player) = collection_cards(cx, FakeEntities::new());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.share_entity(ALBUM, cx)));

    cx.update(|cx| {
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("nothing was put on the clipboard");

        assert_eq!(copied, "https://music.yandex.ru/album/9018708");
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.notice(), Some(crate::viewmodel::LINK_COPIED));
    });
}

/// A failed play says so, leaves the player alone, and leaves the card usable.
#[gpui::test]
pub(super) async fn a_failed_card_play_is_reported_and_touches_nothing(cx: &mut TestAppContext) {
    // Nothing staged for this entity, so the fetch fails.
    let library = FakeEntities::new();
    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let before = player.read_with(cx, |player, _| player.upcoming_count());

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.playing(),
            None,
            "the card is stuck pending after a failure"
        );
        assert_eq!(
            vm.notice(),
            Some(crate::viewmodel::PLAY_FAILED),
            "a failed play said nothing"
        );
    });
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            before,
            "a failed play changed the player's queue"
        );
    });
}

/// A second play supersedes the first: at most one fetch is outstanding, and the
/// queue that plays is the one the user chose second.
#[gpui::test]
pub(super) async fn a_second_play_supersedes_the_first(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["a1", "a2", "a3", "a4"]));
    library
        .details
        .borrow_mut()
        .insert(OTHER_ALBUM, detail_of(OTHER_ALBUM, &["b1", "b2"]));
    library.holding(cx.executor(), Duration::from_millis(50));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx)));
    // Before the first answers.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(OTHER_ALBUM, &player, cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.playing(),
            Some(OTHER_ALBUM),
            "the first card is still the pending one"
        );
    });

    // Both responses are held behind a timer, so the clock has to move before
    // either lands — which is exactly what makes "the second was clicked while
    // the first was outstanding" a real ordering rather than a hopeful one.
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        // The second entity is two tracks and the first is four, so "one
        // upcoming" is the second and only the second.
        assert_eq!(
            player.upcoming_count(),
            1,
            "the superseded response reached the player"
        );
    });
    vm.read_with(cx, |vm, _| assert_eq!(vm.playing(), None));
}

/// Signing out while a play is in flight drops it, so the previous account's
/// queue cannot land in a signed-out app.
#[gpui::test]
pub(super) async fn a_play_in_flight_does_not_survive_a_sign_out(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2"]));
    library.holding(cx.executor(), Duration::from_millis(50));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let before = player.read_with(cx, |player, _| player.upcoming_count());

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| assert_eq!(vm.playing(), None));
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            before,
            "a play from the previous account landed after the sign-out"
        );
    });
}

pub(super) fn collection_vm(
    cx: &mut TestAppContext,
) -> (Entity<LikedVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    let (vm, session, player, _likes, _backend) = collection_vm_with_likes(cx);

    (vm, session, player)
}

/// Everything a Collection test needs: the route's ViewModel, the session it is
/// gated on, a player for activations, the liked set it now loads through and
/// the fake behind that — which is what makes the request count observable.
pub(super) type CollectionFixture = (
    Entity<LikedVm>,
    Entity<SessionVm>,
    Entity<PlayerVm>,
    Entity<LikesVm>,
    Rc<FakeLikes>,
);

/// The same fixture, plus the liked set Collection now loads through and the
/// fake behind it.
pub(super) fn collection_vm_with_likes(cx: &mut TestAppContext) -> CollectionFixture {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // The activation path reads the quality preference, so a player that can
        // activate needs this global installed — the same two globals `main`
        // installs before the first activation.
        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection no longer fetches the liked ids itself, so this global is
        // as mandatory here as the session is: `load_tracks` asks it for them.
        let backend = install_likes(executor.clone(), cx);

        // Every tab reads the collection now, so `select_tab` always reaches
        // this global — a fixture without it panics on the first tab press
        // rather than on a particular one.
        let library = cx.new(|_| LibraryVm::new(FakeLibrary::new(executor.clone())));
        LibraryVm::set_global(library, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            session,
            player,
            LikesVm::global(cx),
            backend,
        )
    })
}

/// Install the app-wide liked set on a fake backend, with its session watch
/// armed the way `main` arms it.
///
/// Every surface that draws a heart reads this global, and Collection's load
/// goes through it, so a test that renders any of them must install it or panic
/// on a global that was never set.
pub(super) fn install_likes(executor: BackgroundExecutor, cx: &mut gpui::App) -> Rc<FakeLikes> {
    let backend = FakeLikes::new(executor);

    let likes = cx.new(|_| LikesVm::new(backend.clone()));
    LikesVm::set_global(likes.clone(), cx);
    likes.update(cx, |likes, cx| likes.watch_session(cx));

    backend
}

pub(super) fn liked(ids: &[&str]) -> (Vec<String>, Vec<ymapi::TrackSummary>) {
    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    // Collection is the only multi-row surface these tests actually render, so
    // it is the only place where both arms of the row builder's
    // `cover_uri.as_deref().and_then(..)` can be laid out in the same frame.
    // Every row but the last therefore carries artwork and the last carries
    // none — a track the service holds no cover for is a real condition, and a
    // fixture where every row looks alike would leave the placeholder arm
    // unexercised by anything that draws.
    let last = ids.len().saturating_sub(1);
    let rows = ids
        .iter()
        .enumerate()
        .map(|(index, id)| ymapi::TrackSummary {
            id: id.clone(),
            title: format!("Трек {id}"),
            artists: "Лауд".to_string(),
            cover_uri: (index != last).then(|| fixture_cover_uri(id)),
            duration: Some(Duration::from_secs(204)),
            album_id: None,
            genre: None,
        })
        .collect();

    (ids, rows)
}

#[gpui::test]
pub(super) async fn tab_selection_is_observable_and_notifies(cx: &mut TestAppContext) {
    // The tab is all `CollectionVm` holds now — the liked library moved to
    // `LikedVm` with the screen it belongs to — but every tab reads the
    // collection, so selecting one reaches `LibraryVm`'s global and this
    // installs it. The load itself is idempotent and is
    // `selecting_the_albums_tab_loads_the_library_exactly_once`'s subject; what
    // is asserted here is only the notify.
    let executor = cx.executor();
    let vm = cx.update(|cx| {
        // Anonymous, so `ensure_loaded` returns without a request of any kind.
        SessionVm::set_global(cx.new(|_| SessionVm::new()), cx);

        let library = cx.new(|_| LibraryVm::new(FakeLibrary::new(executor)));
        LibraryVm::set_global(library, cx);

        cx.new(|_| CollectionVm::new(FakeEntities::new()))
    });

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).tab();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();

    assert!(renders.get() > before, "selecting a tab did not repaint");
    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Playlists));

    // Selecting the tab already showing is inert.
    let after = renders.get();
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    assert_eq!(renders.get(), after, "reselecting the same tab repainted");
}

/// The uid `liked_track_ids` is addressed by is learned only from account
/// status, so a load that skipped it would refuse a signed-in user with
/// `RequiresAccount` and render as a failure. The order is not optional.
#[gpui::test]
pub(super) async fn the_load_reads_the_account_before_the_library(cx: &mut TestAppContext) {
    let api = cx.update(|_| ymapi::YMApi::authenticated(&AccessToken::new("a-token")).unwrap());

    // A fresh authenticated client has no uid yet, which is exactly the state a
    // load that skipped `account()` would call from.
    assert!(matches!(
        api.liked_track_ids().await,
        Err(ymapi::ApiError::RequiresAccount)
    ));
    assert!(matches!(
        api.unlike_track("1").await,
        Err(ymapi::ApiError::RequiresAccount)
    ));
}

/// The pending form is visible before anything awaits, not after the network
/// answers.
#[gpui::test]
pub(super) async fn loading_is_observable_before_the_first_await(cx: &mut TestAppContext) {
    let (vm, session, _player) = collection_vm(cx);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    // No `run_until_parked`: this is the state immediately after the command
    // returned, before the task has had a chance to run.
    vm.read_with(cx, |vm, _| {
        assert!(vm.library().is_loading(), "loading was not visible yet");
        assert!(vm.has_task(), "no work was left in flight");
    });
}

#[gpui::test]
pub(super) async fn an_anonymous_collection_issues_no_request(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.library(), LibraryState::Idle));
        assert!(!vm.has_task(), "an anonymous load spawned work");
    });
}

#[gpui::test]
pub(super) async fn a_failed_load_is_a_state_not_a_panic(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.fail_for_test(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(vm.library().has_failed());
        assert!(
            !vm.library().is_empty_collection(),
            "a failure rendered as an empty collection"
        );
        assert!(!vm.library().has_playable_rows());
    });

    // And retry is reachable from there: anonymous here, so it settles to Idle
    // rather than looping.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert!(!vm.library().has_failed()));
}

/// The row goes immediately and comes back at the same index if the service
/// refuses.
///
/// Rewritten for this change rather than surviving it: the removal is no longer
/// a Collection command at all. `LikesVm::toggle` owns the mutation and this
/// list follows the events it emits, so the trigger moved from a direct call to
/// a subscription — and the whole point of the rewrite is that the behaviour on
/// either side of it is the same, restore index and Russian string included. It
/// is also stronger than it was: the refusal path is now reachable from a test,
/// so the restore itself is asserted here and not only in `model/library.rs`.
#[gpui::test]
pub(super) async fn a_failed_unlike_restores_the_row_at_its_index(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);
    backend.answer_with(&["1", "2", "3"]);

    // Anonymous, so this issues no request and hydrates nothing: what it is here
    // for is arming the subscriptions, which is what the view's construction
    // does in the app.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    // The rows are put in by hand, because hydrating them is a metadata request
    // no test has an account for. The ids came from the liked set for real.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    likes.read_with(cx, |likes, _| {
        assert_eq!(liked_order(likes), ["1", "2", "3"]);
    });

    backend.refuse.set(true);

    // The middle row, so a restore at the wrong index would be visible.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "3".to_string()],
            "the row was not removed optimistically"
        );
        assert_eq!(vm.library().count(), Some(2), "the count did not drop");
        assert_eq!(vm.notice(), None, "a notice appeared before any refusal");
    });

    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the refused unlike did not come back at its own index"
        );
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "2", "3"],
            "the id came back at its index but the row did not"
        );
        assert_eq!(vm.notice(), Some(UNLIKE_FAILED));
    });

    assert_eq!(UNLIKE_FAILED, "Не удалось убрать трек из коллекции");
}

/// The row ids a loaded library would actually draw, in order.
pub(super) fn library_row_ids(library: &LibraryState) -> Vec<&str> {
    library.rows().iter().map(|row| row.id.as_str()).collect()
}

/// A metadata batch that lands after an unlike must not bring the row back.
///
/// Hydration is batched — 100 ids a request, so a 1370-track library is
/// thirteen sequential round trips — and the list is on screen and clickable
/// the whole time. The batches were requested from the id list as it stood when
/// the load started, and publishing that snapshot again on every batch is how a
/// row the user removed between two batches reappeared: the row came back, the
/// count climbed back, and the resurrected row's heart said "liked" while the
/// app-wide set said it was not, so pressing it liked the track again.
///
/// Two batches is the smallest library that can show it. The batch is landed
/// through the same method the metadata task lands it through, because the
/// batches themselves come from an authenticated `YMApi` no test has an account
/// for.
#[gpui::test]
pub(super) async fn a_batch_landing_after_an_unlike_does_not_bring_the_row_back(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3", "4"]);
    backend.answer_with(&["1", "2", "3", "4"]);

    // Anonymous, so this arms the subscriptions without issuing anything — the
    // same thing constructing the view does in the app.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    // The state the moment the ids land: the count is right, no metadata has
    // arrived, and the first batch is on its way.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, Vec::new(), cx)));

    // Batch one answers.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.apply_batch_for_test(rows[..2].to_vec(), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(library_row_ids(vm.library()), ["1", "2"]);
    });

    // The user unlikes a row they can see, while batch two is still in flight.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(library_row_ids(vm.library()), ["1"], "the row did not go");
        assert_eq!(vm.library().count(), Some(3), "the count did not drop");
    });

    // Batch two answers. It was requested before the unlike, so it still
    // carries the removed track.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.apply_batch_for_test(rows[2..].to_vec(), cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "3".to_string(), "4".to_string()],
            "a metadata batch put the unliked id back in the library"
        );
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3", "4"],
            "the unliked row came back when the next batch landed"
        );
        assert_eq!(
            vm.library().count(),
            Some(3),
            "the count climbed back up after the unlike"
        );
    });

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().contains("2"),
            "the set and the list disagree about the track"
        );
    });
}

/// A refused unlike restores its row once, never twice.
///
/// The restore is index-addressed and unconditional, so if anything else has
/// already put the id back — a reload, a hydration batch, a second delivery —
/// restoring on top of it inserts a duplicate. The list keys its elements by
/// track id, so that is two rows claiming one `ElementId`, not a cosmetic
/// repeat. The refusal is held in flight on the test clock, and the list is
/// reloaded with the id present underneath it.
#[gpui::test]
pub(super) async fn a_refused_unlike_does_not_restore_a_row_that_is_already_back(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows.clone(), cx)));

    // Refused, but not before the list has had time to change underneath it.
    backend.refuse.set(true);
    backend.delay.set(Some(Duration::from_millis(100)));

    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3"],
            "the row was not removed optimistically"
        );
    });

    // The id is back before the refusal arrives — which is what a stale publish
    // over a live list does.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the refused unlike restored an id that was already there"
        );
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "2", "3"],
            "two rows now share one track id, and so one ElementId"
        );
        assert_eq!(vm.library().count(), Some(3), "the count was inflated");
    });
}

/// The Liked screen follows a dislike through the two subscriptions it already
/// has.
///
/// A dislike's effect on the liked set *is* "this id stopped being liked", so
/// `LikeChanged { liked: false }` takes the row out and
/// `LikeRefused { attempted: false }` puts it back at its own index — the
/// handlers written for the un-like, unchanged. `viewmodel/liked_vm.rs` is
/// deliberately not edited for this to pass: if it were, the mutual-exclusion
/// design would be buying nothing.
#[gpui::test]
pub(super) async fn disliking_a_liked_track_takes_its_row_out_and_a_refusal_puts_it_back(
    cx: &mut TestAppContext,
) {
    let (vm, session, player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    // The middle row, so a restore at either end would be visible.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("2", true, cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3"],
            "the disliked row did not leave the Liked screen"
        );
    });
    likes.read_with(cx, |likes, _| {
        assert!(likes.disliked().contains("2"));
        assert!(!likes.liked().contains("2"));
    });

    cx.run_until_parked();

    // And the other half, from a refusal.
    backend.refuse.set(true);
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("3", true, cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(library_row_ids(vm.library()), ["1"]);
    });

    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3"],
            "the refused dislike did not put the row back at its own index"
        );
        assert_eq!(
            vm.notice(),
            None,
            "a refused dislike reported an un-like the user never asked for: \
             the reverted glyph is the whole report"
        );
    });
    likes.read_with(cx, |likes, _| {
        assert!(!likes.disliked().contains("3"));
        assert!(likes.liked().contains("3"));
    });
}

/// Opening Collection asks the liked set for its ids; it does not fetch its own.
///
/// This is the test the duplicate fetch dies on. Before this change the ids were
/// read twice on every open — once by `LikesVm`, once by `CollectionVm` — and
/// nothing but a request count could see it.
#[gpui::test]
pub(super) async fn opening_collection_issues_one_liked_ids_request(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        backend.fetches.get(),
        1,
        "signing in did not load the liked ids"
    );
    likes.read_with(cx, |likes, _| assert!(likes.liked().is_loaded()));

    // The open. No parking afterwards: what the ids reach is asserted from the
    // state the command left behind, and the metadata pass it starts is a
    // request no test has an account for.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    assert_eq!(
        backend.fetches.get(),
        1,
        "opening Collection fetched the liked ids a second time"
    );

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the ids the liked set published did not reach the library"
        );
        // The count is the id list's length from the first frame, not the
        // number of rows that have been hydrated.
        assert_eq!(vm.library().count(), Some(3));
    });
}

/// Collection opened while the ids are still on their way renders its loading
/// state and hydrates when they land — with no second request.
///
/// The interesting case, because the ids now arrive from somewhere else: a load
/// that only looked at the set once would leave the tab loading forever.
#[gpui::test]
pub(super) async fn collection_opened_while_the_ids_load_hydrates_when_they_arrive(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    backend.answer_with(&["1", "2", "3"]);
    // Long enough that the fetch is genuinely still in flight when Collection
    // opens, rather than a task that never started.
    backend.delay.set(Some(Duration::from_secs(5)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().is_loading(), "the fetch already answered");
    });

    // The open, mid-fetch.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.library().is_loading(),
            "an open during the id fetch did not render the loading state"
        );
        assert!(vm.has_task(), "nothing was left waiting for the ids");
        assert!(!vm.library().has_failed());
    });
    assert_eq!(
        backend.fetches.get(),
        1,
        "opening Collection mid-fetch issued a second id request"
    );

    // The ids land.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    assert_eq!(backend.fetches.get(), 1, "the ids were fetched twice");
    vm.read_with(cx, |vm, _| {
        assert!(!vm.library().is_loading(), "the tab stayed loading");
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the ids that arrived did not start the hydration"
        );
        assert_eq!(vm.library().count(), Some(3));
    });
}

#[gpui::test]
pub(super) async fn signing_out_clears_the_loaded_library(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);
    let (ids, rows) = liked(&["1", "2"]);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    vm.read_with(cx, |vm, _| assert!(vm.library().has_playable_rows()));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.library(), LibraryState::Idle));
        assert!(vm.library().ids().is_empty(), "an id survived the sign-out");
        assert!(
            vm.library().rows().is_empty(),
            "a row survived the sign-out"
        );
        assert_eq!(vm.notice(), None);
    });
}

/// Signing out empties both the library and the liked set, and neither puts the
/// other back.
///
/// Two ViewModels now clear on the same transition — `LikedVm::clear`, driven by
/// the library's own session watch, and `LikesVm`'s own reset. Driven through the
/// real view because that is what makes "both fire" a claim about the app rather
/// than about two calls a test made in order.
#[gpui::test]
pub(super) async fn signing_out_clears_the_library_and_the_liked_set_together(
    cx: &mut TestAppContext,
) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });

    // An empty account, so signing in hydrates without a metadata request.
    backend.answer_with(&[]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_view, cx) = cx.add_window_view({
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

    liked_vm.read_with(cx, |vm, _| {
        assert!(
            !matches!(vm.library(), LibraryState::Idle),
            "signing in with Collection open did not load through the liked set"
        );
    });
    likes.read_with(cx, |likes, _| assert!(likes.liked().is_loaded()));

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.library(), LibraryState::Idle),
            "the previous account's library survived the sign-out"
        );
        assert_eq!(vm.notice(), None);
    });
    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().is_loaded(),
            "the previous account's liked set survived the sign-out"
        );
        assert!(likes.liked().ids().is_empty());
        assert!(
            !likes.liked().is_loading(),
            "the sign-out started a fetch for an account that is gone"
        );
    });
}

#[gpui::test]
pub(super) async fn every_collection_command_repaints(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);
    let tabs = cx.update(|cx| cx.new(|_| CollectionVm::new(FakeEntities::new())));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        let tabs = tabs.clone();
        move |cx| {
            let _ = tabs.read(cx).tab();
            let _ = vm.read(cx).library().has_playable_rows();
        }
    });

    // The one command `CollectionVm` still owns.
    let before = renders.get();
    cx.update(|_, cx| tabs.update(cx, |tabs, cx| tabs.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    assert!(renders.get() > before, "selecting a tab did not repaint");

    let (ids, rows) = liked(&["1"]);
    let commands: Vec<LikedCommand> = vec![
        Box::new({
            let ids = ids.clone();
            let rows = rows.clone();
            move |vm, cx| {
                let (ids, rows) = (ids.clone(), rows.clone());
                cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)))
            }
        }),
        Box::new(|vm, cx| cx.update(|_, cx| vm.update(cx, |vm, cx| vm.fail_for_test(cx)))),
        Box::new(|vm, cx| cx.update(|_, cx| vm.update(cx, |vm, cx| vm.clear(cx)))),
    ];

    let mut vm = vm;
    for command in commands {
        let before = renders.get();
        command(&mut vm, cx);
        cx.run_until_parked();
        assert!(renders.get() > before, "a command did not repaint");
    }
}

/// The count and the play-all pill are absent entirely when there is nothing to
/// play, rather than drawn dimmed.
#[gpui::test]
pub(super) async fn the_actions_cluster_is_absent_without_playable_rows(cx: &mut TestAppContext) {
    let (_vm, _session, _player) = collection_vm(cx);

    for state in [
        LibraryState::Idle,
        LibraryState::Loading,
        LibraryState::Failed,
    ] {
        assert!(!state.has_playable_rows(), "{state:?}");
        assert_eq!(state.count(), None, "{state:?}");
    }
}

/// No tab is provisional any more. The three `unimplemented_tabs_*` tests this
/// replaces each named the tabs that were still placeholders; `Артисты`,
/// `Альбомы` and `Плейлисты` have each since acquired a body, four states of
/// their own and their own tests, so the requirement they encoded is gone and
/// what is left to assert is that its *machinery* is gone with it.
#[gpui::test]
pub(super) async fn no_tab_is_provisional_and_selecting_any_of_them_loads_the_collection(
    cx: &mut TestAppContext,
) {
    // The placeholder's own copy is drawn nowhere on the route, in any tab and
    // in either session state — `CollectionTab::provisional_subtitle` and the
    // body that rendered it are both deleted, and this is what would catch
    // either coming back.
    for line in crate::views::collection_copy() {
        assert!(!line.contains("ещё не готов"), "{line}");
        assert!(!line.contains("появятся позже"), "{line}");
    }
    for line in crate::views::collection_playlists_copy() {
        assert!(!line.contains("ещё не готов"), "{line}");
        assert!(!line.contains("появятся позже"), "{line}");
    }

    // And every tab now does what only the built ones did: it is account-bound,
    // it reads the library, and selecting it is what asks for the collection.
    let (vm, session, _player) = collection_vm(cx);
    let tabs = cx.update(|cx| cx.new(|_| CollectionVm::new(FakeEntities::new())));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    for tab in CollectionTab::ALL.iter().copied() {
        assert!(tab.requires_account(), "{tab:?}");
        assert!(tab.reads_library(), "{tab:?}");

        cx.update(|cx| tabs.update(cx, |tabs, cx| tabs.select_tab(tab, cx)));
        cx.run_until_parked();
    }

    // `LikedVm` is what loads the liked *tracks*, and no tab selection has ever
    // asked it to: the tab row left that list behind with `collection-overview-tab`.
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.library(), LibraryState::Idle),
            "a tab selection loaded the liked tracks"
        );
    });
}

#[gpui::test]
pub(super) async fn an_empty_collection_reads_differently_from_a_failure(_cx: &mut TestAppContext) {
    let empty = LibraryState::Loaded {
        ids: Vec::new().into(),
        rows: Vec::new().into(),
    };

    assert!(empty.is_empty_collection());
    assert!(!empty.has_failed());
    assert!(LibraryState::Failed.has_failed());
    assert!(!LibraryState::Failed.is_empty_collection());

    // The empty library and its failure are the Liked screen's states now: the
    // `Треки` tab left with `collection-overview-tab`, and the wording went with
    // the list rather than being written twice.
    let liked = crate::views::liked_copy();
    assert!(liked.contains(&"В коллекции пока нет треков"));
    assert!(liked.contains(&"Не удалось загрузить коллекцию"));
    // The retry belongs to the failure, and only to it — on both surfaces, since
    // Collection keeps a failure of its own for the liked *ids* the card counts.
    assert!(liked.contains(&"Повторить"));
    let copy = crate::views::collection_copy();
    assert!(copy.contains(&"Не удалось загрузить коллекцию"));
    assert!(copy.contains(&"Повторить"));
    assert!(
        !copy.contains(&"В коллекции пока нет треков"),
        "Collection still draws the empty-library copy the list took with it"
    );
}

#[gpui::test]
pub(super) async fn the_player_queue_command_ignores_an_empty_queue(cx: &mut TestAppContext) {
    let (_vm, _session, player) = collection_vm(cx);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(Vec::new().into(), 0, cx)));
    player.read_with(cx, |player, _| {
        assert!(player.track().is_none());
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    // And an index past the end of a non-empty queue.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["1".to_string()].into(), 9, cx)
        })
    });
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
}

#[gpui::test]
pub(super) async fn activating_a_row_sets_the_player_queue(cx: &mut TestAppContext) {
    let (_vm, _session, player) = collection_vm(cx);
    let (ids, _) = liked(&["10", "20", "30"]);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 1, cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "activating a row did not move the transport"
        );
        assert_eq!(player.position(), Duration::ZERO);
    });
}

/// A guest's activation still reaches the player: the list never refuses the
/// interaction, and the preview window is the player's to clamp.
#[gpui::test]
pub(super) async fn activating_a_row_evaluates_playback_capability(cx: &mut TestAppContext) {
    let (_vm, session, player) = collection_vm(cx);
    let (ids, _) = liked(&["10"]);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // `play_queue` resolves the track's limit through `load_track`, which hands
    // it to the session. Nothing is *said* about the limit any more — the bar
    // draws its full Output cluster for a guest — so what is asserted is that
    // the activation reached the player at all, above, and that the session it
    // reached is still the anonymous one the clamp reads.
    session.read_with(cx, |session, _| {
        assert!(!session.is_authenticated());
    });
}

#[gpui::test]
pub(super) async fn the_count_line_is_the_designs_wording(_cx: &mut TestAppContext) {
    assert_eq!(track_count(128), "128 треков");
}

// --- The track row's context menu ------------------------------------------

/// A row that was wired no menu paints no trigger, and a row that was paints
/// one *inside* the reserved duration slot rather than beside it.
///
/// Absence is the claim worth pinning. The trailing cell swaps its duration for
/// the ellipsis in place, and "in place" is only checkable against a painted
/// box: if the trigger ever became a sibling of the duration instead of an
/// overlay on it, the like control beside it would move by the trigger's width
/// plus a gap on every hovered row, which is the defect `DURATION_SLOT` was
/// added to remove in the first place.
#[gpui::test]
pub(super) async fn a_row_paints_a_menu_trigger_only_where_a_menu_was_wired(
    cx: &mut TestAppContext,
) {
    let rows = vec![
        ui::TrackRow::new("with-menu", "Хмурый")
            .duration(Some(Duration::from_secs(251)))
            .on_menu(|_, _, _| {}),
        ui::TrackRow::new("no-menu", "Кино").duration(Some(Duration::from_secs(251))),
    ];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<Vec<ui::TrackRow>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(rows))
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("no-menu-trigger").is_none(),
        "a row with no menu callback drew an ellipsis that would open nothing"
    );

    let trigger = cx
        .debug_bounds("with-menu-trigger")
        .expect("a row with a menu drew no trigger");

    // The trigger fills the reserved slot, so it is drawn over the duration
    // rather than beside it.
    assert_eq!(
        trigger.size.width,
        ui::TRACK_DURATION_SLOT,
        "the trigger is not filling the reserved duration slot"
    );

    // And the like control's x is the same on both rows, which is what "in
    // place" means for the row beside it.
    let with = cx
        .debug_bounds("with-menu-trailing")
        .expect("the row with a menu drew no trailing control");
    let without = cx
        .debug_bounds("no-menu-trailing")
        .expect("the row with no menu drew no trailing control");
    assert_eq!(
        with.origin.x, without.origin.x,
        "offering a menu moved the row's like control"
    );
}

/// The popup is drawn only while the caller says the menu is open, and it is
/// painted *below* the row rather than over it.
///
/// The vertical claim is what `deferred(anchored(..))` buys: the popup is a
/// child of the row's trailing cell, so without the anchor it would lay out
/// inside a 54 px row and be clipped to it.
#[gpui::test]
pub(super) async fn the_open_menu_is_painted_below_its_row(cx: &mut TestAppContext) {
    let items = vec![ui::ContextMenuItem::new(
        "row-menu-like",
        ui::AppIcon::Heart,
        "Нравится",
        1,
        |_, _, _| {},
    )];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<ui::TrackRow>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(
            ui::TrackRow::new("row", "Хмурый")
                .on_menu(|_, _, _| {})
                .menu(items)
                .menu_open(true),
        ))
    });
    cx.run_until_parked();

    let popup = cx
        .debug_bounds("row-popup")
        .expect("an open menu painted no popup");
    let trigger = cx
        .debug_bounds("row-trigger")
        .expect("the row painted no trigger");

    assert!(
        popup.origin.y >= trigger.origin.y,
        "the popup was painted above its own trigger"
    );
    assert!(
        popup.size.height > gpui::px(0.),
        "the popup was clipped to nothing by the row it is drawn from"
    );
    // Anchored by its right edge, as the design draws it: the popup's right
    // edge sits at the trigger's, not at its left.
    assert!(
        (popup.origin.x + popup.size.width - (trigger.origin.x + trigger.size.width)).abs()
            <= gpui::px(1.),
        "the popup is not right-aligned to its trigger"
    );
}

/// A closed menu paints no popup, so the trigger is the only thing the row
/// carries for it.
#[gpui::test]
pub(super) async fn a_closed_menu_paints_no_popup(cx: &mut TestAppContext) {
    let items = vec![ui::ContextMenuItem::new(
        "row-menu-like",
        ui::AppIcon::Heart,
        "Нравится",
        1,
        |_, _, _| {},
    )];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<ui::TrackRow>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(
            ui::TrackRow::new("row", "Хмурый")
                .on_menu(|_, _, _| {})
                .menu(items),
        ))
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("row-trigger").is_some());
    assert!(
        cx.debug_bounds("row-popup").is_none(),
        "a closed menu painted its popup anyway"
    );
    assert!(
        cx.debug_bounds("row-menu-like").is_none(),
        "a closed menu painted its items"
    );
}

/// Activating an item runs *that* item's callback and not the row's own
/// activation, and the two are separate elements rather than one handler that
/// branches.
#[gpui::test]
pub(super) async fn activating_a_menu_item_does_not_activate_the_row(cx: &mut TestAppContext) {
    let activated = Rc::new(Cell::new(0usize));
    let liked = Rc::new(Cell::new(0usize));
    let queued = Rc::new(Cell::new(0usize));

    let items = {
        let liked = liked.clone();
        let queued = queued.clone();
        vec![
            ui::ContextMenuItem::new(
                "row-menu-like",
                ui::AppIcon::Heart,
                "Нравится",
                1,
                move |_, _, _| liked.set(liked.get() + 1),
            ),
            ui::ContextMenuItem::new(
                "row-menu-play-next",
                ui::AppIcon::PlayNext,
                "Слушать далее",
                2,
                move |_, _, _| queued.set(queued.get() + 1),
            ),
        ]
    };

    // Rebuilt on every frame rather than taken once: a click repaints the
    // window, and a host that could only render once would panic on the frame
    // the click itself causes.
    let build = {
        let activated = activated.clone();
        move || {
            let activated = activated.clone();
            ui::TrackRow::new("row", "Хмурый")
                .on_activate(move |_, _, _| activated.set(activated.get() + 1))
                .on_menu(|_, _, _| {})
                .menu(items.clone())
                .menu_open(true)
        }
    };

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host<F>(F);
        impl<F: Fn() -> ui::TrackRow + 'static> Render for Host<F> {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child((self.0)())
            }
        }
        Host(build)
    });
    cx.run_until_parked();

    click_selector(cx, "row-menu-like");

    assert_eq!(liked.get(), 1, "the item's own callback did not run");
    assert_eq!(queued.get(), 0, "a sibling item's callback ran");
    assert_eq!(
        activated.get(),
        0,
        "activating a menu item also activated the row underneath it"
    );
}

/// A dividerless menu is what an unwired action leaves behind: the rule is
/// derived from the groups that survive, so dropping a whole group drops the
/// rule that separated it rather than leaving one at the edge.
#[gpui::test]
pub(super) async fn a_menu_of_one_group_draws_no_divider(cx: &mut TestAppContext) {
    let single = vec![ui::ContextMenuItem::new(
        "row-menu-like",
        ui::AppIcon::Heart,
        "Нравится",
        1,
        |_, _, _| {},
    )];
    let two_groups = vec![
        ui::ContextMenuItem::new(
            "other-menu-like",
            ui::AppIcon::Heart,
            "Нравится",
            1,
            |_, _, _| {},
        ),
        ui::ContextMenuItem::new(
            "other-menu-play-next",
            ui::AppIcon::PlayNext,
            "Слушать далее",
            2,
            |_, _, _| {},
        ),
    ];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<Vec<ui::TrackRow>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(vec![
            ui::TrackRow::new("row", "Хмурый")
                .on_menu(|_, _, _| {})
                .menu(single)
                .menu_open(true),
            ui::TrackRow::new("other", "Кино")
                .on_menu(|_, _, _| {})
                .menu(two_groups)
                .menu_open(true),
        ]))
    });
    cx.run_until_parked();

    let one = cx.debug_bounds("row-popup").expect("the one-group popup");
    let two = cx.debug_bounds("other-popup").expect("the two-group popup");

    // The two-group popup is taller by exactly the rule and its padding, so a
    // divider that survived a dropped group would show up here as equal heights.
    assert!(
        two.size.height > one.size.height,
        "a second group added no divider, or a single group drew one anyway"
    );
}

/// `Нравится` and the row's own heart reach the same command, so a like made
/// from the menu and one made from the heart are one operation.
#[gpui::test]
pub(super) async fn the_menu_and_the_heart_are_one_like(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (likes, session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor.clone(), cx);
        (LikesVm::global(cx), session)
    });
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // The heart's path.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("42", cx)));
    cx.run_until_parked();
    let after_heart = likes.read_with(cx, |likes, _| likes.liked().contains("42"));

    // The menu's path, asked for the state the heart just produced. Naming an
    // outcome that already holds is a no-op rather than a toggle -- which is
    // the whole difference between the two entry points.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("42", after_heart, cx)));
    cx.run_until_parked();

    assert_eq!(
        likes.read_with(cx, |likes, _| likes.liked().contains("42")),
        after_heart,
        "the menu's named outcome behaved as a toggle and undid itself"
    );

    // And the opposite outcome does change it.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("42", !after_heart, cx)));
    cx.run_until_parked();

    assert_eq!(
        likes.read_with(cx, |likes, _| likes.liked().contains("42")),
        !after_heart,
        "the menu's named outcome did not reach the liked set"
    );
}

/// `Не нравится` performs what its label says.
///
/// It was wired to the *un-like*, which leaves the service with no opinion; the
/// reference app's meaning for that word is a recorded negative one. Driven
/// through the item the menu really renders, so a rewiring to the wrong command
/// cannot pass.
#[gpui::test]
pub(super) async fn the_menu_dislike_records_a_dislike_rather_than_an_unlike(
    cx: &mut TestAppContext,
) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });
    backend.answer_with(&["1", "2"]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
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

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-2-trigger");
    click_selector(cx, "liked-2-menu-dislike");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("2"),
            "`Не нравится` recorded no dislike"
        );
        assert!(
            !likes.liked().contains("2"),
            "the track is still liked, so the two opinions overlap"
        );
    });
    assert!(
        !backend
            .mutations()
            .iter()
            .any(|(id, liked)| id == "2" && !liked),
        "the menu issued a separate un-like beside the dislike"
    );
    assert_eq!(
        backend.dislike_mutations(),
        [("2".to_string(), true)],
        "the dislike did not reach the service exactly once"
    );
}

/// The menu offers `Не нравится` only over a disliked set that can record one.
///
/// The two sets are guarded independently, so a failed dislike fetch leaves the
/// likes loaded and `Нравится` offered. Listing `Не нравится` in that state was
/// an item that wrote nothing down and — on the playing track — skipped it
/// anyway.
#[gpui::test]
pub(super) async fn the_menu_offers_no_dislike_before_the_set_loads(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });
    backend.answer_with(&["1", "2"]);
    // The likes answer and the dislikes do not, which is the only state in which
    // the two conditions differ.
    backend.fail_dislike_fetch.set(true);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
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

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().is_loaded());
        assert!(
            likes.disliked().has_failed(),
            "the fixture did not reach the state under test"
        );
    });

    click_selector(cx, "liked-2-trigger");

    assert!(
        cx.debug_bounds("liked-2-menu-like").is_some(),
        "the like item went with the dislike, so the sets are still gating each \
         other"
    );
    assert!(
        cx.debug_bounds("liked-2-menu-dislike").is_none(),
        "the menu offered a dislike over a set that records nothing"
    );
}

/// A dislike recorded from a list three screens away does not move the music.
#[gpui::test]
pub(super) async fn a_menu_dislike_on_a_row_that_is_not_playing_moves_nothing(
    cx: &mut TestAppContext,
) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });
    backend.answer_with(&["1", "2"]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let vm = player_vm.clone();
    let (_, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        // The bar is holding a different track: id "42", which is not a row.
        vm.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    let before = vm.read_with(cx, |player, _| player.play_state());

    click_selector(cx, "liked-2-trigger");
    click_selector(cx, "liked-2-menu-dislike");

    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains("2")));
    vm.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("42"),
            "a menu dislike from a list moved the loaded track"
        );
        assert_eq!(player.play_state(), before, "the play state changed");
    });
}

/// One menu at a time, driven through the rendered triggers of the route that
/// really builds them.
///
/// The state that answers "which menu is open" is the view's, not the widget's:
/// a `TrackRow` is a `RenderOnce` rebuilt every frame by a windowed list and has
/// nowhere to keep it. What this pins is that the view's answer is a single
/// slot rather than a set -- opening the second row's menu is what closes the
/// first, with nothing having to remember to.
#[gpui::test]
pub(super) async fn opening_a_second_rows_menu_closes_the_first(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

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

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row(),
            None,
            "a menu was open before anything was clicked"
        );
    });

    // The *lower* row first, then the one above it. An open popup occludes
    // what is under it -- that is what stops a click passing through to the row
    // it covers -- so the second trigger has to be one the first popup is not
    // sitting on, which is any row above it.
    click_selector(cx, "liked-2-trigger");
    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-2"),
            "the trigger did not open its own row's menu"
        );
    });

    click_selector(cx, "liked-1-trigger");
    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-1"),
            "opening a second row's menu did not move the open slot to it"
        );
    });

    // The trigger is a toggle, so the same row closes rather than reopening.
    click_selector(cx, "liked-1-trigger");
    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row(),
            None,
            "clicking the open row's own trigger did not close its menu"
        );
    });
}

/// Search history rows offer no menu, so they draw no trigger — while the
/// result rows above them do.
///
/// The two live on one screen and are built by two different methods, which is
/// exactly the shape that drifts. A history entry is a query or a replayed
/// track: neither has a like to set, a queue position to take or an album to
/// open, and its trailing control is already spoken for by the remove `x`.
#[gpui::test]
pub(super) async fn search_history_rows_offer_no_menu(cx: &mut TestAppContext) {
    let (player, _engine, _player_backend) = wired_player(cx);
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    let _likes_backend = likes_for_search(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (search, cx) = cx.add_window_view({
        let player = player.clone();
        move |window, cx| {
            Search::with_parts(
                cx.new(|_| AppVm::new()),
                player,
                backend,
                SearchHistoryStore::nowhere(),
                window,
                cx,
            )
        }
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("search-42-trigger").is_some(),
        "a search result offered no menu"
    );

    // Recording through the history ViewModel the view really reads, then
    // clearing the query, brings the history rows on screen in place of the
    // results.
    let history = cx.update(|_, cx| search.read(cx).history().clone());
    cx.update(|_, cx| {
        history.update(cx, |history, cx| {
            history.record(
                SearchHistoryEntry::Query {
                    text: "хмурый".to_string(),
                },
                cx,
            );
        });
    });
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed(String::new(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("history-0-trailing").is_some(),
        "the history row did not render, so this test proved nothing"
    );
    assert!(
        cx.debug_bounds("history-0-trigger").is_none(),
        "a search history row drew an ellipsis that would open nothing"
    );
}

/// The design's seven lines are recorded whole, including the three with no
/// destination, and every one of them is Russian.
#[gpui::test]
pub(super) async fn every_track_menu_string_is_russian(_cx: &mut TestAppContext) {
    for line in crate::views::track_menu_copy() {
        assert!(
            line.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
            "{line} is not Russian"
        );
        assert!(!line.is_empty());
    }
}
