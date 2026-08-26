use gpui::{Context, Entity, Task};
use ymapi::YMApi;

use crate::model::{DESIGNED_ROWS, ShelfState, WaveState};
use crate::viewmodel::{PlayerVm, SessionVm};

/// Home's fetch state.
///
/// Route-scoped: the shelf's source and the hero's request are meaningful only
/// while Home is open, so they are owned here rather than rooted. The session and
/// the player are already root-scoped and are read, never copied — this holds no
/// session field and no play-state field.
pub struct HomeVm {
    shelf: ShelfState,
    wave: WaveState,
    player: Entity<PlayerVm>,
    /// Retained: dropping a `Task` cancels the work mid-flight.
    shelf_task: Option<Task<()>>,
    wave_task: Option<Task<()>>,
}

impl HomeVm {
    pub fn new(player: Entity<PlayerVm>) -> Self {
        Self {
            shelf: ShelfState::Placeholder,
            wave: WaveState::default(),
            player,
            shelf_task: None,
            wave_task: None,
        }
    }

    pub fn shelf(&self) -> &ShelfState {
        &self.shelf
    }

    pub fn wave(&self) -> &WaveState {
        &self.wave
    }

    // --- Commands ---------------------------------------------------------

    /// Command: fetch the landing shelf.
    ///
    /// Issues nothing while anonymous: `shelf_entries` refuses before the request
    /// goes out, and `RequiresAccount` resolves to the placeholder state rather
    /// than to a failure, so no retry is offered for something signing in fixes.
    pub fn load_shelf(&mut self, cx: &mut Context<Self>) {
        let token = SessionVm::global(cx).read(cx).account_token();

        let Some(token) = token else {
            // Anonymous: the designed six are the correct rendering, and
            // `landing3` would answer HTTP 400 anyway.
            self.shelf = ShelfState::Placeholder;
            cx.notify();
            return;
        };

        self.shelf = ShelfState::Loading;
        cx.notify();

        self.shelf_task = Some(cx.spawn(async move |this, cx| {
            let result = match YMApi::authenticated(&token) {
                Ok(api) => api.shelf_entries().await,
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

        let track = ymapi::TrackSummary {
            id: format!("designed:{index}"),
            title: row.title.to_string(),
            artists: row.artist.to_string(),
            cover_uri: None,
            duration: Some(row.duration()),
        };

        self.player
            .update(cx, |player, cx| player.set_track(track, None, cx));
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
            let result = match YMApi::authenticated(&token) {
                Ok(api) => api.wave_tracks().await,
                Err(error) => Err(error),
            };

            this.update(cx, |this, cx| {
                let (state, track) = WaveState::for_result(result);
                this.wave = state;

                if let Some(track) = track {
                    let id = track.id.clone();
                    player.update(cx, |player, cx| {
                        player.set_track(track, None, cx);
                        player.load_track(&id, cx);
                    });
                }

                cx.notify();
            })
            .ok();
        }));
    }
}
