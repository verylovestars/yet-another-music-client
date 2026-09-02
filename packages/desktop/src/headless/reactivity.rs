use gpui::{AppContext as _, Global, TestAppContext};
use ymapi::PlaybackLimit;

use crate::viewmodel::{PlayerVm, SessionVm};

use super::support::{FakeBackend, account, probe_window, silent_engine};

// --- The claim the whole layering rests on ---------------------------------

use super::player::summary;

/// Reading an entity during `render` registers it as a dependency of the
/// window, so a later `cx.notify()` repaints the reading view with no
/// observation registered anywhere.
#[gpui::test]
pub(super) async fn reading_a_viewmodel_in_render_is_the_subscription(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| {
        let vm = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // `toggle_play` is a no-op with no track loaded — there would be nothing
        // to start — so the repaint being measured needs one.
        vm.update(cx, |vm, cx| {
            vm.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        vm
    });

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
pub(super) async fn mutating_without_notifying_does_not_repaint(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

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
pub(super) async fn globals_are_not_automatically_tracked(cx: &mut TestAppContext) {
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
pub(super) async fn a_global_wrapping_an_entity_keeps_auto_tracking(cx: &mut TestAppContext) {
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
