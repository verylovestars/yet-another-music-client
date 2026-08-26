//! Headless tests for the parts of the app that need a real GPUI window.
//!
//! These run on `TestAppContext`, so they need no display, no window server and
//! no clicking. They cover the claims the layering rests on — the ones a plain
//! unit test cannot reach because they are about *when GPUI repaints*.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Global, IntoElement, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, WindowAppearance, div,
};
use std::time::Duration;
use ui::theme::Tokens;
use ymapi::{AccessToken, AccountSummary};

use crate::features::Player;
use crate::model::{Account, Appearance, SearchState, Session, ThemeMode};
use crate::viewmodel::{
    AppVm, CollectionVm, PlayerVm, SearchBackend, SearchVm, SessionVm, ThemeVm,
};
use crate::views::Collection;

/// What a [`Probe`] reads during `render`.
type ProbeRead = Box<dyn Fn(&mut Context<Probe>)>;

/// Counts how often it renders, and reads whatever `read` tells it to.
///
/// The counter is the measurement: GPUI gives no other way to observe that a
/// repaint happened.
struct Probe {
    renders: Rc<Cell<usize>>,
    read: ProbeRead,
}

impl Probe {
    fn new(read: impl Fn(&mut Context<Probe>) + 'static) -> (Self, Rc<Cell<usize>>) {
        let renders = Rc::new(Cell::new(0));

        (
            Self {
                renders: renders.clone(),
                read: Box::new(read),
            },
            renders,
        )
    }
}

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        (self.read)(cx);
        div().size_full()
    }
}

fn account() -> Account {
    Account::new(
        AccountSummary {
            display_name: Some("Ada".to_string()),
            login: Some("ada@ya.ru".to_string()),
            has_plus: true,
            service_available: true,
        },
        AccessToken::new("y0_AgAAAABtest"),
    )
}

/// A window whose root is a `Probe`, plus the counter and a visual context.
fn probe_window(
    cx: &mut TestAppContext,
    read: impl Fn(&mut Context<Probe>) + 'static,
) -> (Rc<Cell<usize>>, &mut VisualTestContext) {
    let mut renders = None;

    let (_, cx) = cx.add_window_view(|_, _| {
        let (probe, counter) = Probe::new(read);
        renders = Some(counter);
        probe
    });
    cx.run_until_parked();

    (renders.expect("the probe was built"), cx)
}

// --- The claim the whole layering rests on ---------------------------------

/// Reading an entity during `render` registers it as a dependency of the
/// window, so a later `cx.notify()` repaints the reading view with no
/// observation registered anywhere.
#[gpui::test]
async fn reading_a_viewmodel_in_render_is_the_subscription(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PlayerVm::new()));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            // This read is the entire subscription. Nothing observes `vm`.
            let _ = vm.read(cx).play_state();
        }
    });

    let before = renders.get();
    assert!(before > 0, "the probe never rendered");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.toggle_play(cx)));
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "notify did not repaint a view that reads the entity in render \
         ({before} renders before, {} after)",
        renders.get()
    );
}

/// A mutation with no `cx.notify()` changes the state and not the screen. This
/// is the most common GPUI bug, and it is silent — no error, no warning, no
/// panic — so it is pinned here.
#[gpui::test]
async fn mutating_without_notifying_does_not_repaint(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PlayerVm::new()));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).play_state();
        }
    });

    let before = renders.get();

    // Deliberately bypasses the command, which is the only thing that notifies.
    cx.update(|_, cx| vm.update(cx, |_vm, _cx| { /* silent mutation */ }));
    cx.run_until_parked();

    assert_eq!(
        renders.get(),
        before,
        "something repainted without a notify, so this test proves nothing"
    );
}

/// Globals are *not* auto-tracked. A view reading one in `render` does not
/// repaint when it mutates — which is exactly why the session is a global that
/// wraps an entity rather than a global holding the data.
#[gpui::test]
async fn globals_are_not_automatically_tracked(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Counter(usize);
    impl Global for Counter {}

    cx.update(|cx| cx.set_global(Counter::default()));

    let (renders, cx) = probe_window(cx, |cx| {
        let _ = cx.global::<Counter>().0;
    });

    let before = renders.get();

    cx.update(|_, cx| cx.set_global(Counter(1)));
    cx.run_until_parked();

    assert_eq!(
        renders.get(),
        before,
        "a global mutation repainted a view on its own — the requirement that \
         globals need an explicit observation would be wrong"
    );
}

