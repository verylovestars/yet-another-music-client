use gpui::{Context, Entity, Task};
use ya_music::Client;

use crate::model::{DESIGNED_ROWS, RecentState, ShelfState, WaveState};
use crate::viewmodel::{PlayerVm, SessionVm, WaveVm};

/// Home's fetch state.
///
/// Route-scoped: the shelf's source and the hero's request are meaningful only
/// while Home is open, so they are owned here rather than rooted. The session and
/// the player are already root-scoped and are read, never copied — this holds no
/// session field and no play-state field.
pub struct HomeVm {
    shelf: ShelfState,
    recent: RecentState,
    wave: WaveState,
    player: Entity<PlayerVm>,
    /// Retained: dropping a `Task` cancels the work mid-flight.
    shelf_task: Option<Task<()>>,
    recent_task: Option<Task<()>>,
    wave_task: Option<Task<()>>,
}

impl HomeVm {
    pub fn new(player: Entity<PlayerVm>) -> Self {
        Self {
            shelf: ShelfState::Placeholder,
            recent: RecentState::Placeholder,
            wave: WaveState::default(),
            player,
            shelf_task: None,
            recent_task: None,
            wave_task: None,
        }
    }

    pub fn shelf(&self) -> &ShelfState {
        &self.shelf
    }

    pub fn recent(&self) -> &RecentState {
        &self.recent
    }

    pub fn wave(&self) -> &WaveState {
        &self.wave
    }

    // --- Commands ---------------------------------------------------------

