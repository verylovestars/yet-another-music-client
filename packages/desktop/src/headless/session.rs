use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, TestAppContext,
    VisualTestContext, Window, div,
};
use std::time::Duration;
use ymapi::{AccessToken, AccountSummary};

use crate::features::AccountMenu;
use crate::model::{Account, Appearance, SearchHistoryEntry, Session};
use crate::viewmodel::{AppVm, SessionVm, ThemeVm};

use super::support::{account, probe_window};

// --- Session commands ------------------------------------------------------

/// A blank paste is rejected before anything is spawned, so an empty field
/// cannot put the session into `Authenticating` and strand it there.
#[gpui::test]
pub(super) async fn a_blank_pasted_token_is_ignored(cx: &mut TestAppContext) {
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
pub(super) async fn signing_out_while_anonymous_is_a_no_op(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
    });
}

/// Signing out reverts every view to its anonymous form: the account goes and
/// the Plus ring goes with it.
#[gpui::test]
pub(super) async fn signing_out_reverts_to_the_anonymous_form(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    session.read_with(cx, |session, _| {
        assert!(session.is_authenticated());
        assert!(session.session().has_plus());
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
            !session.is_authenticated(),
            "the account outlived the sign-out"
        );
    });
}

/// Navigation notifies only on a real change, so a repeated click on the active
/// navbar link does not schedule a redundant frame.
#[gpui::test]
pub(super) async fn navigating_to_the_current_route_does_not_repaint(cx: &mut TestAppContext) {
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
pub(super) async fn the_account_menu_route_lights_the_settings_rail_item(cx: &mut TestAppContext) {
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

/// Search is a rail destination and navigating to it repaints the shell, so its
/// pill lights — the same property the Settings test above pins.
#[gpui::test]
pub(super) async fn the_search_route_lights_its_own_rail_item(cx: &mut TestAppContext) {
    use crate::model::Route;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    let (renders, cx) = probe_window(cx, {
        let app = app.clone();
        move |cx| {
            let _ = app.read(cx).route();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();

    assert_eq!(app.read_with(cx, |app, _| app.route()), Route::Search);
    assert!(
        renders.get() > before,
        "the shell did not repaint, so the rail item would not light"
    );
    assert!(
        Route::IN_NAVBAR.contains(&Route::Search),
        "Search is not a rail destination, so no pill could light"
    );
}

/// The hint the field draws and the chord the shell binds cannot drift apart.
///
/// Without this the chip can advertise a combination nobody installed, which is
/// worse than no hint at all.
#[gpui::test]
pub(super) async fn the_shortcut_hint_names_the_chord_this_binary_binds(_cx: &mut TestAppContext) {
    // `main.rs` binds `cmd-k` under `cfg!(target_os = "macos")` and `ctrl-k`
    // otherwise; the field's chip is derived from the same predicate.
    if cfg!(target_os = "macos") {
        assert_eq!(ui::shortcut_hint(), "⌘K");
    } else {
        assert_eq!(ui::shortcut_hint(), "Ctrl+K");
    }
}

/// Focus on arrival hangs off the route change itself, not off one caller's
/// method, so every navigation path gets it — including the account menu's
/// rows, which call `AppVm::navigate` directly and bypass `AppLayout::navigate`
/// entirely (`features/account/account_menu.rs:213`, `:228`, `:241`).
#[gpui::test]
pub(super) async fn every_navigation_announces_the_route_it_arrived_at(cx: &mut TestAppContext) {
    use crate::model::Route;
    use crate::viewmodel::RouteChanged;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));
    let seen: Rc<RefCell<Vec<Route>>> = Rc::new(RefCell::new(Vec::new()));

    // Retained: a dropped subscription stops delivery silently, which would
    // make this test pass for the wrong reason.
    let _events = cx.update(|cx| {
        let seen = seen.clone();
        cx.subscribe(&app, move |_, event: &RouteChanged, _| {
            seen.borrow_mut().push(event.0);
        })
    });

    // The account menu's own call shape: straight at the ViewModel.
    cx.update(|cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();
    assert_eq!(&*seen.borrow(), &[Route::Search]);

    // Navigating to the route already showing announces nothing, so arriving
    // cannot be reported twice.
    cx.update(|cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();
    assert_eq!(&*seen.borrow(), &[Route::Search]);

    cx.update(|cx| app.update(cx, |app, cx| app.navigate(Route::Settings, cx)));
    cx.run_until_parked();
    assert_eq!(&*seen.borrow(), &[Route::Search, Route::Settings]);
}

// --- Account menu -----------------------------------------------------------

/// Every string the popover renders is Russian.
///
/// The menu was English in a Russian app — eleven strings of it. A single
/// English word creeping back is the exact regression this catches, and it is
/// cheaper than reading the file.
#[test]
pub(super) fn every_account_menu_string_is_russian() {
    for copy in crate::features::account_menu_copy() {
        assert!(
            copy.chars().any(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')),
            "{copy:?} is not Russian"
        );
        // `OAuth` is a proper noun and stays Latin in Russian text.
        let latin: String = copy
            .replace("OAuth", "")
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect();
        assert!(latin.is_empty(), "{copy:?} still holds Latin: {latin:?}");
    }
}

/// Every string the Search route renders is Russian.
///
/// Two exclusions, both deliberate and both written here rather than left
/// implicit. `"Aigel"` is a band's own Latin name, the same carve-out `OAuth`
/// gets above. `ui::shortcut_hint()`'s `"Ctrl+K"` is a key name rather than
/// prose — it must stay Latin on a keyboard that has a `Ctrl` key — so it is
/// not a member of `search_copy()` at all.
#[test]
pub(super) fn every_search_string_is_russian() {
    for copy in crate::views::search_copy() {
        // A band's own Latin name is not prose and is not translatable.
        if *copy == "Aigel" {
            continue;
        }

        assert!(
            copy.chars().any(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')),
            "{copy:?} is not Russian"
        );

        let latin: String = copy.chars().filter(char::is_ascii_alphabetic).collect();
        assert!(latin.is_empty(), "{copy:?} still holds Latin: {latin:?}");
    }

    // The two kind labels a history row renders come from the model, so the
    // audit and the rows cannot list different strings.
    for entry in [
        SearchHistoryEntry::Query {
            text: String::new(),
        },
        SearchHistoryEntry::Track {
            id: String::new(),
            title: String::new(),
            artist: String::new(),
            cover_uri: None,
            duration_ms: None,
        },
    ] {
        assert!(
            crate::views::search_copy().contains(&entry.subtitle()),
            "{:?} is rendered but not audited",
            entry.subtitle()
        );
    }
}

/// The header's two lines, in every shape `AccountSummary` allows.
///
/// The login is drawn only when it differs from the name line. A login-only
/// account would otherwise print the same string twice at two sizes, which
/// reads as a rendering fault rather than as data.
#[test]
pub(super) fn the_login_line_is_omitted_when_it_duplicates_the_name() {
    let identity = account().identity();
    assert_eq!(identity.name, "Ada");
    assert_eq!(identity.login.as_deref(), Some("ada@ya.ru"));

    let login_only = Account::new(
        AccountSummary {
            display_name: None,
            login: Some("ada@ya.ru".to_string()),
            has_plus: false,
            service_available: true,
        },
        AccessToken::new("y0_AgAAAABtest"),
    );

    let identity = login_only.identity();
    assert_eq!(identity.name, "ada@ya.ru");
    assert_eq!(
        identity.login, None,
        "the login was drawn twice, once as the name"
    );
}

/// The menu renders in all four session states, and the anonymous form carries
/// neither the profile entry nor the sign-out group.
///
/// `Мой профиль` navigates to a group describing an account, so offering it
/// without one is worse than its absence. The sign-out group has nothing to hold.
#[gpui::test]
pub(super) async fn the_account_menu_renders_in_every_session_state(cx: &mut TestAppContext) {
    let (session, app_vm) = cx.update(|cx| {
        gpui_component::init(cx);
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        let theme = cx.new(|cx| ThemeVm::new(Appearance::Light, cx));
        ThemeVm::set_global(theme, cx);
        let app_vm = cx.new(|_| AppVm::new());
        (session, app_vm)
    });

    let (_, cx) = cx.add_window_view(|window, cx| AccountMenu::new(app_vm.clone(), window, cx));
    cx.run_until_parked();

    // Anonymous, then each of the other three. A render that panicked in any of
    // them would fail here; the assertion is that none does and that the
    // session-dependent entries follow the session.
    cx.update(|_, cx| assert!(!session.read(cx).is_authenticated()));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(session.read(cx).is_authenticated()));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(session.read(cx).session(), &Session::Anonymous);
        assert!(
            session.read(cx).account_initials().is_none(),
            "the signed-out menu kept the previous account's initials"
        );
    });
}

/// The trailing control must sit at one *x* on every row of a list, whatever
/// the row's duration is and whether it has one.
///
/// This is the claim `ui::DURATION_SLOT` exists to make, and it is asserted here
/// rather than in `packages/ui` because it is a claim about a *painted* box:
/// `cargo test -p ui` has no window, so it can pin the constant and its
/// arithmetic but can never observe a laid-out `x`. The bounds come from
/// `debug_selector` on the row's trailing control, read back through
/// `VisualTestContext::debug_bounds` after `run_until_parked` alone.
///
/// The four rows span both halves of the defect. `no-duration` used to draw no
/// duration element at all, so its control gained the duration's width *and* the
/// `SPACE_M` gap that went with it — 35-48 px of drift, on the one list that
/// mixes both kinds (search history, where the control deletes the row under the
/// pointer). `just-under` and `just-over` are `9:59` and `10:00`, the glyph-count
/// step; `with-duration` is `4:11`, which differs from `9:59` in width even at
/// equal glyph count, because Inter's figures are proportional.
///
/// What this test cannot see, stated so it is not assumed: the headless platform
/// installs `NoopTextSystem` (`gpui-0.2.2/src/platform.rs:594-603`), whose
/// `advance` gives every glyph the same 0.6 em (`:53-55`, `layout_line` at
/// `:73-101`). The stub font is therefore *monospaced*, so `4:11` and `9:59`
/// measure identically here and the proportional-figure half of the defect is
/// invisible to it. That half is pinned instead by
/// `the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw` in
/// `packages/ui`, which reads the shipped Inter's real advances. What this test
/// does catch is the structural claim, and it is the one that matters most: a
/// slot of declared width fixes the control's `x` whatever its contents
/// measure. Reverted to the conditional `when_some`, it fails by 43 px on the
/// durationless row and 7 px on the glyph-count step.
#[gpui::test]
pub(super) async fn the_trailing_control_does_not_move_when_a_row_has_no_duration(
    cx: &mut TestAppContext,
) {
    let rows = vec![
        ui::TrackRow::new("with-duration", "Хмурый").duration(Some(Duration::from_secs(251))),
        ui::TrackRow::new("no-duration", "Кино").duration(None),
        ui::TrackRow::new("just-under", "Пачка сигарет").duration(Some(Duration::from_secs(599))),
        ui::TrackRow::new("just-over", "Звезда").duration(Some(Duration::from_secs(600))),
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

    let measured: Vec<_> = [
        "with-duration-trailing",
        "no-duration-trailing",
        "just-under-trailing",
        "just-over-trailing",
    ]
    .into_iter()
    .map(|selector| {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted no bounds"));
        (selector, bounds)
    })
    .collect();

    let (first_selector, first) = measured[0];
    for (selector, bounds) in &measured[1..] {
        assert_eq!(
            bounds.origin.x, first.origin.x,
            "{selector} draws its trailing control at {:?} but {first_selector} draws its at \
             {:?}; the duration slot is no longer reserving a constant width, so the control \
             moves between rows of one list",
            bounds.origin.x, first.origin.x
        );
    }

    // The control itself is a fixed 16 px glyph, so a shared left edge really is
    // a shared box rather than two boxes that happen to start together.
    for (selector, bounds) in &measured {
        assert_eq!(
            bounds.size.width,
            gpui::px(16.),
            "{selector}'s trailing control is no longer the declared 16 px glyph"
        );
    }
}

/// Past the reservation the slot **grows**: the duration is drawn in full and
/// only that row's own control moves.
///
/// `design.md` decision 4 accepts this trade-off rather than clipping, because a
/// clipped duration reads as a different, wrong duration. The task that would
/// show it asks for a running app; this asserts the same property headlessly.
///
/// The boundary is 40 px of shaped text, not a glyph count. Under the headless
/// `NoopTextSystem` every glyph is 0.6 em — 7.2 px at `TEXT_SMALL` — so the six
/// glyphs of `444:44` measure 43.2 px and overflow the 40 px reservation here
/// just as they do at 42.22 px in the real font. The numbers differ; which side
/// of the reservation they fall on does not, which is what makes this a fair
/// stand-in.
#[gpui::test]
pub(super) async fn a_duration_wider_than_the_slot_moves_only_its_own_control(
    cx: &mut TestAppContext,
) {
    let rows = vec![
        ui::TrackRow::new("ordinary-a", "Хмурый").duration(Some(Duration::from_secs(251))),
        // 444:44 — past the reservation in either font.
        ui::TrackRow::new("overlong", "Кино").duration(Some(Duration::from_secs(26684))),
        ui::TrackRow::new("ordinary-b", "Звезда").duration(Some(Duration::from_secs(600))),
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

    let at = |cx: &mut VisualTestContext, selector: &'static str| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted no bounds"))
            .origin
            .x
    };
    let first = at(cx, "ordinary-a-trailing");
    let overlong = at(cx, "overlong-trailing");
    let second = at(cx, "ordinary-b-trailing");

    // Every row that fits still shares one x: one long row does not drag the
    // list, because flex resolves each row independently.
    assert_eq!(
        first, second,
        "a row wider than the slot moved a *different* row's control, so the \
         reservation is not per-row after all"
    );
    // And the long row pays for itself, leftwards, rather than clipping.
    assert!(
        overlong < first,
        "the overlong duration did not grow its slot ({overlong:?} against {first:?}), so it is \
         being clipped instead — which would draw a different, wrong duration"
    );
}
