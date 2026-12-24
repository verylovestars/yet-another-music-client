//! The app's non-secret preferences, and the plain file they live in.
//!
//! Framework-free by the model layer's rule: no `gpui` import, so every value
//! and every failure path here is exercisable in an ordinary `cargo test`.
//!
//! The keychain is deliberately *not* used. It holds credentials; putting "the
//! user prefers dark mode" behind an operating-system authorisation prompt is
//! both a usability defect and a category error. Nothing credential-bearing is
//! reachable from [`Preferences`] — it is four values, three of them booleans.

use std::fs;
use std::io::ErrorKind;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::ThemeMode;

/// The file name inside the app's configuration directory.
///
/// One file holds every preference. Two files would mean two load paths, two
/// corruption stories, and a user who changes the theme from one surface and a
/// playback preference from another ending up with two files that disagree.
///
/// `search-history.json` next door is not the case that warns against, and the
/// qualification belongs here rather than only in the other file: the two share
/// no field, so nothing between them can disagree; the history grows and is
/// rewritten on every committed query where these are four scalars; and a
/// truncated history write must cost the user their history and not their
/// theme.
const FILE_NAME: &str = "preferences.json";

/// The app's directory inside `dirs::config_dir()`.
///
/// The same reverse-DNS identifier the keychain entry is namespaced under
/// (`ya_music::storage`), minus the vendor segment: the configuration directory
/// belongs to the application, not to one service it talks to. On macOS this
/// resolves to `~/Library/Application Support/dev.lovestars.music`.
pub(super) const APP_DIR: &str = "dev.lovestars.music";

/// Everything the app remembers between launches that is not a credential.
///
/// `serde(default)` per field rather than `deny_unknown_fields`, so a file
/// written by a different version of the app still loads: a missing field takes
/// its default and an unfamiliar one is ignored. That is not a failure, and
/// treating it as one would reset every other value the user had set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// What the user picked in the Appearance control (§6).
    pub theme_mode: ThemeMode,
    /// `"Высокое качество звука"`. Drawn on (§6).
    pub high_quality: bool,
    /// `"Плавный переход между треками"`. Drawn off (§6).
    pub crossfade: bool,
    /// `"Продолжать в фоне"`. Drawn on (§6).
    pub background_playback: bool,
}

impl Default for Preferences {
    /// The state the design draws the Settings screen in (§6). These are a
    /// mock-up's choices rather than a product decision, and the change that
    /// adds audio output inherits them.
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            high_quality: true,
            crossfade: false,
            background_playback: true,
        }
    }
}

/// The preference file: where it is, how it is read, how it is written.
///
/// Both operations are blocking, so a caller on the main thread hands them to a
/// background executor. The store itself knows nothing about that — it is a
/// plain value that can be moved into any thread.
#[derive(Debug, Clone)]
pub struct PreferencesStore {
    /// `None` when the platform names no configuration directory. Loading then
    /// yields defaults and saving does nothing, which is the same outcome as an
    /// unreadable file and needs no separate handling anywhere else.
    path: Option<PathBuf>,
}

impl PreferencesStore {
    /// The real store: `dirs::config_dir()` + the app's directory + the file.
    #[must_use]
    pub fn new() -> Self {
        Self {
            path: dirs::config_dir().map(|dir| dir.join(APP_DIR).join(FILE_NAME)),
        }
    }

    /// A store at an explicit path, for a test that needs to control the file.
    #[cfg(test)]
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    /// A store with nowhere to write, which is what a platform that names no
    /// configuration directory gives.
    #[cfg(test)]
    #[must_use]
    pub fn nowhere() -> Self {
        Self { path: None }
    }

