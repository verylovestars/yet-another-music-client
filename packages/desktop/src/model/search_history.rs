//! What the Search route remembers between launches, and the plain file it
//! lives in.
//!
//! Framework-free by the model layer's rule: no `gpui` import, so the cap, the
//! de-duplication and every failure path here are exercisable in an ordinary
//! `cargo test`.

use std::fs;
use std::io::ErrorKind;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::preferences::APP_DIR;

/// The file name inside the app's configuration directory.
///
/// Its own file, not a field in `preferences.json` — see the rationale there
/// for why that is not the "two files that disagree" case it warns about.
const FILE_NAME: &str = "search-history.json";

/// One thing the user committed to on the Search route.
///
/// Two kinds because two are reachable: a query the user pressed Enter on, and
/// a track they activated. A `Track` stores the whole summary rather than an id
/// because a history row must render and be playable with no network round
/// trip, and `duration_ms` rather than a `Duration` keeps the file plain serde
/// with no custom representation to agree on.
///
/// `serde(default)` per field, following the rationale at [`super::Preferences`]:
/// a file written by a different version of the app still loads, a missing
/// field takes its default and an unfamiliar one is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchHistoryEntry {
    Query {
        #[serde(default)]
        text: String,
    },
    Track {
        #[serde(default)]
        id: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        artist: String,
        #[serde(default)]
        cover_uri: Option<String>,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
}

/// The row's second line for each kind. Public so the view can list the copy it
/// renders without re-typing the strings.
pub const QUERY_SUBTITLE: &str = "Запрос";
pub const TRACK_SUBTITLE: &str = "Трек";

impl SearchHistoryEntry {
    /// The row's second line, which carries the entry's kind rather than an
    /// artist — the design draws `"Запрос"` and `"Трек"` there.
    #[must_use]
    pub fn subtitle(&self) -> &'static str {
        match self {
            Self::Query { .. } => QUERY_SUBTITLE,
            Self::Track { .. } => TRACK_SUBTITLE,
        }
    }

    /// What two entries of the same kind are considered the same by.
    fn identity(&self) -> (u8, String) {
        match self {
            Self::Query { text } => (0, text.trim().to_lowercase()),
            Self::Track { id, .. } => (1, id.clone()),
        }
    }
}

/// The committed history, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchHistory {
    entries: Vec<SearchHistoryEntry>,
}

impl SearchHistory {
    /// How many entries the list keeps.
    ///
    /// A judgement, not a measurement, and it lives here so there is one place
    /// to change it: enough that the section is useful, small enough that it
    /// stays a design-length list a scrolling column can draw whole.
    pub const CAP: usize = 20;

    #[must_use]
    pub fn entries(&self) -> &[SearchHistoryEntry] {
        &self.entries
    }

    /// Record a commit, newest first.
    ///
    /// Move-to-top rather than append: re-running yesterday's search reorders
    /// the list instead of growing it. A query matches case- and
    /// whitespace-insensitively, a track by id.
    pub fn push(&mut self, entry: SearchHistoryEntry) {
        let identity = entry.identity();
        self.entries
            .retain(|existing| existing.identity() != identity);

        self.entries.insert(0, entry);
        self.entries.truncate(Self::CAP);
    }

    /// Remove one entry. Out-of-range is a no-op, not a panic: the index comes
    /// from a rendered row and a frame can outlive the list it was built from.
    pub fn remove(&mut self, index: usize) {
        if index < self.entries.len() {
            self.entries.remove(index);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// The history file: where it is, how it is read, how it is written.
///
/// Both operations are blocking, so a caller on the main thread hands them to a
/// background executor. The store itself knows nothing about that — it is a
/// plain value that can be moved into any thread.
#[derive(Debug, Clone)]
pub struct SearchHistoryStore {
    path: Option<PathBuf>,
}

impl SearchHistoryStore {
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

    /// Read the history, or an empty one.
    ///
    /// Every failure at every step yields an empty history. A malformed file
    /// costs the user their history and nothing else — which is the whole
    /// argument for it being a separate file from the preferences.
    #[must_use]
    pub fn load(&self) -> SearchHistory {
        self.path
            .as_deref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Write the history, best-effort.
    ///
    /// Returns whether the file now holds it, for a caller that wants to assert
    /// it. Nothing in the app branches on the answer: a history that fails to
    /// persist costs the next launch, not this session.
    pub fn save(&self, history: &SearchHistory) -> bool {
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

        serde_json::to_string_pretty(history)
            .map(|text| fs::write(path, text).is_ok())
            .unwrap_or(false)
    }
}

impl Default for SearchHistoryStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path under the system temporary directory that no other test uses.
    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "music-search-history-{name}-{}",
            std::process::id()
        ))
    }

    fn query(text: &str) -> SearchHistoryEntry {
        SearchHistoryEntry::Query {
            text: text.to_string(),
        }
    }

