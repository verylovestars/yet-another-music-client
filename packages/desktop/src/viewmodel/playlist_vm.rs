use std::rc::Rc;

use gpui::{ClipboardItem, Context, Entity, Task};
#[cfg(test)]
use ymapi::ContextDetail;
use ymapi::{ContextRef, YMApi};

use crate::model::{DetailState, seed_from_clock, shuffled};
use crate::viewmodel::{LINK_COPIED, PlayerVm, SessionVm};

/// The playlist screen's fetch state.
///
/// Route-scoped in meaning and singleton in ownership: the shell builds one view
/// and one of these, and every arrival re-points them at another entity. Holding
/// one per visited entity would leak an entity per navigation for a screen that
/// shows exactly one thing at a time.
pub struct PlaylistVm {
    /// Which entity the state below describes. `None` before the first arrival,
    /// which is the state the screen is in while it is not the showing route.
    context: Option<ContextRef>,
    detail: DetailState,
    /// The in-screen filter's text. Owned here rather than in the view because
    /// the rows it selects are state the view renders, not element state.
    query: String,
    player: Entity<PlayerVm>,
    /// Retained: dropping a `Task` cancels the work mid-flight, which is exactly
    /// what a second arrival needs.
    task: Option<Task<()>>,
    /// What the last menu action left to say, if anything.
    ///
    /// One line beside the hero's controls rather than a surface of its own, for
    /// the reason Collection's `notice` is one line above its list: «Поделиться»
    /// changes nothing the user can see, so the only thing that distinguishes it
    /// from a control that does nothing is saying it happened.
    notice: Option<&'static str>,
}

impl PlaylistVm {
    pub fn new(player: Entity<PlayerVm>) -> Self {
        Self {
            context: None,
            detail: DetailState::Loading,
            query: String::new(),
            player,
            task: None,
            notice: None,
        }
    }

    /// Which entity the state describes.
    ///
    /// `#[cfg(test)]`: the view renders from `detail()` and never needs to ask,
    /// and the async guard reads the field directly. Only a test has reason to
    /// assert *which* entity a second arrival left behind.
    #[cfg(test)]
    pub(crate) fn context(&self) -> Option<ContextRef> {
        self.context
    }

