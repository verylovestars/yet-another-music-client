use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{AppContext as _, BackgroundExecutor, Entity, TestAppContext};
use std::time::Duration;
use ymapi::{AccessToken, ApiError, ContextRef, PlaylistSummary};

use crate::model::{PlaylistCell, PreferencesStore};
use crate::viewmodel::{
    AppVm, CREATE_FAILED, LibraryVm, LikeChanged, LikeRefused, PlayerVm, PlaylistCreateBackend,
    PlaylistCreateVm, PreferencesVm, SessionVm,
};

use super::support::{FakeBackend, Probe, account, silent_engine};

// --- The playlist screen ----------------------------------------------------

use super::library::{fake_playlist, library_vm, sign_in};
use super::likes::{liked_order, likes_vm};

/// Opening an entity from Home navigates and leaves the player alone.
///
/// The card stands for a playlist or an album, and playing one is decided on the
/// screen it opens — so the queue, the current track and the transport must be
/// exactly as they were.
#[gpui::test]
pub(super) async fn opening_a_recent_card_navigates_without_touching_the_player(
    cx: &mut TestAppContext,
) {
    use crate::model::Route;

    let (app, player) = cx.update(|cx| {
        // The player watches the session, so the global has to exist before one
        // is built — the same order `AppLayout::new` installs them in.
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let app = cx.new(|_| AppVm::new());
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        (app, player)
    });

    let context = ContextRef::Playlist {
        uid: 139954184,
        kind: 1632,
    };

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["1".to_string(), "2".to_string()].into(), 0, cx);
        });
    });
    let before = player.read_with(cx, |player, _| player.queue().len());

    cx.update(|cx| {
        app.update(cx, |app, cx| app.navigate(Route::Context(context), cx));
    });

    app.read_with(cx, |app, _| {
        assert_eq!(app.route(), Route::Context(context));
        assert_eq!(
            app.rail_route(),
            Route::Home,
            "the rail must keep lighting where the card was activated from"
        );
    });
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue().len(),
            before,
            "opening an entity changed the queue"
        );
    });
}

/// Two activations of one id, faster than a response: the second cancels the
/// first, so the final state is the last activation and not the last response to
/// arrive.
#[gpui::test]
pub(super) async fn two_activations_of_one_id_resolve_latest_wins(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    // Every request is refused, so a first attempt that survived cancellation
    // would revert the second one's state and the assertion would catch it.
    backend.refuse.set(true);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(vec!["1".to_string(), "2".to_string()], cx);
        });
    });

    // Unlike, then like again, before anything is polled.
    cx.update(|cx| {
        likes.update(cx, |likes, cx| likes.toggle("2", cx));
        likes.update(cx, |likes, cx| likes.toggle("2", cx));
    });

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("2"),
            "the last activation did not win"
        );
    });

    cx.run_until_parked();

    assert_eq!(
        backend.mutations(),
        [("2".to_string(), true)],
        "the cancelled first attempt still reached the service"
    );

    likes.read_with(cx, |likes, _| {
        // The second attempt was refused too, so "2" goes back to unliked — and
        // to the place it was in before *that* attempt, which is out of the set.
        assert!(
            !likes.liked().contains("2"),
            "the refusal of the surviving attempt was not applied"
        );
        assert_eq!(liked_order(likes), ["1"], "another id moved");
    });

    // A toggle on a different id is untouched by any of this.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("1", cx)));
    likes.read_with(cx, |likes, _| assert!(!likes.liked().contains("1")));
}

