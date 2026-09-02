use std::rc::Rc;

use gpui::{AppContext as _, Entity, TestAppContext};
use std::time::Duration;
use ymapi::{AccessToken, AccountSummary, TrackSummary};

use crate::model::{Account, LibraryState, PlayState, PreferencesStore};
use crate::viewmodel::{AppVm, LikedVm, PlayerVm, PreferencesVm, SessionVm};
use crate::views::Liked;

use super::support::{
    FakeBackend, FakeGenres, account, click_selector, probe_window, silent_engine, track_with_id,
};

// --- Screen - Liked --------------------------------------------------------

use super::likes::FakeLikes;
use super::track_rows::{install_likes, liked};

/// Everything a Liked test needs: the one liked library, the session it is gated
/// on, a player for the queue commands, and the fake behind the liked ids —
/// which is what makes the request count observable.
pub(super) type LikedFixture = (
    Entity<LikedVm>,
    Entity<SessionVm>,
    Entity<PlayerVm>,
    Rc<FakeLikes>,
);

pub(super) fn liked_vm(cx: &mut TestAppContext) -> LikedFixture {
    let executor = cx.executor();

    cx.update(|cx| {
        // The screen's filter renders a real gpui-component input, which reads
        // the widget library's theme — the same `init` the app runs at startup.
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // The liked ids are `LikesVm`'s answer, not this screen's, so the global
        // is as mandatory here as the session is.
        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            session,
            player,
            backend,
        )
    })
}

/// The hero's metadata line drops every part it has no source for, rather than
/// filling one in. The owner is absent for an account the service named nothing
/// for; the duration is absent until the **last** batch has landed; and there is
/// no `Обновлён` part at all, because nothing in the app knows the date.
#[gpui::test]
pub(super) async fn the_liked_metadata_line_states_only_what_is_known(cx: &mut TestAppContext) {
    let (vm, session, _player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    // Anonymous: no owner, so the line starts with the count and carries no
    // leading separator.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), Vec::new(), cx)));
    cx.update(|cx| {
        let parts = vm.read(cx).meta_parts(cx);

        assert_eq!(
            parts,
            vec!["3 трека".to_string()],
            "an unnamed account produced an owner part anyway"
        );
        assert!(!parts.join(" · ").starts_with(" · "));
        assert!(
            vm.read(cx).total().is_none(),
            "a library with no hydrated rows stated a total"
        );
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    // Two rows of three: the count is already the id count and does not climb,
    // and the duration part is still absent.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids.clone(), rows[..2].to_vec(), cx)
        })
    });
    cx.update(|cx| {
        assert_eq!(
            vm.read(cx).meta_parts(cx),
            vec!["Ada".to_string(), "3 трека".to_string()],
            "a partially hydrated library stated a duration"
        );
    });

    // The last batch lands: 3 × 204 s is 10 minutes and change.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.update(|cx| {
        let parts = vm.read(cx).meta_parts(cx);

        assert_eq!(parts, vec!["Ada", "3 трека", "10 мин"]);
        assert!(
            !parts.iter().any(|part| part.contains("Обновлён")),
            "a date was invented for a part with no source"
        );
    });
}

/// Neither the count nor the owner follows the filter: both describe the
/// library, not the query. A filter narrows the rows, and the line above them
/// keeps saying how many tracks are liked.
#[gpui::test]
pub(super) async fn the_liked_count_ignores_the_filter(cx: &mut TestAppContext) {
    let (vm, session, _player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, rows, cx);
            vm.filter_changed("Трек 2".to_string(), cx);
        })
    });

    cx.update(|cx| {
        assert_eq!(
            vm.read(cx).meta_parts(cx),
            vec![
                "Ada".to_string(),
                "3 трека".to_string(),
                "10 мин".to_string()
            ],
            "a part the filter does not own moved with it"
        );
    });
}