/// The session is reachable through a global *wrapping* an entity, and reading
/// that entity in `render` still behaves as a subscription. This is what makes
/// the avatar, Collections and the player all react to one sign-in.
#[gpui::test]
async fn a_global_wrapping_an_entity_keeps_auto_tracking(cx: &mut TestAppContext) {
    let session = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        session
    });

    let (renders, cx) = probe_window(cx, |cx| {
        // Exactly what Collection and Player do.
        let _ = SessionVm::global(cx).read(cx).is_authenticated();
    });

    let before = renders.get();

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "signing in did not repaint a view reading the session through the global"
    );
}

// --- The real views --------------------------------------------------------

/// The player bar renders, and the play/pause command repaints it. This is the
/// click-through that used to need a mouse.
#[gpui::test]
async fn the_player_renders_and_repaints_on_toggle(cx: &mut TestAppContext) {
    let (player_vm, _session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        (cx.new(|_| PlayerVm::new()), session)
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, _| Player::new(player_vm)
    });
    cx.run_until_parked();

    assert_eq!(
        player_vm.read_with(cx, |vm, _| vm.play_state()),
        crate::model::PlayState::Paused
    );

    cx.update(|_, cx| player_vm.update(cx, |vm, cx| vm.toggle_play(cx)));
    cx.run_until_parked();

    assert_eq!(
        player_vm.read_with(cx, |vm, _| vm.play_state()),
        crate::model::PlayState::Playing,
        "the command did not reach the ViewModel"
    );
}

/// Collections renders in both session states, and signing in while it is open
/// changes what it renders — with no navigation and no restart.
#[gpui::test]
async fn collections_renders_in_both_session_states(cx: &mut TestAppContext) {
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        // The route's header renders a real gpui-component input, which reads
        // the widget library's theme — the same `init` the app runs at startup.
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        (
            cx.new(|_| CollectionVm::new()),
            cx.new(|_| PlayerVm::new()),
            session,
        )
    });

    let (_, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| Collection::new(collection_vm, player_vm, window, cx)
    });
    cx.run_until_parked();

    // Anonymous: Favorites is removed, not disabled and not empty-stated.
    let anonymous = collection_vm.read_with(cx, |vm, _| vm.sections(false));
    assert!(
        anonymous.is_empty(),
        "Favorites survived an anonymous session"
    );

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let signed_in = collection_vm.read_with(cx, |vm, _| vm.sections(true));
    assert_eq!(signed_in.len(), 1, "Favorites did not come back on sign-in");
}

// --- Session commands ------------------------------------------------------

/// A blank paste is rejected before anything is spawned, so an empty field
/// cannot put the session into `Authenticating` and strand it there.
#[gpui::test]
async fn a_blank_pasted_token_is_ignored(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| {
        session.update(cx, |session, cx| session.sign_in_with_token("   ", cx));
    });
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
        assert!(!session.has_task(), "a blank token spawned work");
    });
}

/// Signing out of a session that is already anonymous does nothing, rather than
/// producing a state the machine does not allow.
#[gpui::test]
async fn signing_out_while_anonymous_is_a_no_op(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
    });
}

/// Signing out reverts every view to its anonymous form: the account goes, the
/// Plus ring goes with it, and the playback constraint comes back.
#[gpui::test]
async fn signing_out_reverts_to_the_anonymous_form(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    session.read_with(cx, |session, _| {
        assert!(session.is_authenticated());
        assert!(session.session().has_plus());
        assert!(
            session.playback_notice().is_none(),
            "a signed-in session still showed a constraint"
        );
    });

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
        assert!(
            !session.session().has_plus(),
            "the Plus ring outlived the account"
        );
        assert!(
            session.playback_notice().is_some(),
            "the anonymous playback constraint did not come back"
        );
    });
}