/// The two events are what Collection reacts to — it removes a row on a change
/// and puts it back on a refusal — so what they carry and when they arrive is
/// the contract, not an implementation detail.
///
/// One log rather than one collector per event, because the order is half the
/// claim: a refusal that arrived before the optimistic change would make
/// Collection put a row back it had not yet removed, and two separate lists can
/// never see that — each of them is in order with itself whatever the other did.
#[gpui::test]
pub(super) async fn the_toggle_announces_the_change_first_and_the_refusal_after(
    cx: &mut TestAppContext,
) {
    /// One entry in the log, in the order it was delivered.
    #[derive(Debug, PartialEq, Eq)]
    enum Announcement {
        Changed(String, bool),
        /// The id and the direction that was attempted and then rolled back.
        Refused(String, bool),
    }

    let (likes, session, backend) = likes_vm(cx);
    backend.refuse.set(true);

    let log: Rc<RefCell<Vec<Announcement>>> = Rc::new(RefCell::new(Vec::new()));

    // A listener entity, because a subscription needs an owner and dropping the
    // `Subscription` stops delivery with no error at all.
    let listener = cx.update(|cx| {
        let (probe, _) = Probe::new(|_| {});
        cx.new(|_| probe)
    });

    let subscriptions = cx.update(|cx| {
        let changed = log.clone();
        let refused = log.clone();

        listener.update(cx, |_, cx| {
            (
                cx.subscribe(&likes, move |_, _, event: &LikeChanged, _| {
                    changed
                        .borrow_mut()
                        .push(Announcement::Changed(event.id.clone(), event.liked));
                }),
                cx.subscribe(&likes, move |_, _, event: &LikeRefused, _| {
                    refused
                        .borrow_mut()
                        .push(Announcement::Refused(event.id.clone(), event.attempted));
                }),
            )
        })
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(vec!["1".to_string(), "2".to_string()], cx);
        });
        likes.update(cx, |likes, cx| likes.toggle("2", cx));
    });
    cx.run_until_parked();

    assert_eq!(
        log.borrow().as_slice(),
        [
            Announcement::Changed("2".to_string(), false),
            Announcement::Refused("2".to_string(), false),
        ],
        "the optimistic change and the refusal did not arrive in that order, or one of them \
         reported the wrong direction"
    );

    // An accepted toggle announces the change and nothing else.
    backend.refuse.set(false);
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    cx.run_until_parked();

    assert_eq!(
        log.borrow().as_slice(),
        [
            Announcement::Changed("2".to_string(), false),
            Announcement::Refused("2".to_string(), false),
            // Unliked again: the refusal above put "2" back, so this second
            // toggle is the same intent as the first — and this time it sticks.
            Announcement::Changed("2".to_string(), false),
        ],
        "an accepted toggle did not announce exactly one change, or reported a refusal"
    );

    drop(subscriptions);
}

// --- Creating a playlist ---------------------------------------------------

/// Two creations in flight resolve to their own cards. The token is what makes
/// that true: without it the second answer would settle whichever provisional
/// entry happened to be first.
#[gpui::test]
pub(super) async fn two_provisional_playlists_resolve_independently(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[], &[]);
    sign_in(&session, cx);
    cx.run_until_parked();

    let (first, second) = cx.update(|cx| {
        library.update(cx, |library, cx| {
            (
                library.insert_provisional_playlist("Вечер", cx),
                library.insert_provisional_playlist("Утро", cx),
            )
        })
    });

    assert_ne!(first, second, "two creations were handed one token");

    library.read_with(cx, |library, _| {
        // Newest first, at the head of the account's own playlists.
        assert_eq!(
            library
                .created_playlists()
                .iter()
                .map(PlaylistCell::title)
                .collect::<Vec<_>>(),
            vec!["Утро", "Вечер"]
        );
        assert!(
            library
                .created_playlists()
                .iter()
                .all(PlaylistCell::is_provisional)
        );
    });

    // The *second* one answers first, and settles its own card in place.
    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.resolve_provisional_playlist(second, Some(fake_playlist(1010)), cx);
        });
    });

    library.read_with(cx, |library, _| {
        let cells = library.created_playlists();

        assert_eq!(cells.len(), 2);
        assert!(
            !cells[0].is_provisional(),
            "the confirmed playlist did not replace its own entry"
        );
        assert_eq!(
            cells[0].title(),
            "playlist 1010",
            "the service's title is what the settled card draws"
        );
        assert!(
            cells[0].context().is_some(),
            "a settled card has an identity and is activatable"
        );
        assert_eq!(
            cells[1].title(),
            "Вечер",
            "the other creation's card was disturbed"
        );
        assert!(cells[1].is_provisional());
    });

    // A failure removes its card and leaves nothing behind.
    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.resolve_provisional_playlist(first, None, cx);
        });
    });

    library.read_with(cx, |library, _| {
        assert_eq!(library.created_playlists().len(), 1);
        assert!(!library.created_playlists()[0].is_provisional());
    });
}

/// A response that arrives after the account went away puts no card back.
#[gpui::test]
pub(super) async fn resolving_a_token_that_clear_already_dropped_does_nothing(
    cx: &mut TestAppContext,
) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[], &[]);
    sign_in(&session, cx);
    cx.run_until_parked();

    let id = cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.insert_provisional_playlist("Вечер", cx)
        })
    });

    cx.update(|cx| library.update(cx, |library, cx| library.clear(cx)));
    library.read_with(cx, |library, _| {
        assert!(
            library.created_playlists().is_empty(),
            "signing out left a card from the previous account on screen"
        );
    });

    // The in-flight creation answers now. It may not resurrect anything.
    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.resolve_provisional_playlist(id, Some(fake_playlist(1010)), cx);
        });
    });

    library.read_with(cx, |library, _| {
        assert!(
            library.created_playlists().is_empty(),
            "a response for the previous account drew a card"
        );
    });
}