    pub fn detail(&self) -> &DetailState {
        &self.detail
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    // --- Commands ---------------------------------------------------------

    /// Command: show one entity, fetching it.
    ///
    /// Resets to `Loading` on **every** arrival, including a return to an entity
    /// this has shown before. There is no cache: showing the previous playlist's
    /// tracks under the new playlist's title for one frame is worse than one
    /// frame of a pending state, and a cache without the identity as its key is
    /// exactly how that defect is written.
    ///
    /// Assigning `self.task` drops whatever was in it, so a slow first response
    /// cannot land after a second arrival has moved on.
    ///
    /// No session branch and no account guard: both detail endpoints answer
    /// without a token, so an anonymous visitor gets the entity rather than a
    /// sign-in wall. The token is passed when there is one only so the request
    /// is identified the same way every other request is.
    pub fn open(&mut self, context: ContextRef, cx: &mut Context<Self>) {
        self.context = Some(context);
        self.detail = DetailState::Loading;
        self.query.clear();
        // A notice is about the entity that was showing, and this is another
        // one.
        self.notice = None;
        cx.notify();

        let token = SessionVm::global(cx).read(cx).account_token();

        self.task = Some(cx.spawn(async move |this, cx| {
            let api = match token {
                Some(token) => YMApi::authenticated(&token),
                None => YMApi::anonymous(),
            };

            let result = match api {
                Ok(api) => api.context_detail(context).await,
                Err(error) => Err(error),
            };

            this.update(cx, |this, cx| {
                // Guarded by identity rather than by ordering: the task is
                // dropped on a second arrival, but a response that had already
                // been handed back would otherwise still be applied to whichever
                // entity is showing now.
                if this.context != Some(context) {
                    return;
                }

                this.detail = DetailState::for_result(result);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Command: try the entity again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        let Some(context) = self.context else {
            return;
        };

        self.open(context, cx);
    }

    /// Command: narrow the visible rows.
    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        self.query = query.into();
        cx.notify();
    }

    /// Command: play the whole entity from the given position.
    ///
    /// The queue is always the entity's **full** ordered track list, whatever the
    /// filter is showing: a filter narrows what is visible, not what is queued,
    /// so playing a filtered row still leaves the rest of the playlist behind it.
    pub fn play_from(&mut self, start: usize, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.detail() else {
            return;
        };

        self.notice = None;

        let ids: Rc<[String]> = detail
            .tracks
            .iter()
            .map(|track| track.id.clone())
            .collect::<Vec<_>>()
            .into();

        if ids.is_empty() {
            return;
        }

        self.player
            .update(cx, |player, cx| player.play_queue(ids, start, cx));
    }

    /// Command: play the entity from its first track.
    pub fn play_all(&mut self, cx: &mut Context<Self>) {
        self.play_from(0, cx);
    }

    /// Command: «Перемешать» — the same full track list, in an order the user
    /// did not choose.
    ///
    /// The full list for [`PlaylistVm::play_from`]'s reason: the filter narrows
    /// what is visible, not what is queued. Shuffling what happens to be typed
    /// into a filter field would be a different feature.
    pub fn shuffle_all(&mut self, cx: &mut Context<Self>) {
        let ids = self.queue_ids();

        if ids.is_empty() {
            return;
        }

        // A notice describes the action that raised it, and this is another one.
        // Left standing, «Ссылка скопирована» would sit beside the controls
        // through every later action as though it were about that one.
        self.notice = None;

        self.player.update(cx, |player, cx| {
            player.play_queue(shuffled(&ids, seed_from_clock()).into(), 0, cx)
        });
    }

    /// Command: «Слушать далее» — this entity queued after the current track,
    /// in its own order, starting nothing.
    pub fn play_next_all(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.detail() else {
            return;
        };

        // Ids, because that is what a queue is. The panel's metadata cache is
        // dropped by the insertion anyway and refetched from `upcoming()`.
        let ids: Rc<[String]> = detail
            .tracks
            .iter()
            .map(|track| track.id.clone())
            .collect::<Vec<_>>()
            .into();
        self.notice = None;

        self.player
            .update(cx, |player, cx| player.play_next_all(ids, cx));
    }

    /// Command: «Поделиться» — this entity's public address on the clipboard.
    ///
    /// Answers whether there was an entity to share, so the view can raise its
    /// notice on the one path where something happened. A screen with nothing
    /// loaded draws no «⋯» at all, so the `false` arm is unreachable from the
    /// interface and exists so this is a total function rather than a panic
    /// waiting for a fifth caller.
    pub fn share(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(context) = self.context else {
            return false;
        };

        cx.write_to_clipboard(ClipboardItem::new_string(ymapi::share_url(context)));
        self.notice = Some(LINK_COPIED);
        cx.notify();
        true
    }

    /// The entity's full ordered id list, empty when nothing is loaded.
    fn queue_ids(&self) -> Vec<String> {
        self.detail
            .detail()
            .map(|detail| detail.tracks.iter().map(|track| track.id.clone()).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
impl PlaylistVm {
    /// Put a loaded entity in place with no network round-trip.
    ///
    /// The same seam `CollectionVm::load_for_test` is, and for the same reason:
    /// `open` fetches through `YMApi`, which no test has a service for, so this
    /// is the only way a test can render a screen that actually has rows on it.
    /// The task field is cleared with the state, so an in-flight fetch cannot
    /// land on top of what a test just put there.
    pub fn load_for_test(&mut self, detail: ContextDetail, cx: &mut Context<Self>) {
        self.context = Some(detail.context);
        self.task = None;
        self.detail = DetailState::Loaded(Box::new(detail));
        cx.notify();
    }
}