/// `Слушать` and a row both queue the **visible** list: a track the filter hid
/// must not be in the queue anyway.
#[gpui::test]
pub(super) async fn the_liked_actions_queue_exactly_the_visible_rows(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            assert_eq!(
                vm.visible_ids().as_ref(),
                ["1".to_string(), "2".to_string(), "3".to_string()],
                "the fixture does not render the order this test assumes"
            );

            vm.filter_changed("трек 2".to_string(), cx);

            assert_eq!(
                vm.visible_ids().as_ref(),
                ["2".to_string()],
                "the filter left something other than the row it matched"
            );

            vm.play(0, cx);
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "`Слушать` did not move the transport"
        );
        assert_eq!(
            player.upcoming_count(),
            0,
            "a track the filter excluded was queued behind the one it left"
        );
    });

    // Unfiltered, a row queues from its own index in the rendered order, with
    // the rest of the list behind it.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.filter_changed(String::new(), cx);
            vm.play(1, cx);
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.upcoming_count(),
            1,
            "the rest of the list did not follow the row that was activated"
        );
    });
}

/// Shuffle queues the **visible** list, in some order, and starts it.
///
/// The permutation is deliberately not asserted — that is the randomness. What
/// is pinned is that Shuffle takes exactly the ids `Слушать` would take, so a
/// track the filter hid cannot arrive through the other hero action, and that
/// it starts the transport rather than toggling a mode.
#[gpui::test]
pub(super) async fn liked_shuffle_queues_exactly_the_visible_rows(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_shuffled(cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "Shuffle did not move the transport"
        );
        assert_eq!(
            player.upcoming_count(),
            2,
            "the shuffled queue is not the length of the visible list"
        );
    });

    // Filtered, Shuffle takes the match set and nothing else — the same list
    // `Слушать` takes.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.filter_changed("трек 2".to_string(), cx);

            assert_eq!(
                vm.visible_ids().as_ref(),
                ["2".to_string()],
                "the filter left something other than the row it matched"
            );

            vm.play_shuffled(cx);
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.upcoming_count(),
            0,
            "a track the filter excluded was shuffled into the queue"
        );
    });
}

/// An account the service named nothing for, so its login is the blank string
/// `AccountSummary` documents.
pub(super) fn account_without_login() -> Account {
    Account::new(
        AccountSummary {
            display_name: Some("Ada".to_string()),
            login: Some("   ".to_string()),
            has_plus: true,
            service_available: true,
        },
        AccessToken::new("y0_AgAAAABtest"),
    )
}

/// A trigger that opens an empty popup is the defect this codebase keeps
/// removing, so the `⋯` is absent until it has something to offer.
///
/// Anonymous is both halves at once: no login for the link and no ids for the
/// queue.
#[gpui::test]
pub(super) async fn the_liked_hero_draws_no_more_button_with_nothing_to_offer(
    cx: &mut TestAppContext,
) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("liked-more-trigger").is_none(),
        "an anonymous screen drew a More button"
    );

    // Signed in, but the ids have not landed and the login is blank: still
    // neither action, so still no trigger.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account_without_login(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("liked-more-trigger").is_none(),
        "a loading screen with no login drew a More button that would open nothing"
    );
}

/// One available action draws the `⋯` with one item and no rule; two draw two
/// items with a rule between them, because the two are in different groups.
#[gpui::test]
pub(super) async fn the_liked_heros_menu_holds_exactly_the_available_actions(
    cx: &mut TestAppContext,
) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    // A blank login, so `Слушать далее` is the only action.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account_without_login(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    assert!(
        cx.debug_bounds("liked-hero-popup").is_some(),
        "the More button opened no popup"
    );
    assert!(
        cx.debug_bounds("liked-hero-play-next").is_some(),
        "`Слушать далее` is missing from a menu that has a list to queue"
    );
    assert!(
        cx.debug_bounds("liked-hero-copy-link").is_none(),
        "a blank login drew a link item that would copy `users//playlists/3`"
    );

    let one_item = cx
        .debug_bounds("liked-hero-popup")
        .expect("the popup vanished between two reads");

    // Close it, then name the account so both actions are available.
    click_selector(cx, "liked-more-trigger");
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    let play_next = cx
        .debug_bounds("liked-hero-play-next")
        .expect("`Слушать далее` was not drawn");
    let copy_link = cx
        .debug_bounds("liked-hero-copy-link")
        .expect("`Копировать ссылку` was not drawn");
    let two_items = cx
        .debug_bounds("liked-hero-popup")
        .expect("the popup vanished between two reads");

    assert!(
        copy_link.origin.y > play_next.origin.y,
        "the two items are not in the design's order"
    );
    // The rule between the groups: the second popup is taller than the first by
    // more than one item, which is the rule and its own padding.
    assert!(
        two_items.size.height > one_item.size.height + play_next.size.height,
        "the two groups were drawn with no rule between them"
    );
}

