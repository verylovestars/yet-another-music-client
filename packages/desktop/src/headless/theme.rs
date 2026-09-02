use gpui::{AppContext as _, TestAppContext, WindowAppearance};
use ui::theme::Tokens;

use crate::model::{Appearance, ThemeMode};
use crate::viewmodel::ThemeVm;

use super::support::probe_window;

// --- The theme -------------------------------------------------------------

/// Each mode resolves to the appearance the design says it does, and
/// **Системная** keeps following the system after the fact.
#[gpui::test]
pub(super) async fn every_mode_resolves_and_the_system_mode_follows(cx: &mut TestAppContext) {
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
pub(super) async fn a_mode_change_publishes_the_palette_and_repaints(cx: &mut TestAppContext) {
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
