use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{App, Context, Entity, Global, Subscription, Task};
use ymapi::{AccessToken, ApiError, PlaylistSummary, YMApi};

use crate::viewmodel::{LibraryVm, SessionVm};

/// The one line a failed creation states, on the surface that opened the dialog.
pub const CREATE_FAILED: &str = "Не удалось создать плейлист";

type CreateFuture = Pin<Box<dyn Future<Output = Result<PlaylistSummary, ApiError>>>>;

/// Where a created playlist comes from.
///
/// A seam for the same reason [`crate::viewmodel::LibraryBackend`] is one: the
/// provisional card, its in-place replacement and its removal are all
/// consequences of *when* the answer arrives, and none of them is reachable
/// against the live service inside `cargo test` — least of all a write, which
/// would leave a real playlist on a real account behind.
pub trait PlaylistCreateBackend: 'static {
    fn create(&self, token: AccessToken, title: String) -> CreateFuture;
}

/// The real service.
pub struct LivePlaylistCreate;

impl PlaylistCreateBackend for LivePlaylistCreate {
    fn create(&self, token: AccessToken, title: String) -> CreateFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            // `account()` first, and not for tidiness: this endpoint is
            // addressed by the account's own uid, which the client learns only
            // from account status. A client that has not asked is refused before
            // a request goes out — which is the right order for a write.
            api.account().await?;
            api.create_playlist(&title).await
        })
    }
}

/// Creating a playlist: whether the dialog is open, the title last typed, the
/// failure line, and the in-flight write.
///
/// Its own ViewModel rather than part of `CollectionVm`, because the same
/// command is reachable from the Overview shelf and, later, from an
/// "add to playlist" flow; and not part of [`LibraryVm`], because `LibraryVm` is
/// a cache of what the service says and a create is a write.
///
/// It does **not** implement `Render`. That absence is the whole of what makes
/// it a ViewModel rather than a view.
pub struct PlaylistCreateVm {
    /// Whether a dialog is open. At most one may be, and this is what refuses
    /// the second.
    is_open: bool,
    /// The title the dialog opens with. Kept after a failure so a retry does not
    /// require retyping it, and emptied after a success.
    kept_title: String,
    /// The failure line, or `None`. Cleared by the next successful action rather
    /// than persisting across the session.
    notice: Option<&'static str>,
    backend: Rc<dyn PlaylistCreateBackend>,
    /// Retained: dropping a `Task` cancels the work mid-flight.
    ///
    /// A `Vec` rather than one slot, because two creations may be in flight at
    /// once and a single field would cancel the first when the second started —
    /// silently, and after its provisional card was already on screen.
    tasks: Vec<Task<()>>,
    /// Retained: binding a `Subscription` to `_` drops it immediately and
    /// delivery stops with no error, no warning and no panic.
    session_watch: Option<Subscription>,
}

impl PlaylistCreateVm {
    pub fn new(backend: Rc<dyn PlaylistCreateBackend>) -> Self {
        Self {
            is_open: false,
            kept_title: String::new(),
            notice: None,
            backend,
            tasks: Vec::new(),
            session_watch: None,
        }
    }

    // --- Reads -------------------------------------------------------------

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// The value the dialog's field starts with: what failed last time, or
    /// nothing.
    pub fn kept_title(&self) -> &str {
        &self.kept_title
    }

    /// The one line the surface that opened the dialog draws above its body.
    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    // --- Commands ----------------------------------------------------------

    /// Command: open the dialog, unless one already is.
    ///
    /// Answers whether it opened, so the caller knows whether to build the
    /// field's state — a second activation must not disturb the title already
    /// typed into the first.
    pub fn open(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_open {
            return false;
        }

        self.is_open = true;
        cx.notify();
        true
    }