/// The hero shares the rows' `MenuState`, so "at most one menu is open on this
/// surface" covers the hero and the rows together, in both directions.
#[gpui::test]
pub(super) async fn the_liked_hero_and_its_rows_share_one_open_menu(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-2-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-2")
        );
    });

    // The hero's trigger is above every row, so no open popup is sitting on it.
    click_selector(cx, "liked-more-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-hero"),
            "opening the hero's menu did not close the row's"
        );
    });
    click_selector(cx, "liked-1-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-1"),
            "opening a row's menu did not close the hero's"
        );
    });
}

/// The hero's popup dismisses the way every menu in the app dismisses — which
/// is the point of the shared widget: the row's rules become the hero's with no
/// second implementation to keep in step.
#[gpui::test]
pub(super) async fn the_liked_heros_menu_closes_on_an_outside_press(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    assert!(cx.debug_bounds("liked-hero-popup").is_some());

    // A press in the top-left corner, which no popup covers.
    cx.simulate_click(
        gpui::point(gpui::px(4.), gpui::px(4.)),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            view.open_menu_row().is_none(),
            "a press outside the popup did not close it"
        );
    });
}

/// Escape closes the hero's menu, and focus goes back where it was — the same
/// pair the rows get, because both come from the shared widget and the one
/// `MenuState` the screen holds.
///
/// Its own test rather than a second half of the one above: `close_row` stamps
/// the row it closed and the next toggle for that row consumes the stamp, so
/// reopening the hero after a dismissal in one test would assert the stamp
/// rather than the dismissal.
#[gpui::test]
pub(super) async fn the_liked_heros_menu_closes_on_escape(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    // Something focused to come back to. With nothing focused there is nothing
    // to restore, and the assertion below would pass on an empty claim.
    let focused_before = cx.update(|window, cx| {
        let handle = cx.focus_handle();
        window.focus(&handle);
        handle
    });
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    view.read_with(cx, |view, _| assert!(view.open_menu_row().is_some()));

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            view.open_menu_row().is_none(),
            "Escape did not close the hero's menu"
        );
    });
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)),
        Some(focused_before),
        "closing the hero's menu did not give focus back, so the filter field \
         above the list is silently dead"
    );
}

/// `Копировать ссылку` puts the liked playlist's public address on the
/// clipboard, and closes the menu. Silent by design: the app has no toast, and
/// no request is issued for a string it composed itself.
#[gpui::test]
pub(super) async fn copying_the_liked_link_writes_the_accounts_address(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();
    let fetches = backend.fetches.get();

    click_selector(cx, "liked-more-trigger");
    click_selector(cx, "liked-hero-copy-link");

    let copied = cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    });
    assert_eq!(
        copied, "https://music.yandex.ru/users/ada@ya.ru/playlists/3",
        "the copied address is not the account's liked playlist"
    );
    assert_eq!(
        backend.fetches.get(),
        fetches,
        "copying a link issued a request"
    );
    view.read_with(cx, |view, _| {
        assert!(view.open_menu_row().is_none(), "copying left the menu open");
    });
}

/// `Слушать далее` queues the hero's own list behind what is playing, and the
/// menu closes. It is the one hero action that starts nothing.
#[gpui::test]
pub(super) async fn the_liked_heros_play_next_queues_the_visible_list(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let player = player.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2", "3"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    // Something playing, so the insertion has a current entry to land behind.
    cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.play_queue(Rc::from(["x".to_string()]), 0, cx)
        })
    });
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    click_selector(cx, "liked-hero-play-next");

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            3,
            "`Слушать далее` did not queue the hero's list behind what is playing"
        );
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.open_menu_row().is_none(),
            "queueing left the menu open"
        );
    });
}

/// Arriving clears the field, and a second arrival does **not** fetch the liked
/// ids again: `LikesVm` owns that answer for the whole app and answers a second
/// arrival from the set it already holds.
#[gpui::test]
pub(super) async fn arriving_at_liked_clears_the_field_and_refetches_nothing(
    cx: &mut TestAppContext,
) {
    let (vm, session, player, backend) = liked_vm(cx);
    backend.answer_with(&["1", "2", "3"]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(backend.fetches.get(), 1, "signing in did not load the ids");

    // A query is typed through the real path: the buffer, `InputEvent::Change`,
    // the view's subscription, the command.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.type_filter_for_test("хмур", window, cx));
    });
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert_eq!(vm.filter(), "хмур"));

    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.filter(),
            "",
            "a query from the previous visit hid most of the library on arrival"
        );
        assert!(!vm.is_filtered());
    });
    assert_eq!(
        backend.fetches.get(),
        1,
        "arriving a second time fetched the liked ids again"
    );
}

