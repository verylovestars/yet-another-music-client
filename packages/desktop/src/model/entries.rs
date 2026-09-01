use std::rc::Rc;

use ymapi::LibraryEntry;

/// What one card tab — `Альбомы` or `Плейлисты` — has to show.
///
/// Four variants for the same reason [`crate::model::LibraryState`] has four:
/// `Loaded { entries: [] }` and `Failed` mean different things and must never
/// render alike. An `is_loading: bool` beside a `Vec` makes "failed" and "empty"
/// the same value, which is how a network outage ends up telling a user their
/// library is empty.
#[derive(Debug, Clone, Default)]
pub enum LibraryEntries {
    /// Nothing asked for yet — no account, or the tab has not been opened.
    #[default]
    Idle,
    Loading,
    Loaded(Rc<[LibraryEntry]>),
    Failed,
}

impl LibraryEntries {
    /// A borrowable `Idle`, so a reader that has no entries of a given kind can
    /// answer the honest state by reference rather than by panicking or by
    /// forcing every caller to handle an `Option`.
    pub const IDLE: Self = Self::Idle;

    /// The entries a loaded tab holds, empty for every other state.
    ///
    /// Shared rather than copied: the rows are built in `render`, so a view that
    /// cloned the container would clone it every frame.
    #[must_use]
    pub fn entries(&self) -> Rc<[LibraryEntry]> {
        match self {
            Self::Loaded(entries) => Rc::clone(entries),
            _ => Rc::from([]),
        }
    }

    #[must_use]
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// Whether the tab loaded and is genuinely empty — which is not a failure
    /// and offers no retry.
    #[must_use]
    pub fn is_empty_library(&self) -> bool {
        matches!(self, Self::Loaded(entries) if entries.is_empty())
    }

    /// The state a completed request lands in.
    ///
    /// One constructor, so "what does a failure look like" is answered once
    /// rather than at every call site that awaits one.
    #[must_use]
    pub fn for_result(result: Result<Vec<LibraryEntry>, ymapi::ApiError>) -> Self {
        match result {
            Ok(entries) => Self::Loaded(entries.into()),
            Err(_) => Self::Failed,
        }
    }
}

/// The entries chunked into rows of `per_row`, with the last row left short.
///
/// A grid rather than a wrapped flex line: `flex_wrap()` exists in this GPUI
/// (`gpui-0.2.2/src/styled.rs:228-230`), but a wrapped line's height is a
/// *result* of layout, and a fixed chunk gives a stable element tree and
/// therefore stable hover ids — which matters now that hover carries a visible
/// control. `design.md` decision 7 records the trade and the path out.
///
/// The last row is short rather than padded: an empty card is a card, and six
/// cards plus two blanks reads as eight things.
#[must_use]
pub fn rows(entries: &[LibraryEntry], per_row: usize) -> Vec<&[LibraryEntry]> {
    if per_row == 0 {
        // Not reachable from a constant, but a chunk of zero panics rather than
        // returning nothing, and a panic in `render` takes the window with it.
        return Vec::new();
    }

    entries.chunks(per_row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64) -> LibraryEntry {
        LibraryEntry {
            context: ymapi::ContextRef::Album { id },
            title: format!("Альбом {id}"),
            subtitle: None,
            cover_uri: None,
            owned: false,
        }
    }

    fn entries(count: u64) -> Vec<LibraryEntry> {
        (0..count).map(entry).collect()
    }

    /// The distinction the whole enum exists for.
    #[test]
    fn an_empty_library_is_not_a_failure() {
        let empty = LibraryEntries::for_result(Ok(Vec::new()));

        assert!(empty.is_empty_library());
        assert!(!empty.has_failed());
    }

    #[test]
    fn a_failure_is_neither_empty_nor_loaded() {
        let failed = LibraryEntries::for_result(Err(ymapi::ApiError::Service("500".to_string())));

        assert!(failed.has_failed());
        assert!(!failed.is_empty_library());
        assert!(failed.entries().is_empty());
    }

    /// Idle is not empty either: nothing was asked for, which is what an
    /// anonymous session looks like and is not a claim about the library.
    #[test]
    fn idle_claims_nothing_about_the_library() {
        let idle = LibraryEntries::default();

        assert!(idle.is_idle());
        assert!(!idle.is_empty_library());
        assert!(!idle.has_failed());
        assert!(!idle.is_loading());
    }

    #[test]
    fn a_loaded_library_hands_out_its_entries_without_copying() {
        let loaded = LibraryEntries::for_result(Ok(entries(3)));
        let first = loaded.entries();
        let second = loaded.entries();

        assert!(Rc::ptr_eq(&first, &second), "the entries were copied");
        assert_eq!(first.len(), 3);
    }

    #[test]
    fn the_last_row_is_short_rather_than_padded() {
        let entries = entries(7);
        let rows = rows(&entries, 5);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 5);
        assert_eq!(rows[1].len(), 2, "the last row was padded to full width");
        assert_eq!(
            rows.iter().map(|row| row.len()).sum::<usize>(),
            7,
            "chunking lost or invented a card"
        );
    }

    #[test]
    fn an_exact_multiple_leaves_no_empty_row() {
        let entries = entries(10);
        let rows = rows(&entries, 5);

        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter().all(|row| !row.is_empty()),
            "an empty trailing row was produced"
        );
    }

    #[test]
    fn no_entries_are_no_rows() {
        assert!(rows(&[], 5).is_empty());
    }

    /// A `chunks(0)` panics, and a panic inside `render` takes the window down.
    #[test]
    fn a_zero_width_row_does_not_panic() {
        let entries = entries(3);

        assert!(rows(&entries, 0).is_empty());
    }
}
