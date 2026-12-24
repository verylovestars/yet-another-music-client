use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{App, Context, Entity, Global, Subscription, Task};
use ya_music::{AccessToken, Client, Error, WaveBatch, WaveFeedback};

use crate::model::WaveSession;
use crate::viewmodel::{PlaybackEvent, PlayerVm, SessionVm};

type BatchFuture = Pin<Box<dyn Future<Output = Result<WaveBatch, Error>>>>;
type FeedbackFuture = Pin<Box<dyn Future<Output = Result<(), Error>>>>;

/// Where the wave's data goes and comes from. A seam so the headless suite can
/// drive refill and feedback without a service.
pub trait WaveBackend: 'static {
    /// A batch, continuing after `after` when given.
    fn batch(&self, token: AccessToken, after: Option<String>) -> BatchFuture;
    /// One feedback event.
    fn feedback(&self, token: AccessToken, feedback: WaveFeedback) -> FeedbackFuture;
}

/// The real rotor.
pub struct LiveWave;

impl WaveBackend for LiveWave {
    fn batch(&self, token: AccessToken, after: Option<String>) -> BatchFuture {
        Box::pin(async move {
            Client::authenticated(&token)?
                .wave_batch(after.as_deref())
                .await
        })
    }

    fn feedback(&self, token: AccessToken, feedback: WaveFeedback) -> FeedbackFuture {
        Box::pin(async move {
            Client::authenticated(&token)?
                .send_wave_feedback(&feedback)
                .await
        })
    }
}

/// The running "Моя волна".
///
/// Root-scoped, not owned by Home: the wave keeps going while the listener is
/// on another page, and Home's ViewModel dies with its route. Home starts it
/// with [`WaveVm::begin`]; from then on this listens to the player, tells the
/// rotor what happened, and appends the next batch before the queue runs out.
/// Playing anything that is not part of the wave ends the session.
pub struct WaveVm {
    player: Entity<PlayerVm>,
    backend: Rc<dyn WaveBackend>,
    session: Option<WaveSession>,
    /// The next-batch request. Latest wins; `None` means none in flight.
    refill_task: Option<Task<()>>,
    /// Retained: dropping it stops delivery.
    player_events: Option<Subscription>,
}

impl WaveVm {
    pub fn new(player: Entity<PlayerVm>, backend: Rc<dyn WaveBackend>) -> Self {
        Self {
            player,
            backend,
            session: None,
            refill_task: None,
            player_events: None,
        }
    }

    /// Command: start listening to the player. Called once at startup.
    pub fn watch_player(&mut self, cx: &mut Context<Self>) {
        let player = self.player.clone();
        self.player_events = Some(cx.subscribe(&player, |this, _, event, cx| {
            this.on_playback(event, cx);
        }));
    }

    /// Command: start a wave from its first batch.
    ///
    /// Queues the batch, plays its first track, and tells the rotor the radio
    /// started. A batch with no tracks starts nothing.
    pub fn begin(&mut self, batch: WaveBatch, cx: &mut Context<Self>) {
        let (session, ids) = WaveSession::start(&batch);
        if ids.is_empty() {
            return;
        }

        self.session = Some(session);
        self.refill_task = None;
        self.send(WaveFeedback::WaveStarted, cx);

        self.player
            .update(cx, |player, cx| player.play_queue(ids.into(), 0, cx));
        cx.notify();
    }

    fn on_playback(&mut self, event: &PlaybackEvent, cx: &mut Context<Self>) {
        let Some(session) = &self.session else {
            return;
        };

        match event {
            PlaybackEvent::Started { track_id } => {
                let Some(batch_id) = session.batch_of(track_id).map(str::to_string) else {
                    // The listener played something else: the wave is over.
                    self.session = None;
                    self.refill_task = None;
                    cx.notify();
                    return;
                };

                self.send(
                    WaveFeedback::TrackStarted {
                        track_id: track_id.clone(),
                        batch_id,
                    },
                    cx,
                );

                let upcoming = self.player.read(cx).upcoming_count();
                if WaveSession::needs_refill(upcoming) {
                    self.refill(cx);
                }
            }

            PlaybackEvent::Ended {
                track_id,
                played,
                finished,
            } => {
                let Some(batch_id) = session.batch_of(track_id).map(str::to_string) else {
                    return;
                };
                let track_id = track_id.clone();
                let played = *played;

                let feedback = if *finished {
                    WaveFeedback::TrackFinished {
                        track_id,
                        batch_id,
                        played,
                    }
                } else {
                    WaveFeedback::TrackSkipped {
                        track_id,
                        batch_id,
                        played,
                    }
                };
                self.send(feedback, cx);
            }
        }
    }

    /// Ask for the batch after the last queued track and append it.
    fn refill(&mut self, cx: &mut Context<Self>) {
        if self.refill_task.is_some() {
            return;
        }
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };
        let after = self
            .session
            .as_ref()
            .and_then(|session| session.last_id().map(str::to_string));
        let backend = self.backend.clone();

        self.refill_task = Some(cx.spawn(async move |this, cx| {
            let result = backend.batch(token, after).await;

            this.update(cx, |this, cx| {
                this.refill_task = None;

                // A failed refill is not shown: the queue still holds tracks,
                // and the next track start asks again.
                let Ok(batch) = result else {
                    return;
                };
                // The wave may have ended while the request was out.
                let Some(session) = &mut this.session else {
                    return;
                };

                let ids = session.extend(&batch);
                if !ids.is_empty() {
                    this.player
                        .update(cx, |player, cx| player.append_to_queue(ids.into(), cx));
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Fire one feedback event. Detached on purpose: feedback is about the
    /// past, and a newer event must not cancel an older one.
    fn send(&self, feedback: WaveFeedback, cx: &mut Context<Self>) {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };
        let request = self.backend.feedback(token, feedback);
        cx.spawn(async move |_, _| {
            // Feedback that fails changes nothing the listener can see.
            request.await.ok();
        })
        .detach();
    }
}

#[cfg(test)]
impl WaveVm {
    /// Whether a wave is running.
    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }
}

struct GlobalWave(Entity<WaveVm>);

impl Global for GlobalWave {}

impl WaveVm {
    /// Install the wave as the app-wide one.
    pub fn set_global(wave: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalWave(wave));
    }

    /// The app-wide wave, when it was installed. `Option` because a test that
    /// builds Home alone has none, and Home then plays the batch as a plain
    /// queue.
    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalWave>().map(|global| global.0.clone())
    }
}