/// A hydration batch leaves the reader where they were; only a change of filter
/// returns the list to the top.
#[gpui::test]
pub(super) async fn a_batch_does_not_move_the_liked_screens_offset(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);
    backend.answer_with(&[]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Long enough that the list scrolls at all: an offset on a list shorter than
    // its viewport is clamped back to zero by the list itself, which would make
    // the assertion below pass for the wrong reason.
    let ids: Vec<String> = (0..80).map(|n| n.to_string()).collect();
    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    let (arrived, pending) = rows.split_at(40);

    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids.clone(), arrived.to_vec(), cx)
        });
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-120.)));
        });
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |view, _| view.list_offset_for_test());
    assert_ne!(
        before,
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, [arrived, pending].concat(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.list_offset_for_test()),
        before,
        "a hydration batch threw the reader back to the top"
    );

    // A change of filter is exactly the case where the previous offset means
    // nothing: the list about to render is a different list.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "a change of filter did not return the list to the top"
    );
}

/// Every state the screen has renders, and the windowed one builds a bounded
/// number of rows however long the library gets.
#[gpui::test]
pub(super) async fn the_liked_screen_renders_in_every_state(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);
    backend.answer_with(&[]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });
    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.run_until_parked();

    // Anonymous: the invitation, and no account-bound request issued for it.
    assert_eq!(
        backend.fetches.get(),
        0,
        "an anonymous arrival issued a request"
    );
    vm.read_with(cx, |vm, _| assert!(!vm.library().has_playable_rows()));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // A failure, then a genuinely empty library. Neither may be dressed up as
    // the other.
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.fail_for_test(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(vm.library().has_failed());
        assert!(!vm.library().is_empty_collection());
    });

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(Vec::new(), Vec::new(), cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(vm.library().is_empty_collection());
        assert!(!vm.library().has_failed());
    });

    // Loaded and long: only the visible window is built, whatever the length.
    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    let built = view.read_with(cx, |view, _| view.built_rows());
    assert!(built > 0, "the windowed list built no rows at all");
    assert!(
        built < 100,
        "the windowed list built {built} rows for one viewport"
    );

    // A filter that matches nothing keeps the hero and the Filter Row on screen
    // — they are item 0 — rather than replacing the list wholesale.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.type_filter_for_test("нетакогослова", window, cx)
        });
    });
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.is_filtered());
        assert!(vm.visible_rows().is_empty());
        assert!(
            vm.library().has_playable_rows(),
            "a filter that matched nothing emptied the library"
        );
    });
    view.read_with(cx, |view, _| assert!(view.open_menu_row().is_none()));
}

/// Every Russian string the screen draws is recorded for the audit, and the
/// empty library never reads as a failure.
#[gpui::test]
pub(super) async fn the_liked_screens_copy_is_recorded_and_distinct(_cx: &mut TestAppContext) {
    let copy = crate::views::liked_copy();

    for line in copy {
        assert!(
            line.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
            "{line} is not Russian"
        );
        assert!(!line.is_empty());
    }

    assert!(copy.contains(&"Мне нравится"));
    assert!(copy.contains(&"Все треки, которые вам понравились — в одном плейлисте"));
    assert!(copy.contains(&"Поиск в любимых треках"));
    assert!(copy.contains(&"В коллекции пока нет треков"));
    assert!(copy.contains(&"Не удалось загрузить коллекцию"));
    // The retry belongs to the failure, and only to it.
    assert!(copy.contains(&"Повторить"));
    // The filter's own state, which is neither of the two above.
    assert!(copy.contains(&"Ничего не найдено"));

    // Nothing here promises a fact the app has no source for.
    assert!(
        !copy.iter().any(|line| line.contains("Обновлён")),
        "the screen carries copy for a fact the app cannot state"
    );
}

// --- Screen - Liked: the genre chips ---------------------------------------

/// The same fixture, plus the catalogue seam — which is what makes the request
/// count and the arrival order observable.
pub(super) type GenreFixture = (
    Entity<LikedVm>,
    Entity<SessionVm>,
    Entity<PlayerVm>,
    Rc<FakeLikes>,
    Rc<FakeGenres>,
);

