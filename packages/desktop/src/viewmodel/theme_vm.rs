use gpui::{App, Context, Entity, Global, WindowAppearance};
use ui::theme::Tokens;

use crate::model::{Appearance, ThemeMode};

/// The active theme, and the two commands that move it.
///
/// Read by the shell so a mode change repaints the whole window: GPUI repaints a
/// view tree, not a diff, which is exactly what the design's own Settings copy
/// says — `"GPUI перерисовывает окно целиком при смене"`.
#[derive(Debug)]
pub struct ThemeVm {
    mode: ThemeMode,
    /// The last appearance the operating system reported.
    ///
    /// Recorded whatever the mode is, so switching *to* `System` later resolves
    /// correctly with no window in hand.
    system: Appearance,
    appearance: Appearance,
}

impl ThemeVm {
    /// Starts in `System`, resolved against what the OS reports right now, so
    /// the first painted frame is already correct.
    pub fn new(system: Appearance, cx: &mut Context<Self>) -> Self {
        let mode = ThemeMode::default();
        let mut this = Self {
            mode,
            system,
            appearance: mode.resolve(system),
        };

        this.apply(cx);
        this
    }

    pub fn mode(&self) -> ThemeMode {
        self.mode
    }

    /// The resolved appearance.
    ///
    /// The headless tests exercise this; nothing in the shipped binary reads it
    /// until `settings-screen` renders against it. `expect` rather than `allow`
    /// so the lint fires again — and the attribute has to go — the moment it
    /// does.
    #[cfg_attr(not(test), expect(dead_code, reason = "consumed by settings-screen"))]
    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    /// The resolved palette. The same value `apply` publishes, so the shell can
    /// read it off the entity it is already subscribing to.
    pub fn tokens(&self) -> Tokens {
        if self.appearance.is_dark() {
            Tokens::dark()
        } else {
            Tokens::light()
        }
    }

    // --- Commands ---------------------------------------------------------

    /// Command: pick a mode.
    ///
    /// Notifies even when the resolved appearance is unchanged, because the
    /// user-facing mode itself is state a control renders.
    ///
    /// Defined here and called by the Settings segmented control, and once at
    /// startup to apply the stored mode.
    pub fn set_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }

        self.mode = mode;
        self.appearance = mode.resolve(self.system);
        self.apply(cx);
        cx.notify();
    }

    /// Command: the operating system's window appearance changed.
    ///
    /// Takes the appearance rather than a `Window`, so it is callable from a
    /// headless test. The vibrancy variants describe a translucent material this
    /// app does not use, so they resolve to their plain counterparts — mapping
    /// them anywhere else would leave the app light on a dark system.
    pub fn system_appearance_changed(&mut self, system: WindowAppearance, cx: &mut Context<Self>) {
        let system = match system {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
        };

        if self.system == system {
            return;
        }

        self.system = system;

        let resolved = self.mode.resolve(system);
        if self.appearance == resolved {
            // The mode is explicit, so nothing on screen changes. The new system
            // appearance is recorded for a later switch to `System`.
            return;
        }

        self.appearance = resolved;
        self.apply(cx);
        cx.notify();
    }

    /// Publish the resolved palette.
    ///
    /// The only place `ui::theme::publish_tokens` is called: the token global is
    /// not auto-tracked, so writing it anywhere that does not also notify would
    /// change colours with nothing scheduling a repaint.
    ///
    /// `gpui_component`'s own palette follows ours rather than the other way
    /// round; its `ThemeMode` has two variants and could not express `System`.
    fn apply(&mut self, cx: &mut App) {
        let tokens = self.tokens();
        ui::theme::publish_tokens(tokens, cx);

        gpui_component::Theme::change(
            if self.appearance.is_dark() {
                gpui_component::ThemeMode::Dark
            } else {
                gpui_component::ThemeMode::Light
            },
            None,
            cx,
        );

        // After `change`, not before: `change` re-applies the library's own
        // palette for the mode, and would put its default thumb back over ours.
        // The scrollbar is the library's element, so the design's thumb colours
        // (design §13) reach it only through the library's theme.
        let theme = gpui_component::Theme::global_mut(cx);
        theme.scrollbar = tokens.transparent;
        theme.scrollbar_thumb = tokens.scrollbar_thumb;
        theme.scrollbar_thumb_hover = tokens.scrollbar_thumb_hover;
    }
}

/// Discovery for the theme: a global that *wraps* the entity, the same rooting
/// strategy `SessionVm` uses. Reading the entity in `render` stays a real
/// subscription; the global only saves every intermediate view from forwarding
/// it down.
struct GlobalTheme(Entity<ThemeVm>);

impl Global for GlobalTheme {}

impl ThemeVm {
    /// Install the theme as the app-wide source of truth.
    pub fn set_global(theme: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalTheme(theme));
    }

    /// The app-wide theme. Panics if it was never installed, which would be a
    /// startup-order bug rather than anything a user can cause.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalTheme>().0.clone()
    }
}