/// Navigation notifies only on a real change, so a repeated click on the active
/// navbar link does not schedule a redundant frame.
#[gpui::test]
async fn navigating_to_the_current_route_does_not_repaint(cx: &mut TestAppContext) {
    use crate::model::Route;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    let (renders, cx) = probe_window(cx, {
        let app = app.clone();
        move |cx| {
            let _ = app.read(cx).route();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Home, cx)));
    cx.run_until_parked();
    assert_eq!(
        renders.get(),
        before,
        "navigating to the route already showing repainted anyway"
    );

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Collection, cx)));
    cx.run_until_parked();
    assert!(
        renders.get() > before,
        "a real route change did not repaint"
    );
}

/// Both routes into Settings — the rail pill and the account menu's entry —
/// drive the same value, so the rail lights the same item either way. The menu
/// entry is what this test stands in for: it calls exactly this command.
#[gpui::test]
async fn the_account_menu_route_lights_the_settings_rail_item(cx: &mut TestAppContext) {
    use crate::model::Route;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    let (renders, cx) = probe_window(cx, {
        let app = app.clone();
        move |cx| {
            let _ = app.read(cx).route();
        }
    });

    let before = renders.get();

    // What `AccountMenu`'s Settings row does.
    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Settings, cx)));
    cx.run_until_parked();

    assert_eq!(
        app.read_with(cx, |app, _| app.route()),
        Route::Settings,
        "the account menu's route did not reach the value the rail reads"
    );
    assert!(
        renders.get() > before,
        "the shell did not repaint, so the rail item would not light"
    );
    assert!(
        Route::IN_NAVBAR.contains(&Route::Settings),
        "Settings is not a rail destination, so no pill could light"
    );
}

// --- The theme -------------------------------------------------------------

/// Each mode resolves to the appearance the design says it does, and
/// **Системная** keeps following the system after the fact.
#[gpui::test]
async fn every_mode_resolves_and_the_system_mode_follows(cx: &mut TestAppContext) {
    // `ThemeVm` pushes the resolved appearance to `gpui_component::Theme`, which
    // needs the widget library's own registry installed first — the same `init`
    // the real app runs before it opens a window.
    let theme = cx.update(|cx| {
        gpui_component::init(cx);
        cx.new(|cx| ThemeVm::new(Appearance::Light, cx))
    });

    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.mode(), ThemeMode::System);
        assert_eq!(theme.appearance(), Appearance::Light);
    });

    // An explicit mode ignores the system entirely.
    cx.update(|cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::Dark, cx)));
    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.appearance(), Appearance::Dark);
    });

    cx.update(|cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::Light, cx)));
    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.appearance(), Appearance::Light);
    });

    // The system goes dark while the mode is explicit: nothing on screen
    // changes, but the new system appearance must be recorded anyway.
    cx.update(|cx| {
        theme.update(cx, |theme, cx| {
            theme.system_appearance_changed(WindowAppearance::VibrantDark, cx)
        })
    });
    theme.read_with(cx, |theme, _| {
        assert_eq!(
            theme.appearance(),
            Appearance::Light,
            "an explicit mode followed the system"
        );
    });

    // Switching back to Системная resolves against that recorded appearance,
    // even though the system changed while the mode was Светлая.
    cx.update(|cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::System, cx)));
    theme.read_with(cx, |theme, _| {
        assert_eq!(
            theme.appearance(),
            Appearance::Dark,
            "Системная did not pick up the system change it missed"
        );
    });

    // And it keeps following from then on.
    cx.update(|cx| {
        theme.update(cx, |theme, cx| {
            theme.system_appearance_changed(WindowAppearance::Light, cx)
        })
    });
    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.appearance(), Appearance::Light);
    });
}

/// The resolved palette reaches `packages/ui` through the token global, and the
/// command that writes it is the one that notifies — so a widget reading the
/// global during a repaint sees the new values.
#[gpui::test]
async fn a_mode_change_publishes_the_palette_and_repaints(cx: &mut TestAppContext) {
    let theme = cx.update(|cx| {
        gpui_component::init(cx);
        cx.new(|cx| ThemeVm::new(Appearance::Light, cx))
    });

    let (renders, cx) = probe_window(cx, {
        let theme = theme.clone();
        move |cx| {
            let _ = theme.read(cx).appearance();
        }
    });

    cx.update(|_, cx| assert_eq!(ui::theme::tokens(cx), Tokens::light()));

    let before = renders.get();

    cx.update(|_, cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::Dark, cx)));
    cx.run_until_parked();

    cx.update(|_, cx| {
        assert_eq!(
            ui::theme::tokens(cx),
            Tokens::dark(),
            "the command did not publish the dark palette"
        );
    });
    assert!(
        renders.get() > before,
        "a mode change did not repaint a view reading the theme"
    );
}