pub(super) fn liked_vm_with_genres(cx: &mut TestAppContext) -> GenreFixture {
    let executor = cx.executor();

    cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let likes = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let genres = FakeGenres::designed(&executor);

        (
            cx.new(|_| LikedVm::new(player.clone(), genres.clone())),
            session,
            player,
            likes,
            genres,
        )
    })
}

/// Liked rows carrying genres, in the order named.
pub(super) fn genre_rows(rows: &[(&str, &str)]) -> (Vec<String>, Vec<TrackSummary>) {
    let ids: Vec<String> = rows.iter().map(|(id, _)| (*id).to_string()).collect();
    let rows: Vec<TrackSummary> = rows
        .iter()
        .map(|(id, genre)| TrackSummary {
            genre: (!genre.is_empty()).then(|| (*genre).to_string()),
            ..track_with_id(id, Duration::from_secs(204))
        })
        .collect();

    (ids, rows)
}

pub(super) fn chip_titles(vm: &LikedVm) -> Vec<String> {
    vm.genre_chips()
        .iter()
        .map(|chip| chip.title.clone())
        .collect()
}

pub(super) fn sign_in_and_load(
    vm: &Entity<LikedVm>,
    session: &Entity<SessionVm>,
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();
}

/// The catalogue is a hundred entries that never change and are not addressed by
/// a uid, so it is asked for once and retained — across a reload, across
/// `clear`, and across the session change that causes one.
#[gpui::test]
pub(super) async fn the_genre_catalogue_is_requested_at_most_once_per_process(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);

    sign_in_and_load(&vm, &session, cx);
    assert_eq!(genres.asked(), 1, "the first load did not ask for titles");

    // Leaving and coming back, and an explicit reload, are both `load`.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    cx.run_until_parked();

    // A session change clears the library. The catalogue is not account-bound
    // and must survive it.
    cx.update(|cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        genres.asked(),
        1,
        "the catalogue was requested more than once per process"
    );
}

/// The catalogue and the first metadata batch race. Neither alone can title a
/// chip, so the row appears at whichever lands second — and until then the field
/// alone is drawn, which is a valid state rather than a flicker of a wrong one.
#[gpui::test]
pub(super) async fn the_chips_appear_whichever_of_the_batch_and_the_catalogue_lands_second(
    cx: &mut TestAppContext,
) {
    // The batch first: the catalogue is held on the test clock.
    let (vm, session, _player, likes, genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);
    genres.answer_after(Duration::from_millis(50));

    sign_in_and_load(&vm, &session, cx);
    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.genre_chips().is_empty(),
            "a chip was titled before the catalogue arrived"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(chip_titles(vm), vec!["Русский рэп", "Поп"]);
    });

    // The catalogue first: a fresh fixture, answering within the same poll.
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1"]);

    sign_in_and_load(&vm, &session, cx);
    vm.read_with(cx, |vm, _| {
        assert!(
            vm.genre_chips().is_empty(),
            "a chip was drawn for a library with no hydrated row"
        );
    });

    let (ids, rows) = genre_rows(&[("1", "electronics")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(chip_titles(vm), vec!["Электроника"]);
    });
}

/// A chip narrows the rows and the queue, and combines with the field as AND —
/// in both orders, because an implementation that applied one and forgot the
/// other would still pass one of them.
#[gpui::test]
pub(super) async fn selecting_a_genre_narrows_the_rows_and_combines_with_the_field(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2", "3"]);
    sign_in_and_load(&vm, &session, cx);

    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "rusrap"), ("3", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), Some("rusrap"));
        assert!(vm.is_filtered(), "a genre alone did not count as a filter");
        assert_eq!(
            vm.visible_ids().as_ref(),
            ["1".to_string(), "2".to_string()]
        );
    });

    // The field narrows further rather than widening back out.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.filter_changed("Трек 2".to_string(), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_ids().as_ref(),
            ["2".to_string()],
            "the two filters did not combine as AND"
        );
    });

    // `Всё` clears the genre and leaves the text.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(None, cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), None);
        assert_eq!(vm.visible_ids().as_ref(), ["2".to_string()]);
    });

    // Clearing the field with a genre still active leaves that genre's rows.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.select_genre(Some("pop".to_string()), cx);
            vm.filter_changed(String::new(), cx);
        })
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.visible_ids().as_ref(), ["3".to_string()]);
    });
}

