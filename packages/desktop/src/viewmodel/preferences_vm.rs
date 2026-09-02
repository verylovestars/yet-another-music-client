use gpui::{App, Context, Entity, Global, Task};

use crate::model::{Preferences, PreferencesStore, ThemeMode};

/// The preferences in effect, and the four commands that move them.
///
/// Read by the Settings screen, which is what makes flipping a toggle repaint
/// the row. The stored copy is the observable one: a command mutates it, notifies
/// in the same method, and only then hands the write to a background thread — so
/// the screen never waits on a file and a file that will not take the value
/// costs the next launch rather than this session.
pub struct PreferencesVm {
    preferences: Preferences,
    store: PreferencesStore,
    /// Held so the write is not cancelled: dropping a `Task` cancels it
    /// immediately. Reassigning cancels a previous write, which is the correct
    /// behaviour for a whole-file save — the later one carries the earlier one's
    /// value anyway.
    save: Option<Task<()>>,
}

impl PreferencesVm {
    /// Read the stored preferences and hold them.
    ///
    /// The read is blocking and happens here, on the main thread, before the
    /// window exists — which is the one moment in the app's life when a blocking
    /// file read cannot delay a frame, because no frame has been scheduled. The
    /// alternative the design sketches, a background read applied through a
    /// foreground task, would paint one frame in the default theme and then
    /// repaint in the stored one: a visible flash on every launch of anyone who
    /// chose `Тёмная`. Same reason `AppLayout` resolves the system appearance
    /// from the window before the first frame instead of after it.
    ///
    /// Every failure yields the defaults, so there is no error state to hold and
    /// nothing to surface.
    pub fn new(store: PreferencesStore) -> Self {
        Self {
            preferences: store.load(),
            store,
            save: None,
        }
    }

    #[must_use]
    pub fn preferences(&self) -> Preferences {
        self.preferences
    }

    // --- Commands ---------------------------------------------------------

    /// Command: remember the theme mode the user picked.
    ///
    /// The live theme belongs to [`crate::viewmodel::ThemeVm`]; this records the
    /// choice so the next launch opens in it. Both are named commands called
    /// from the same view handler, because one file must hold the mode and one
    /// entity must resolve it.
    pub fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if self.preferences.theme_mode == mode {
            return;
        }

        self.preferences.theme_mode = mode;
        cx.notify();
        self.persist(cx);
    }

    /// Command: `"Высокое качество звука"`.
    ///
    /// Records the preference. `PlayerVm` reads it, with the session's
    /// entitlement, when it resolves the next stream; nothing already playing
    /// is touched.
    pub fn set_high_quality(&mut self, high_quality: bool, cx: &mut Context<Self>) {
        if self.preferences.high_quality == high_quality {
            return;
        }

        self.preferences.high_quality = high_quality;
        cx.notify();
        self.persist(cx);
    }

    /// Command: `"Плавный переход между треками"`.
    ///
    /// Records the preference. `PlayerVm` reads it on every position tick and
    /// hands the queue over early when the track is near its end.
    pub fn set_crossfade(&mut self, crossfade: bool, cx: &mut Context<Self>) {
        if self.preferences.crossfade == crossfade {
            return;
        }

        self.preferences.crossfade = crossfade;
        cx.notify();
        self.persist(cx);
    }

    /// Command: `"Продолжать в фоне"`.
    ///
    /// Records the preference. The shell reads it when the last window closes
    /// and decides between quitting and keeping the process for the sound.
    pub fn set_background_playback(&mut self, background: bool, cx: &mut Context<Self>) {
        if self.preferences.background_playback == background {
            return;
        }

        self.preferences.background_playback = background;
        cx.notify();
        self.persist(cx);
    }

    /// Hand the whole file to a background thread.
    ///
    /// Called only from a command that has already mutated and notified, so the
    /// value is applied for this session whatever the write does. A background
    /// spawn receives no context at all, which is what makes it structurally
    /// incapable of touching an entity — and nothing here needs to, because
    /// there is no result to apply and no failure to record.
    fn persist(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let preferences = self.preferences;

        self.save = Some(cx.spawn(async move |_, cx| {
            cx.background_executor()
                .spawn(async move {
                    store.save(&preferences);
                })
                .await;
        }));
    }
}

/// Discovery for the preferences: a global that *wraps* the entity, the same
/// rooting strategy `SessionVm` and `ThemeVm` use. Reading the entity in `render`
/// stays a real subscription; the global only saves every intermediate view from
/// forwarding it down.
struct GlobalPreferences(Entity<PreferencesVm>);

impl Global for GlobalPreferences {}

impl PreferencesVm {
    /// Install the preferences as the app-wide source of truth.
    pub fn set_global(preferences: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalPreferences(preferences));
    }

    /// The app-wide preferences. Panics if they were never installed, which
    /// would be a startup-order bug rather than anything a user can cause.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalPreferences>().0.clone()
    }
}
