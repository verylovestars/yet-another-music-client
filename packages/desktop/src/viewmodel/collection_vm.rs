use std::rc::Rc;

use gpui::{Context, Task};
use ymapi::{AccessToken, TrackSummary, YMApi};

use crate::model::{CollectionTab, LibraryState};
use crate::viewmodel::SessionVm;

/// How many ids one metadata request carries.
///
/// The id list arrives whole and can be hundreds long; one request per track is
/// not viable, and one request for all of them is not either.
const BATCH: usize = 100;

/// State for the Collection route.
///
/// Route-scoped: the selected tab and the loaded library are meaningful only
/// while Collection is open.
pub struct CollectionVm {
    tab: CollectionTab,
    library: LibraryState,
    /// The message shown when a mutation failed, e.g. an unlike the service
    /// refused. Separate from `LibraryState` because the list is still loaded
    /// and usable — the failure is about one row, not about the collection.
    notice: Option<&'static str>,
    /// Retained: dropping a `Task` cancels the work mid-flight. Reassigning is
    /// latest-wins, which is what a second load should be.
    task: Option<Task<()>>,
    unlike_task: Option<Task<()>>,
}

impl Default for CollectionVm {
    fn default() -> Self {
        Self {
            tab: CollectionTab::default(),
            library: LibraryState::Idle,
            notice: None,
            task: None,
            unlike_task: None,
        }
    }
}

impl CollectionVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tab(&self) -> CollectionTab {
        self.tab
    }

    pub fn library(&self) -> &LibraryState {
        &self.library
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    // --- Commands ---------------------------------------------------------

    /// Command: show a different tab.
    pub fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }

        self.tab = tab;
        self.notice = None;
        cx.notify();
    }

    /// Command: load the account's liked tracks.
    ///
    /// The order is forced: `account()` first, because `liked_track_ids()` is
    /// addressed by a uid the client learns only from account status and would
    /// otherwise refuse a signed-in user with `RequiresAccount` — which would
    /// render as a failure and read as a bug.
    pub fn load_tracks(&mut self, cx: &mut Context<Self>) {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Anonymous: no request is issued at all, and the body is the
            // sign-in invitation rather than an empty list.
            self.library = LibraryState::Idle;
            self.notice = None;
            cx.notify();
            return;
        };

        // Set and notified before the first await, so the pending form is
        // visible rather than appearing only once the network answers.
        self.library = LibraryState::Loading;
        self.notice = None;
        cx.notify();

        self.task = Some(cx.spawn(async move |this, cx| {
            let Some(ids) = load_ids(&token).await else {
                this.update(cx, |this, cx| {
                    this.library = LibraryState::Failed;
                    cx.notify();
                })
                .ok();
                return;
            };

            let ids: Rc<[String]> = ids.into();

            // The count is right from here on: it is the id list's length, not
            // the number of hydrated rows.
            let applied = this
                .update(cx, |this, cx| {
                    this.library = LibraryState::Loaded {
                        ids: ids.clone(),
                        rows: Vec::new().into(),
                    };
                    cx.notify();
                })
                .is_ok();

            if !applied {
                return;
            }

            let Ok(api) = YMApi::authenticated(&token) else {
                return;
            };
            // The uid the batch calls need is cached by the account read above,
            // and `tracks` needs no uid — but a fresh client does not carry it,
            // so the metadata pass uses its own client and only id-addressed
            // calls.
            let mut rows: Vec<TrackSummary> = Vec::with_capacity(ids.len());

            for batch in ids.chunks(BATCH) {
                let Ok(answered) = api.tracks(batch).await else {
                    // A batch that failed leaves the rows that did arrive on
                    // screen: the count is already right and the list is
                    // usable, so this is not a whole-collection failure.
                    break;
                };

                rows.extend(answered);

                let progress: Rc<[TrackSummary]> = rows.clone().into();
                let ids = ids.clone();

                if this
                    .update(cx, |this, cx| {
                        this.library = LibraryState::Loaded {
                            ids,
                            rows: progress,
                        };
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        }));
    }

    /// Command: try the load again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.load_tracks(cx);
    }

    /// Command: forget the loaded library.
    ///
    /// Called when the session leaves `Authenticated`, so no track from the
    /// previous account survives on screen or in state.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.task = None;
        self.unlike_task = None;
        self.library = LibraryState::Idle;
        self.notice = None;
        cx.notify();
    }

    /// Command: remove a track from the collection.
    ///
    /// Removed from the list and the count immediately, and restored at its
    /// original index if the service refuses. There is no undo affordance:
    /// re-liking would need a wrapper this project declined to add, and a
    /// disabled undo is worse than none.
    pub fn unlike(&mut self, track_id: &str, cx: &mut Context<Self>) {
        let Some((without, removed)) = self.library.without(track_id) else {
            return;
        };

        self.library = without;
        self.notice = None;
        cx.notify();

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };
        let track_id = track_id.to_string();

        self.unlike_task = Some(cx.spawn(async move |this, cx| {
            let refused = match YMApi::authenticated(&token) {
                Ok(mut api) => {
                    // The uid this endpoint is addressed by comes from account
                    // status, exactly as the read path does.
                    api.account().await.is_err() || api.unlike_track(&track_id).await.is_err()
                }
                Err(_) => true,
            };

            if !refused {
                return;
            }

            this.update(cx, |this, cx| {
                this.library = this.library.restoring(&removed);
                this.notice = Some(UNLIKE_FAILED);
                cx.notify();
            })
            .ok();
        }));
    }
}

/// The message shown when the service refused an unlike.
pub const UNLIKE_FAILED: &str = "Не удалось убрать трек из коллекции";

/// Read account status, then the liked-track ids.
///
/// Two calls in this order because the second is addressed by a uid the first
/// caches.
async fn load_ids(token: &AccessToken) -> Option<Vec<String>> {
    let mut api = YMApi::authenticated(token).ok()?;

    api.account().await.ok()?;
    api.liked_track_ids().await.ok()
}

#[cfg(test)]
impl CollectionVm {
    /// Put a loaded library in place with no network round-trip.
    pub fn load_for_test(
        &mut self,
        ids: Vec<String>,
        rows: Vec<TrackSummary>,
        cx: &mut Context<Self>,
    ) {
        self.library = LibraryState::Loaded {
            ids: ids.into(),
            rows: rows.into(),
        };
        cx.notify();
    }

    pub fn fail_for_test(&mut self, cx: &mut Context<Self>) {
        self.library = LibraryState::Failed;
        cx.notify();
    }

    pub fn has_task(&self) -> bool {
        self.task.is_some()
    }
}