/// The width a grid derives its column count from is a sum, not a guess.
/// Pinned against the constants it is the sum of, so moving any of them is a
/// failing test rather than a grid one card too wide.
#[gpui::test]
pub(super) async fn the_shell_chrome_width_is_the_sum_of_its_parts(_cx: &mut TestAppContext) {
    let chrome = ui::theme::SPACE_XS           // the shell's left padding
        + ui::theme::NAVBAR_WIDTH              // the rail
        + ui::theme::SPACE_S                   // rail to outlet
        + ui::theme::SPACE_S; // the shell's right padding

    assert_eq!(crate::SHELL_CHROME_WIDTH, chrome);

    // And what a body's content box is left with: the outlet's hairline border
    // on each side, and the body's own horizontal padding.
    let viewport = gpui::px(1100.);
    assert_eq!(
        crate::body_content_width(viewport),
        viewport - chrome - gpui::px(2.) - ui::BODY_PADDING_X * 2.
    );
}

/// The `Плейлисты` tab's copy says what it means, and never that the account
/// has no playlists when nothing was read.
#[gpui::test]
pub(super) async fn the_playlists_tab_never_reports_a_failure_as_an_empty_collection(
    _cx: &mut TestAppContext,
) {
    let copy = crate::views::collection_playlists_copy();

    let failed = copy
        .iter()
        .find(|line| line.starts_with("Не удалось загрузить"))
        .expect("the failure title is defined");
    assert!(
        !failed.contains("пока нет"),
        "the failure title reads as an empty collection: {failed}"
    );

    let empty = copy
        .iter()
        .find(|line| line.contains("пока нет"))
        .expect("the empty title is defined");
    assert!(
        !empty.contains("Не удалось"),
        "the empty title reads as a failure: {empty}"
    );

    // The provisional placeholder the tab used to draw is gone from it entirely.
    for line in copy {
        assert!(!line.contains("ещё не готов"), "{line}");
        assert!(!line.contains("появятся позже"), "{line}");
    }

    // The design's own strings, verbatim.
    assert!(copy.contains(&"Создать плейлист"));
    assert!(copy.contains(&"Соберите свою подборку"));
    assert!(copy.contains(&"Новый плейлист"));
    assert!(copy.contains(&"Название плейлиста"));
    assert!(copy.contains(&"Создать"));
    assert!(copy.contains(&"Отмена"));

    // And the retry belongs to the failure, which is the only state that offers
    // one.
    assert!(copy.contains(&crate::copy::RETRY));
}

/// The one line a failed creation states, on the surface that opened the dialog.
#[gpui::test]
pub(super) async fn the_create_failure_is_one_line_and_not_an_empty_collection(
    _cx: &mut TestAppContext,
) {
    assert_eq!(CREATE_FAILED, "Не удалось создать плейлист");
    assert!(!CREATE_FAILED.contains("пока нет"));
}

/// A creation whose answer the test decides, and whose timing it controls.
///
/// A seam rather than the live client, and emphatically so: this is the app's
/// first write, and a suite that reached the service would leave real playlists
/// on a real account behind.
pub(super) struct FakeCreate {
    /// Titles asked for, in order — the "exactly one request" assertion.
    pub(super) asked: RefCell<Vec<String>>,
    refuse: Cell<bool>,
    pub(super) delay: Cell<Option<Duration>>,
    pub(super) executor: BackgroundExecutor,
}

impl FakeCreate {
    pub(super) fn new(executor: BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            asked: RefCell::new(Vec::new()),
            refuse: Cell::new(false),
            delay: Cell::new(None),
            executor,
        })
    }
}

impl PlaylistCreateBackend for FakeCreate {
    fn create(
        &self,
        _token: AccessToken,
        title: String,
    ) -> Pin<Box<dyn Future<Output = Result<PlaylistSummary, ApiError>>>> {
        self.asked.borrow_mut().push(title.clone());

        let refuse = self.refuse.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                return Err(ApiError::Service("refused".to_string()));
            }

            Ok(PlaylistSummary {
                context: ContextRef::Playlist { uid: 7, kind: 1010 },
                title,
                cover_uri: None,
                owner_name: None,
                track_count: Some(0),
            })
        })
    }
}

/// `LibraryVm` and `PlaylistCreateVm` wired together over fakes, with both
/// globals installed — the create command reaches the library through the
/// global, so the test has to install it the way the shell does.
pub(super) fn create_vm(
    cx: &mut TestAppContext,
) -> (
    Entity<PlaylistCreateVm>,
    Entity<LibraryVm>,
    Entity<SessionVm>,
    Rc<FakeCreate>,
) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[], &[]);

    let executor = cx.executor();
    let create_backend = FakeCreate::new(executor);
    let create = cx.update(|cx| {
        let create = cx.new(|_| PlaylistCreateVm::new(create_backend.clone()));
        PlaylistCreateVm::set_global(create.clone(), cx);
        create
    });

    sign_in(&session, cx);
    cx.run_until_parked();

    (create, library, session, create_backend)
}