    /// Command: the dialog closed without creating anything.
    ///
    /// Every way out is this way out — the cancel action, the dismiss key and an
    /// overlay click — so none of them can leave different state behind. The
    /// kept title survives, because it belongs to the last *failure* rather than
    /// to this dialog.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.is_open {
            return;
        }

        self.is_open = false;
        cx.notify();
    }

    /// Command: create a playlist.
    ///
    /// The house async shape verbatim: the dialog closes and the provisional
    /// card goes in **before** anything awaits, so both are visible in the same
    /// frame; the answer is applied on the main thread; and a failure is a state
    /// rather than an unwrap.
    ///
    /// A blank title issues nothing at all and reports nothing: the user has not
    /// finished, rather than done something wrong.
    pub fn create(&mut self, title: &str, cx: &mut Context<Self>) {
        let title = title.trim().to_string();
        if title.is_empty() {
            return;
        }

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Anonymous. No control that opens the dialog is drawn in that
            // state, so this is unreachable rather than ordinary — and it is
            // still a state instead of a panic.
            self.is_open = false;
            self.notice = Some(CREATE_FAILED);
            cx.notify();
            return;
        };

        // Set and notified before the first await: the dialog closing, the
        // notice clearing and the provisional card appearing are one frame.
        self.is_open = false;
        self.notice = None;

        let library = LibraryVm::global(cx);
        let id = library.update(cx, |library, cx| {
            library.insert_provisional_playlist(title.clone(), cx)
        });

        cx.notify();

        let backend = self.backend.clone();

        self.tasks.push(cx.spawn(async move |this, cx| {
            let answered = backend.create(token, title.clone()).await;

            this.update(cx, |this, cx| {
                match answered {
                    Ok(playlist) => {
                        // In place, at the same index: the card the user is
                        // looking at does not move and no other card shifts.
                        library.update(cx, |library, cx| {
                            library.resolve_provisional_playlist(id, Some(playlist), cx);
                        });

                        // The next opening starts empty. A title that succeeded
                        // is not a retry waiting to happen.
                        this.kept_title.clear();
                    }
                    Err(_) => {
                        // The card goes, so the app never shows a playlist that
                        // does not exist.
                        library.update(cx, |library, cx| {
                            library.resolve_provisional_playlist(id, None, cx);
                        });

                        this.notice = Some(CREATE_FAILED);
                        // Kept, so the retry does not require retyping it.
                        this.kept_title = title;
                    }
                }

                cx.notify();
            })
            .ok();
        }));
    }

    /// Command: watch the session, so nothing a creation left behind outlives
    /// the account it was made on.
    ///
    /// Reacts to the *transition* rather than to every notify: `SessionVm` also
    /// carries the playback limit, and recording one notifies this observer too.
    pub fn watch_session(&mut self, cx: &mut Context<Self>) {
        let session = SessionVm::global(cx);
        let mut was_authenticated = session.read(cx).is_authenticated();

        self.session_watch = Some(cx.observe(&session, move |this, session, cx| {
            let is_authenticated = session.read(cx).is_authenticated();

            if was_authenticated && !is_authenticated {
                this.clear(cx);
            }

            was_authenticated = is_authenticated;
        }));
    }

    /// Command: forget everything a creation left behind.
    ///
    /// Called when the session leaves `Authenticated`. Dropping the tasks
    /// cancels them, and `LibraryVm::clear` has already dropped the cards.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.tasks.clear();
        self.is_open = false;
        self.kept_title.clear();
        self.notice = None;
        cx.notify();
    }
}

/// Discovery for the create command: a global that *wraps* the entity rather
/// than holding the data, exactly as [`LibraryVm`] does.
///
/// A global because two surfaces reach this command — the tab's grid and,
/// through `collection-overview-tab`, the Overview's shelf — and neither owns
/// the other.
struct GlobalPlaylistCreate(Entity<PlaylistCreateVm>);

impl Global for GlobalPlaylistCreate {}

impl PlaylistCreateVm {
    pub fn set_global(vm: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalPlaylistCreate(vm));
    }

    /// Panics if it was never installed, which would be a startup-order bug
    /// rather than anything a user can cause.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalPlaylistCreate>().0.clone()
    }
}
