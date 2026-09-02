use gpui::{AppContext as _, TestAppContext};
use ymapi::{AccessToken, AccountSummary};

use crate::model::{Account, PreferencesStore};
use crate::viewmodel::{PreferencesVm, SessionVm};
use crate::views::{AccountAction, QualityControl, account_row, quality_control};

use super::support::{account, probe_window};

// --- Настройки --------------------------------------------------------------

/// A preference command must notify, or the screen that set it keeps drawing the
/// old value.
///
/// Every row on Настройки reads the store in `render`. That read is the whole
/// subscription: a command that mutated the value without `cx.notify()` would
/// leave the toggle it belongs to drawn in its previous position until something
/// else happened to repaint the window, which is the class of bug this asserts
/// against.
#[gpui::test]
pub(super) async fn preferences_command_notifies_observers(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).preferences().crossfade;
        }
    });

    let before = renders.get();
    cx.update(|_, cx| {
        vm.update(cx, |preferences, cx| preferences.set_crossfade(true, cx));
    });
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "a preference command did not repaint a view reading it"
    );
    cx.update(|_, cx| assert!(vm.read(cx).preferences().crossfade));
}

/// The Аккаунт row re-derives from the session, both ways.
///
/// Signing in must fill the row without leaving Настройки, and signing out must
/// return it to the guest form rather than leaving the previous account's name
/// and initials on screen — which is what a row that cached its values on the
/// view would do.
#[gpui::test]
pub(super) async fn settings_account_row_follows_session(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    // Guest: the placeholder portrait, and signing in is the offered action.
    let guest = cx.update(|cx| account_row(session.read(cx)));
    assert_eq!(guest.primary, "Гость");
    assert_eq!(guest.initials, None);
    assert_eq!(guest.action, AccountAction::SignIn);
    assert!(
        !guest.secondary.contains("30"),
        "the guest line states a preview length this screen cannot know: {}",
        guest.secondary
    );

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });

    let signed_in = cx.update(|cx| account_row(session.read(cx)));
    assert_eq!(signed_in.primary, "Ada");
    assert_eq!(signed_in.initials.as_deref(), Some("A"));
    assert_eq!(signed_in.secondary, "Плюс активен");
    assert_eq!(signed_in.action, AccountAction::SignOut);

    cx.update(|cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });

    let after = cx.update(|cx| account_row(session.read(cx)));
    assert_eq!(after, guest, "signing out left the account's row behind");
}

/// The quality row takes one of three forms, and re-derives on session change.
///
/// The three are not interchangeable: anonymous can resolve the gate by signing
/// in, an account without Plus cannot resolve it from this app at all, and only
/// the third may write the preference. Collapsing them into one disabled toggle
/// would tell a signed-out user their only option is to give up.
#[gpui::test]
pub(super) async fn settings_quality_row_gates_on_plus(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));
    let preferences = cx.update(|cx| cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())));

    let form = |cx: &mut TestAppContext| {
        cx.update(|cx| quality_control(session.read(cx), preferences.read(cx)))
    };

    assert_eq!(form(cx), QualityControl::SignIn);

    // An account without Plus: the gate is real and this app cannot open it.
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(
                Account::new(
                    AccountSummary {
                        display_name: Some("Ada".to_string()),
                        login: None,
                        has_plus: false,
                        service_available: true,
                    },
                    AccessToken::new("y0_AgAAAABtest"),
                ),
                cx,
            );
        });
    });
    assert_eq!(form(cx), QualityControl::Locked);

    // With Plus, the row reports the stored value.
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    assert_eq!(form(cx), QualityControl::Settable(true));

    cx.update(|cx| {
        preferences.update(cx, |preferences, cx| {
            preferences.set_high_quality(false, cx);
        });
    });
    assert_eq!(form(cx), QualityControl::Settable(false));

    // And signing out puts it back, with the stored value untouched.
    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    assert_eq!(form(cx), QualityControl::SignIn);
    cx.update(|cx| assert!(!preferences.read(cx).preferences().high_quality));
}