/// The provisional card is on screen in the same frame the dialog closes, and
/// the success replaces it in place.
#[gpui::test]
pub(super) async fn a_confirmed_title_becomes_a_card_before_the_service_answers(
    cx: &mut TestAppContext,
) {
    let (create, library, _session, backend) = create_vm(cx);
    backend.delay.set(Some(Duration::from_millis(50)));

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            assert!(create.open(cx));
            // Surrounding whitespace is not part of the name.
            create.create("  Вечер  ", cx);
        });
    });

    // Before the answer: the dialog is closed and the card is already there.
    create.read_with(cx, |create, _| {
        assert!(
            !create.is_open(),
            "the dialog did not close with the confirm"
        );
        assert_eq!(create.notice(), None);
    });
    library.read_with(cx, |library, _| {
        let cells = library.created_playlists();

        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].title(), "Вечер", "the title was not trimmed");
        assert!(cells[0].is_provisional());
        assert!(
            cells[0].context().is_none(),
            "a card with no identity must not be activatable"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();

    assert_eq!(
        backend.asked.borrow().as_slice(),
        &["Вечер".to_string()],
        "exactly one request, carrying the trimmed title"
    );
    library.read_with(cx, |library, _| {
        let cells = library.created_playlists();

        assert_eq!(cells.len(), 1, "the grid reordered around the settled card");
        assert!(!cells[0].is_provisional());
        assert!(
            cells[0].context().is_some(),
            "it did not become activatable"
        );
    });
    create.read_with(cx, |create, _| {
        assert_eq!(create.notice(), None);
        assert_eq!(
            create.kept_title(),
            "",
            "the next opening of the dialog must start empty after a success"
        );
    });
}

/// A failure removes the card, states one line, and keeps the typed title so a
/// retry does not require retyping it.
#[gpui::test]
pub(super) async fn a_failed_creation_removes_the_card_and_keeps_the_title(
    cx: &mut TestAppContext,
) {
    let (create, library, _session, backend) = create_vm(cx);
    backend.refuse.set(true);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.create("Вечер", cx);
        });
    });
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert!(
            library.created_playlists().is_empty(),
            "a playlist that does not exist was left on screen"
        );
    });
    create.read_with(cx, |create, _| {
        assert_eq!(create.notice(), Some(CREATE_FAILED));
        assert_eq!(
            create.kept_title(),
            "Вечер",
            "the typed title did not survive for the retry"
        );
    });

    // Nothing retries by itself.
    assert_eq!(backend.asked.borrow().len(), 1);

    // And a retry that succeeds clears the line and the kept title.
    backend.refuse.set(false);
    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.create("Вечер", cx);
        });
    });
    cx.run_until_parked();

    create.read_with(cx, |create, _| {
        assert_eq!(create.notice(), None, "the line outlived the failure");
        assert_eq!(create.kept_title(), "");
    });
    assert_eq!(backend.asked.borrow().len(), 2);
}

/// A blank title issues nothing and reports nothing: the user has not finished,
/// rather than done something wrong. This is the keyboard path — the confirm
/// action is not drawn at all in this state.
#[gpui::test]
pub(super) async fn a_blank_title_issues_no_request_and_reports_no_failure(
    cx: &mut TestAppContext,
) {
    let (create, library, _session, backend) = create_vm(cx);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.create("   ", cx);
        });
    });
    cx.run_until_parked();

    assert!(backend.asked.borrow().is_empty(), "a blank title was sent");
    create.read_with(cx, |create, _| {
        assert!(create.is_open(), "the dialog closed on a blank confirm");
        assert_eq!(create.notice(), None, "a failure was reported");
    });
    library.read_with(cx, |library, _| {
        assert!(library.created_playlists().is_empty());
    });
}

/// At most one dialog, and a second activation does not disturb the first.
#[gpui::test]
pub(super) async fn a_second_activation_opens_no_second_dialog(cx: &mut TestAppContext) {
    let (create, _library, _session, _backend) = create_vm(cx);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            assert!(create.open(cx), "the first activation did not open one");
            assert!(
                !create.open(cx),
                "a second activation opened a second dialog"
            );
        });
    });
}

/// Cancelling issues nothing and leaves no card behind. Every way out is the
/// same way out, so there is one command for all three.
#[gpui::test]
pub(super) async fn cancelling_creates_nothing(cx: &mut TestAppContext) {
    let (create, library, _session, backend) = create_vm(cx);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.cancel(cx);
        });
    });
    cx.run_until_parked();

    assert!(backend.asked.borrow().is_empty());
    create.read_with(cx, |create, _| assert!(!create.is_open()));
    library.read_with(cx, |library, _| {
        assert!(library.created_playlists().is_empty());
    });
}