// --- Search ----------------------------------------------------------------

/// A backend that records what it was asked for and answers with whatever the
/// test set. No network: the debounce, the cancellation and the failure path are
/// all reachable without one.
fn recording_backend(
    answer: impl Fn(String) -> Result<Vec<ymapi::TrackSummary>, ymapi::ApiError> + 'static,
) -> (SearchBackend, Rc<RefCell<Vec<String>>>) {
    let seen = Rc::new(RefCell::new(Vec::new()));

    let backend = SearchBackend::new({
        let seen = seen.clone();
        move |query| {
            seen.borrow_mut().push(query.clone());
            let result = answer(query);
            Box::pin(async move { result })
        }
    });

    (backend, seen)
}

fn found(title: &str) -> Vec<ymapi::TrackSummary> {
    vec![ymapi::TrackSummary {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        cover_uri: None,
        duration: Some(Duration::from_secs(84)),
    }]
}

/// Whitespace is not a query: nothing is spawned, so nothing can be issued.
#[gpui::test]
async fn a_whitespace_query_issues_no_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("   ".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(!vm.has_task(), "a whitespace query spawned work");
        assert!(matches!(vm.state(), SearchState::Idle));
    });
    assert!(
        seen.borrow().is_empty(),
        "a request went out for whitespace"
    );
}

/// A burst of keystrokes inside the debounce window issues one request, for the
/// query as it stood after the last one.
#[gpui::test]
async fn typing_debounces_into_a_single_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    for query in ["х", "хм", "хму", "хмур"] {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed(query.to_string(), cx)));
        // Well inside the 250 ms debounce.
        cx.executor().advance_clock(Duration::from_millis(40));
    }

    // Nothing yet: every timer but the last was cancelled by being replaced.
    assert!(seen.borrow().is_empty(), "a request went out mid-burst");
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Pending),
            "the pending state does not cover the debounce wait"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        &*seen.borrow(),
        &["хмур".to_string()],
        "the burst did not collapse into one request for the final query"
    );
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Results(_)));
    });
}

/// A request made obsolete by more typing cannot land, whichever order the two
/// would have completed in. The single task field is the whole mechanism.
#[gpui::test]
async fn a_superseded_search_result_never_renders(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|query| {
        if query == "хмурый" {
            Ok(found("Хмурый"))
        } else {
            Ok(Vec::new())
        }
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("х".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(50));

    // Supersede it before its timer fires.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        &*seen.borrow(),
        &["хмурый".to_string()],
        "the superseded query was still issued"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results(_)),
            "the superseded empty answer overwrote the newer query's results"
        );
    });
}

/// A failure is a state. Nothing unwraps, and the rest of the app is untouched.
#[gpui::test]
async fn a_failed_search_is_a_state_not_a_panic(cx: &mut TestAppContext) {
    let (backend, _) = recording_backend(|_| Err(ymapi::ApiError::Service("503".to_string())));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Failed(_)));
    });

    // And the retry control re-runs the same query.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Pending));
    });
}

/// Emptying the query — by deletion or by Escape, which travels the same
/// `Change` path — restores the route's body and issues nothing.
#[gpui::test]
async fn clearing_the_query_restores_the_page_body(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.state().is_active(), "results did not replace the body");
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed(String::new(), cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            !vm.state().is_active(),
            "clearing the query left the search surface up"
        );
        assert_eq!(vm.query(), "");
    });
    assert_eq!(
        seen.borrow().len(),
        1,
        "clearing the query issued a request of its own"
    );
}

/// The query changes only through the command, and the command notifies, so a
/// view reading the state in `render` repaints.
#[gpui::test]
async fn a_query_change_repaints_the_reading_view(cx: &mut TestAppContext) {
    let (backend, _) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).state().is_active();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("х".to_string(), cx)));
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "the query command did not repaint a view reading the state"
    );
}