    /// The file this store reads and writes, when there is one.
    #[cfg(test)]
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Read the preferences, or the defaults.
    ///
    /// Every failure at every step — no configuration directory, missing file,
    /// unreadable file, truncated file, JSON that does not parse — yields
    /// [`Preferences::default`]. The file is not a source of truth strong enough
    /// to justify a crash, an error dialog, or an unpainted window, and a
    /// partial parse is never applied: `serde_json` either produces the whole
    /// value or none of it.
    #[must_use]
    pub fn load(&self) -> Preferences {
        self.path
            .as_deref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Write the preferences, best-effort.
    ///
    /// Returns whether the file now holds them, for a caller that wants to
    /// assert it. Nothing in the app branches on the answer: a preference that
    /// fails to persist costs the next launch, not this session, exactly as the
    /// keychain writer in `ya_music::storage` already treats a refused write.
    pub fn save(&self, preferences: &Preferences) -> bool {
        let Some(path) = self.path.as_deref() else {
            return false;
        };

        // The directory is ours and may not exist yet on a first run. An
        // `AlreadyExists` is the success case, not an error.
        if let Some(parent) = path.parent()
            && let Err(error) = fs::create_dir_all(parent)
            && error.kind() != ErrorKind::AlreadyExists
        {
            return false;
        }

        serde_json::to_string_pretty(preferences)
            .map(|text| fs::write(path, text).is_ok())
            .unwrap_or(false)
    }
}

impl Default for PreferencesStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path under the system temporary directory that no other test uses.
    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("music-preferences-{name}-{}", std::process::id()))
    }

    #[test]
    fn the_defaults_are_the_state_the_design_draws() {
        let preferences = Preferences::default();

        assert_eq!(preferences.theme_mode, ThemeMode::System);
        assert!(preferences.high_quality, "the design draws quality on");
        assert!(!preferences.crossfade, "the design draws crossfade off");
        assert!(
            preferences.background_playback,
            "the design draws background on"
        );
    }

    /// A round trip through the file, so the written form is one the reader
    /// accepts. A serialisation that could not be read back would look like a
    /// working save and lose every preference on the next launch.
    #[test]
    fn preferences_survive_a_round_trip_through_the_file() {
        let path = scratch("round-trip");
        let store = PreferencesStore::at(&path);

        let written = Preferences {
            theme_mode: ThemeMode::Dark,
            high_quality: false,
            crossfade: true,
            background_playback: false,
        };

        assert!(
            store.save(&written),
            "the scratch file could not be written"
        );
        assert_eq!(store.load(), written);

        fs::remove_file(&path).ok();
    }

    /// The four load failures the spec names, each yielding the defaults with no
    /// panic: no file, a file of nothing, a truncated document, and a document
    /// that parses as JSON but not as `Preferences`.
    #[test]
    fn every_load_failure_yields_the_defaults() {
        let path = scratch("bad-input");
        let store = PreferencesStore::at(&path);

        fs::remove_file(&path).ok();
        assert_eq!(store.load(), Preferences::default(), "missing file");

        for (case, contents) in [
            ("empty file", ""),
            ("truncated document", "{\"theme_mode\": \"dar"),
            ("not json at all", "theme_mode = dark"),
            ("wrong shape", "[1, 2, 3]"),
            ("wrong field type", "{\"high_quality\": \"yes\"}"),
            ("unknown theme mode", "{\"theme_mode\": \"sepia\"}"),
        ] {
            fs::write(&path, contents).expect("the scratch file is writable");
            assert_eq!(store.load(), Preferences::default(), "{case}");
        }

        fs::remove_file(&path).ok();
    }

    /// A field the file does not carry takes its default rather than failing the
    /// whole document, so a file written before a preference existed still
    /// carries the ones that did.
    #[test]
    fn a_missing_field_takes_its_default() {
        let path = scratch("partial");
        let store = PreferencesStore::at(&path);

        fs::write(&path, "{\"theme_mode\": \"dark\"}").expect("the scratch file is writable");

        let loaded = store.load();
        assert_eq!(loaded.theme_mode, ThemeMode::Dark);
        assert_eq!(loaded.high_quality, Preferences::default().high_quality);

        fs::remove_file(&path).ok();
    }

    /// A write that cannot land does not panic and does not claim to have
    /// landed. A directory is not a file, so this path is unwritable on every
    /// platform without needing a permission bit.
    #[test]
    fn an_unwritable_path_fails_without_panicking() {
        let path = scratch("unwritable-dir");
        fs::create_dir_all(&path).expect("the scratch directory is creatable");

        let store = PreferencesStore::at(&path);
        assert!(!store.save(&Preferences::default()));
        // And the failure is not observable as a change: nothing was applied.
        assert_eq!(store.load(), Preferences::default());

        fs::remove_dir_all(&path).ok();
    }

    /// A platform that names no configuration directory is the same story as an
    /// unwritable one, with no extra branch anywhere else in the app.
    #[test]
    fn a_store_with_nowhere_to_write_still_loads_defaults() {
        let store = PreferencesStore::nowhere();

        assert!(store.path().is_none());
        assert_eq!(store.load(), Preferences::default());
        assert!(!store.save(&Preferences::default()));
    }

    /// The theme mode is written under the name it already has everywhere else,
    /// so a file is readable by eye and a rename cannot silently split the two.
    #[test]
    fn the_theme_mode_is_stored_under_its_own_identifier() {
        for mode in ThemeMode::ALL.iter().copied() {
            let json = serde_json::to_string(&mode).expect("a mode serialises");
            assert_eq!(json, format!("\"{}\"", mode.id()));
        }
    }
}
