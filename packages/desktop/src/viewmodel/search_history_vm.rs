use gpui::{Context, Task};

use crate::model::{SearchHistory, SearchHistoryEntry, SearchHistoryStore};

/// What the Search route remembers, and the three commands that move it.
///
/// Its own entity rather than a field on [`crate::viewmodel::SearchVm`], and not
/// because a split narrows a redraw — a notify repaints the whole window's view
/// tree, so it cannot. It is a split by ownership and by failure story: the
/// history outlives the process where a query does not, it changes on a commit
/// rather than on a keystroke, it has a persistence path with its own corruption
/// story, and it is the only part of this screen testable with no
/// `SearchBackend` at all. Folding it onto `SearchVm` would make the one entity
/// that owns an in-flight network task also own a file.
///
/// Not a global either: nothing outside the Search route reads it, and the app's
/// globals exist for state several routes share.
pub struct SearchHistoryVm {
    history: SearchHistory,
    store: SearchHistoryStore,
    /// Held so the write is not cancelled: dropping a `Task` cancels it
    /// immediately. Reassigning cancels a previous write, which is the correct
    /// behaviour for a whole-file save — the later one carries the earlier one's
    /// list anyway.
    save: Option<Task<()>>,
}

impl SearchHistoryVm {
    /// Read the stored history and hold it.
    ///
    /// The read is blocking and happens here, on the main thread, before the
    /// window exists — the one moment in the app's life when a blocking file
    /// read cannot delay a frame, because no frame has been scheduled. A
    /// background read applied afterwards would paint one frame with no history
    /// and then repaint with it.
    ///
    /// Every failure yields an empty history, so there is no error state to hold
    /// and nothing to surface.
    pub fn new(store: SearchHistoryStore) -> Self {
        Self {
            history: store.load(),
            store,
            save: None,
        }
    }

    #[must_use]
    pub fn history(&self) -> &SearchHistory {
        &self.history
    }

    // --- Commands ---------------------------------------------------------

    /// Command: the user committed to something — an Enter in the field, or an
    /// activated result.
    pub fn record(&mut self, entry: SearchHistoryEntry, cx: &mut Context<Self>) {
        self.history.push(entry);
        cx.notify();
        self.persist(cx);
    }

    /// Command: the row's `x`.
    pub fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        self.history.remove(index);
        cx.notify();
        self.persist(cx);
    }

    /// Command: `"Очистить"`.
    ///
    /// Persists, so the entries are gone from the file and not only from the
    /// list — a clear that survives only until the next launch is not a clear.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.history.clear();
        cx.notify();
        self.persist(cx);
    }

    /// Hand the whole file to a background thread.
    ///
    /// Called only from a command that has already mutated and notified, so the
    /// list is applied for this session whatever the write does. A background
    /// spawn receives no context at all, which is what makes it structurally
    /// incapable of touching an entity — and nothing here needs to, because
    /// there is no result to apply and no failure to record.
    fn persist(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let history = self.history.clone();

        self.save = Some(cx.spawn(async move |_, cx| {
            cx.background_executor()
                .spawn(async move {
                    store.save(&history);
                })
                .await;
        }));
    }
}