/// Re-activating the active chip changes nothing and repaints nothing. A chip is
/// still a control when it is selected, so the click is accepted and then costs
/// nothing.
#[gpui::test]
pub(super) async fn re_selecting_the_active_genre_schedules_no_repaint(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1"]);
    sign_in_and_load(&vm, &session, cx);

    let (ids, rows) = genre_rows(&[("1", "rusrap")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            // The read is the subscription: a notify on the ViewModel repaints
            // this probe, and nothing else does.
            let _ = vm.read(cx).genre_chips();
        }
    });

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));
    cx.run_until_parked();
    let after_first = renders.get();
    assert!(after_first > 1, "the first selection did not repaint");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));
    cx.run_until_parked();

    assert_eq!(
        renders.get(),
        after_first,
        "re-activating the active chip repainted the screen"
    );
}

/// The selection is state, so it survives leaving and coming back and a reload —
/// but a selection no hydrated row carries any more is an invisible filter over
/// a list that then looks empty, so it resets.
#[gpui::test]
pub(super) async fn the_selection_survives_a_reload_and_resets_when_nothing_carries_it(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);
    sign_in_and_load(&vm, &session, cx);

    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows.clone(), cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));

    // A reload: cleared, then loading, then the same library again. The
    // selection must be there at the end of it — and must not be cleared by the
    // empty intermediate states, which is the mistake a reset in the wrong place
    // makes.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), Some("rusrap"), "clearing dropped the selection");
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), Some("rusrap"));
        assert_eq!(vm.visible_ids().as_ref(), ["1".to_string()]);
    });

    // The last `rusrap` row is unliked: a library that no longer has the genre.
    let (ids, rows) = genre_rows(&[("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.genre(),
            None,
            "the screen stayed filtered by a genre no row carries"
        );
        assert_eq!(vm.visible_ids().as_ref(), ["2".to_string()]);
    });
}

/// A selected genre that has fallen below the cap is still drawn, in place of
/// the last chip: an active filter that is not on screen cannot be cleared.
#[gpui::test]
pub(super) async fn a_selected_genre_below_the_cap_stays_on_screen(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1"]);
    sign_in_and_load(&vm, &session, cx);

    let mut rows: Vec<(&str, &str)> = Vec::new();
    for (genre, count) in [
        ("electronics", 5),
        ("rusrap", 4),
        ("pop", 3),
        ("rock", 2),
        ("jazz", 1),
    ] {
        for _ in 0..count {
            rows.push((genre, genre));
        }
    }
    // Ids have to be unique, so they are indexed rather than named.
    let ids: Vec<String> = (0..rows.len()).map(|n| n.to_string()).collect();
    let rows: Vec<TrackSummary> = rows
        .iter()
        .zip(&ids)
        .map(|((_, genre), id)| TrackSummary {
            genre: Some((*genre).to_string()),
            ..track_with_id(id, Duration::from_secs(204))
        })
        .collect();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            chip_titles(vm),
            vec!["Электроника", "Русский рэп", "Поп", "Рок"],
            "the cap is not four"
        );
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(Some("jazz".to_string()), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            chip_titles(vm),
            vec!["Электроника", "Русский рэп", "Поп", "Джаз"],
            "the active chip is not on screen, so it cannot be cleared"
        );
    });
}

/// A catalogue that failed costs the chips and nothing else. The list, the
/// field and the hero are exactly what they would otherwise be, no notice names
/// it, and no retry is offered for it.
#[gpui::test]
pub(super) async fn a_failed_catalogue_leaves_the_rest_of_the_screen_intact(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);
    genres.fail();

    sign_in_and_load(&vm, &session, cx);
    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.genre_chips().is_empty(),
            "a chip was drawn with no title for it"
        );
        assert!(
            matches!(vm.library(), LibraryState::Loaded { .. }),
            "a failed catalogue failed the library"
        );
        assert_eq!(vm.notice(), None, "the catalogue's failure was reported");
        assert_eq!(vm.visible_rows().len(), 2, "the list lost rows");
    });

    // The next load of the screen tries again — and nothing else does.
    let asked = genres.asked();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();
    assert_eq!(
        genres.asked(),
        asked + 1,
        "a failed catalogue was never asked for again"
    );
}