    fn track(id: &str) -> SearchHistoryEntry {
        SearchHistoryEntry::Track {
            id: id.to_string(),
            title: format!("title {id}"),
            artist: format!("artist {id}"),
            cover_uri: None,
            duration_ms: Some(180_000),
        }
    }

    fn texts(history: &SearchHistory) -> Vec<&str> {
        history
            .entries()
            .iter()
            .map(|entry| match entry {
                SearchHistoryEntry::Query { text } => text.as_str(),
                SearchHistoryEntry::Track { id, .. } => id.as_str(),
            })
            .collect()
    }

    /// The model does not try to repair prefixes, because it cannot: `к` and
    /// `ки` are genuinely different strings. Keeping prefixes out of the list
    /// is the *caller's* job — only a commit ever calls `push` — and pinning
    /// that here stops a later change from adding a prefix heuristic that would
    /// also swallow two real queries sharing a stem.
    #[test]
    fn prefixes_are_four_entries_because_only_a_commit_writes_one() {
        let mut history = SearchHistory::default();

        for text in ["к", "ки", "кин", "кино"] {
            history.push(query(text));
        }

        assert_eq!(texts(&history), vec!["кино", "кин", "ки", "к"]);
    }

    #[test]
    fn re_running_a_query_moves_it_to_the_top_whatever_its_case() {
        let mut history = SearchHistory::default();

        history.push(query("кино"));
        history.push(query("сплин"));
        history.push(query("  Кино "));

        assert_eq!(texts(&history), vec!["  Кино ", "сплин"]);
    }

    #[test]
    fn the_cap_holds_and_the_oldest_is_what_goes() {
        let mut history = SearchHistory::default();

        for index in 0..=SearchHistory::CAP {
            history.push(query(&format!("q{index}")));
        }

        assert_eq!(history.entries().len(), SearchHistory::CAP);
        assert_eq!(texts(&history).first().copied(), Some("q20"));
        assert_eq!(
            texts(&history).last().copied(),
            Some("q1"),
            "q0 was dropped"
        );
    }

    /// A written form the reader does not accept would look like a working save
    /// and lose the whole list on the next launch.
    #[test]
    fn a_history_round_trips_through_serde_json() {
        let mut history = SearchHistory::default();
        history.push(query("кино"));
        history.push(track("42"));

        let text = serde_json::to_string(&history).expect("a history serialises");
        let read: SearchHistory = serde_json::from_str(&text).expect("and reads back");

        assert_eq!(read, history);
    }

    #[test]
    fn every_load_failure_yields_an_empty_history() {
        let path = scratch("bad-input");
        let store = SearchHistoryStore::at(&path);

        fs::remove_file(&path).ok();
        assert_eq!(store.load(), SearchHistory::default(), "missing file");

        for (case, contents) in [
            ("empty file", ""),
            ("truncated document", "{\"entries\": [{\"Query\": {\"te"),
            ("not json at all", "entries = []"),
            ("wrong shape", "[1, 2, 3]"),
            ("wrong field type", "{\"entries\": 3}"),
            ("unknown entry kind", "{\"entries\": [{\"Artist\": {}}]}"),
        ] {
            fs::write(&path, contents).expect("the scratch file is writable");
            assert_eq!(store.load(), SearchHistory::default(), "{case}");
        }

        fs::remove_file(&path).ok();
    }

    #[test]
    fn a_full_history_survives_a_round_trip_through_the_file() {
        let path = scratch("round-trip");
        let store = SearchHistoryStore::at(&path);

        let mut written = SearchHistory::default();
        for index in 0..SearchHistory::CAP {
            written.push(query(&format!("q{index}")));
        }

        assert!(
            store.save(&written),
            "the scratch file could not be written"
        );

        let read = store.load();
        assert_eq!(read.entries().len(), SearchHistory::CAP);
        assert_eq!(read, written, "and in the same order");

        fs::remove_file(&path).ok();
    }

    /// A write that cannot land does not panic and does not claim to have
    /// landed. A directory is not a file, so this path is unwritable on every
    /// platform without needing a permission bit.
    #[test]
    fn an_unwritable_path_fails_without_panicking() {
        let path = scratch("unwritable-dir");
        fs::create_dir_all(&path).expect("the scratch directory is creatable");

        let store = SearchHistoryStore::at(&path);
        assert!(!store.save(&SearchHistory::default()));
        assert_eq!(store.load(), SearchHistory::default());

        fs::remove_dir_all(&path).ok();
    }

    #[test]
    fn a_store_with_nowhere_to_write_still_loads_an_empty_history() {
        let store = SearchHistoryStore::nowhere();

        assert!(store.path().is_none());
        assert_eq!(store.load(), SearchHistory::default());
        assert!(!store.save(&SearchHistory::default()));
    }
}