    /// Command: fetch the landing shelf.
    ///
    /// Issues nothing while anonymous: `shelf_entries` refuses before the request
    /// goes out, and `AccountRequired` resolves to the placeholder state rather
    /// than to a failure, so no retry is offered for something signing in fixes.
    ///
    /// Idempotent in both directions, which is what lets the view call it on any
    /// session change rather than branching between a load and a clear.
    pub fn load_shelf(&mut self, cx: &mut Context<Self>) {
        let token = SessionVm::global(cx).read(cx).account_token();

        let Some(token) = token else {
            // Anonymous: the designed six are the correct rendering, and
            // `landing3` would answer HTTP 400 anyway.
            //
            // The task is dropped, not merely replaced later: signing out with a
            // fetch in flight would otherwise let the previous account's shelf
            // land in `self.shelf` after the session had already gone, which is
            // the leak `CollectionVm::clear` exists to prevent for the library
            // (`collection_vm.rs:169-171`). Dropping a `Task` cancels it.
            self.shelf_task = None;
            self.shelf = ShelfState::Placeholder;
            cx.notify();
            return;
        };

        self.shelf = ShelfState::Loading;
        cx.notify();

        self.shelf_task = Some(cx.spawn(async move |this, cx| {
            let result = match Client::authenticated(&token) {
                Ok(api) => api.personal_playlists().await,
                Err(error) => Err(error),
            };

            this.update(cx, |this, cx| {
                this.shelf = ShelfState::for_result(result);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Command: try the shelf again after a failure.
    ///
    /// Returns the section to loading rather than adding a second notice, so a
    /// repeated failure replaces the first rather than accumulating.
    pub fn retry_shelf(&mut self, cx: &mut Context<Self>) {
        self.load_shelf(cx);
    }

    /// Command: fetch the account's recently played albums and playlists.
    ///
    /// The same shape as [`HomeVm::load_shelf`], for the same reasons, and
    /// separately from it: the two sections fail independently, so one failing
    /// must not change what the other shows.
    ///
    /// Issues nothing while anonymous. `landing3?blocks=play_contexts` answers
    /// HTTP 400 without a token, so this is not merely a policy — an anonymous
    /// request would spend a round trip to be told what is already known. The
    /// task is dropped rather than left to be replaced: signing out with a fetch
    /// in flight would otherwise let the previous account's history land in
    /// `self.recent` after that session had gone.
    pub fn load_recent(&mut self, cx: &mut Context<Self>) {
        let token = SessionVm::global(cx).read(cx).account_token();

        let Some(token) = token else {
            self.recent_task = None;
            self.recent = RecentState::Placeholder;
            cx.notify();
            return;
        };

        self.recent = RecentState::Loading;
        cx.notify();

        self.recent_task = Some(cx.spawn(async move |this, cx| {
            let result = match Client::authenticated(&token) {
                Ok(api) => api.recent_tracklists().await,
                Err(error) => Err(error),
            };

            this.update(cx, |this, cx| {
                this.recent = RecentState::for_result(result);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Command: try the history again after a failure.
    pub fn retry_recent(&mut self, cx: &mut Context<Self>) {
        self.load_recent(cx);
    }

    /// Command: hand a designed recent row to the player.
    ///
    /// The row is placeholder content, so what reaches the transport is
    /// placeholder content too — with a synthetic id, which is why nothing
    /// resolves a playback limit for it. It produces no sound, and that is not a
    /// failure: audio output is a workspace non-goal.
    pub fn play_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = DESIGNED_ROWS.get(index) else {
            return;
        };

        let track = ya_music::Track {
            id: format!("designed:{index}"),
            title: row.title.to_string(),
            artists: row.artist.to_string(),
            cover_uri: None,
            duration: Some(row.duration()),
            // Placeholder content is on no album.
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        };

        // `show_track`, not a play command: these four rows are the design's
        // placeholder copy, not catalogue tracks, so there is no stream to
        // resolve and no id the service would recognise. The bar names what was
        // activated and stays paused — starting a request for `designed:0` would
        // produce a fault that describes our placeholder rather than anything the
        // user did.
        self.player
            .update(cx, |player, cx| player.show_track(track, cx));
    }

    /// Command: start "Моя волна".
    ///
    /// Authenticated: asks the rotor for the station's tracks and hands the first
    /// one to the player. Anonymous: issues no request and routes to sign-in —
    /// the control is never disabled, because a disabled primary action on the
    /// first screen is the dead end `guest-mode` forbids.
    pub fn play_wave(&mut self, cx: &mut Context<Self>) {
        let session = SessionVm::global(cx);
        let token = session.read(cx).account_token();

        let Some(token) = token else {
            self.wave = WaveState::Idle;
            cx.notify();
            session.update(cx, |session, cx| session.sign_in(cx));
            return;
        };

        self.wave = WaveState::Loading;
        cx.notify();

        let player = self.player.clone();

        self.wave_task = Some(cx.spawn(async move |this, cx| {
            let result = match Client::authenticated(&token) {
                Ok(api) => api.wave_batch(None).await,
                Err(error) => Err(error),
            };

            this.update(cx, |this, cx| {
                let (batch, tracks) = match result {
                    Ok(batch) => {
                        let tracks = Ok(batch.tracks.clone());
                        (Some(batch), tracks)
                    }
                    Err(error) => (None, Err(error)),
                };
                let (state, ids) = WaveState::for_result(tracks);
                this.wave = state;

                if !ids.is_empty() {
                    // The root wave takes over: it queues the batch, reports to
                    // the rotor and appends the next batch before this one runs
                    // out, on any page. Without it (a test building Home
                    // alone) the batch still plays as a plain queue.
                    match (WaveVm::try_global(cx), batch) {
                        (Some(wave), Some(batch)) => {
                            wave.update(cx, |wave, cx| wave.begin(batch, cx));
                        }
                        _ => player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)),
                    }
                }

                cx.notify();
            })
            .ok();
        }));
    }
}

#[cfg(test)]
impl HomeVm {
    /// Publish a loaded shelf without a network.
    ///
    /// The shelf is fetched by `Client::authenticated`, which no test has an
    /// account for, so this is the seam that makes "the shelf holds real
    /// entities" reachable — the same disposition
    /// `CollectionVm::apply_batch_for_test` takes, and for the same reason.
    pub fn load_shelf_for_test(
        &mut self,
        entries: Vec<ya_music::PersonalPlaylist>,
        cx: &mut Context<Self>,
    ) {
        self.shelf = ShelfState::for_result(Ok(entries));
        cx.notify();
    }
}
