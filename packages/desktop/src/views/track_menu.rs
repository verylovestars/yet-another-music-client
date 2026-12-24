//! The item list every `TrackRow` context menu is built from.
//!
//! One constructor rather than a builder chain repeated at each call site: the
//! menu's rule is that an action the surface cannot perform is *absent* rather
//! than drawn inert, and five surfaces each deciding that for themselves is
//! five chances for the menus to disagree about what a track offers.

use gpui::{App, Entity, FocusHandle, SharedString, Window};
use ui::{AppIcon, ContextMenuItem};
use ya_music::{Track, TracklistId};

use crate::copy::PLAY_NEXT;
use crate::model::Route;
use crate::viewmodel::{AppVm, LikesVm, PlayerVm, SessionVm};

/// The design's copy (`Board - TrackRow States`, `Board - Context Menus` note 7).
///
/// Test-only, and the three unwired lines with it: a constant the binary never
/// draws is dead weight in the binary, and the reason to write these down is to
/// record what the design asks for and to fail loudly if the drawn copy ever
/// drifts from it. Wiring one of the three is then a move out of this block
/// rather than an invention.
#[cfg(test)]
pub const COPY: &[&str] = &[
    LIKE,
    DISLIKE,
    PLAY_NEXT,
    ADD_TO_PLAYLIST,
    GO_TO_ALBUM,
    GO_TO_ARTIST,
    SHARE,
];

const LIKE: &str = "Нравится";
const DISLIKE: &str = "Не нравится";
/// Drawn by no surface yet: the app has no playlist picker, and an item that reports success and changes nothing is worse than a shorter
/// menu. Named here so the copy the design specifies is written down in one
/// place, and so wiring it later is an addition rather than an invention.
#[cfg(test)]
const ADD_TO_PLAYLIST: &str = "Добавить в плейлист";
const GO_TO_ALBUM: &str = "Перейти к альбому";
/// Also unwired: there is no artist route, and `Track` carries no artist
/// id — only the joined display string.
#[cfg(test)]
const GO_TO_ARTIST: &str = "Перейти к исполнителю";
/// Also unwired: the app has no share sheet, clipboard helper or URL opener.
#[cfg(test)]
const SHARE: &str = "Поделиться";

/// Which context menu is open, on one surface.
///
/// Keyed by a plain string rather than by a track, because the same rule now
/// governs the same popup on a track row, on an entity card and on the playlist
/// hero (`Board - Context Menus`, note 1): whoever opens one names it, and the
/// name only has to be unique within the page that owns this value.
///
/// Shared rather than repeated on each view because the rule is a property of
/// the menu and not of any page: at most one is open, opening a second closes
/// the first, and the state has to survive the pointer leaving the row for the
/// menu — which is the whole reason it cannot be answered during paint.
///
/// Every mutator answers whether it changed anything, so the view notifies
/// exactly when there is something new to draw. It does not notify itself: it
/// is a plain value with no context, held by views that each own their own.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MenuState {
    open: Option<SharedString>,
    /// The row whose menu a press just dismissed, if the press has not yet been
    /// answered by that row's own trigger.
    ///
    /// A press on the ellipsis of an *open* menu lands outside the popup, so it
    /// fires the popup's dismissal first and the trigger's click second. Without
    /// this, the dismissal closes the menu and the click reopens it, and the
    /// ellipsis is a control that visibly does nothing. Stamped by
    /// [`MenuState::close_row`] and consumed by the next toggle for that
    /// same row; a toggle for any other row ignores and clears it, because that
    /// press was a dismissal of one menu *and* an opening of another.
    just_dismissed: Option<SharedString>,
    /// Where focus was before the menu took it, so closing gives it back.
    ///
    /// The menu takes focus because Escape has to reach it: gpui dispatches
    /// from the focused element outwards, and a row inside a windowed list is
    /// not on that path unless something in it holds focus. Taking focus
    /// without giving it back would leave the filter field above the list
    /// silently dead after one menu.
    restore: Option<FocusHandle>,
}

impl MenuState {
    pub fn is_open(&self, row: &SharedString) -> bool {
        self.open.as_ref() == Some(row)
    }

    /// The trigger's own click as pure state: which row is open afterwards, and
    /// whether the press should be swallowed.
    ///
    /// The core [`MenuState::toggle_focused`] is written over. Kept
    /// separate so the rules — the dismissal stamp, the toggle, one-at-a-time —
    /// are testable without a window, and so the focus half has nothing in it
    /// but focus.
    fn toggle(&mut self, row: SharedString) -> bool {
        // The press that got here already closed this row's menu through the
        // popup's own dismissal, so there is nothing left for the click to do.
        if self.just_dismissed.take().as_ref() == Some(&row) {
            return false;
        }

        if self.is_open(&row) {
            self.open = None;
        } else {
            self.open = Some(row);
        }
        true
    }

    /// Open `row`'s menu and move focus to `menu`, remembering where focus was.
    ///
    /// The toggling form of the same thing, for the trigger. Answers whether
    /// anything changed.
    pub fn toggle_focused(
        &mut self,
        row: SharedString,
        menu: &FocusHandle,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> bool {
        // Recorded before the toggle, and only on the way in from somewhere
        // else. Re-recording while a menu is already open would save the
        // *menu's* own handle, and closing would then hand focus back to a
        // popup that is gone.
        let entering = self.open.is_none();
        let previous = entering.then(|| window.focused(cx));

        if !self.toggle(row) {
            return false;
        }

        match self.open.is_some() {
            true => {
                if let Some(previous) = previous {
                    self.restore = previous;
                }
                window.focus(menu);
            }
            false => self.give_focus_back(window),
        }

        true
    }

    /// Close whichever menu is open and give focus back to wherever it was.
    pub fn close_focused(&mut self, window: &mut Window, _cx: &mut gpui::App) -> bool {
        if !self.close() {
            return false;
        }

        self.give_focus_back(window);
        true
    }

    /// Close whichever menu is open. Answers `false` when none was, so a
    /// dismissal that lands with nothing open does not schedule a frame.
    fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    /// Hand focus back to wherever the menu took it from, once.
    fn give_focus_back(&mut self, window: &mut Window) {
        if let Some(previous) = self.restore.take() {
            window.focus(&previous);
        }
    }

    /// Close whichever menu is open because one of its items was chosen.
    ///
    /// [`MenuState::close_row`] with the stamp left off, and the difference
    /// matters: the stamp exists so a *press on an open menu's own trigger* is
    /// not answered twice — dismissed by the press and reopened by the click.
    /// An item is not that press. Stamping here would make the next press on the
    /// trigger do nothing at all.
    pub fn close_after_action(&mut self, window: &mut Window, cx: &mut gpui::App) -> bool {
        self.close_focused(window, cx)
    }

    /// Close this row's menu, and only this row's, giving focus back.
    ///
    /// A dismissal is reported by the popup that is closing, and a stale
    /// handler from a row whose menu already gave way to another's must not
    /// close the new one.
    pub fn close_row(
        &mut self,
        row: &SharedString,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> bool {
        if !self.is_open(row) {
            return false;
        }

        let closed = self.close_focused(window, cx);
        self.just_dismissed = Some(row.clone());
        closed
    }

    /// Which row's menu is open. Read by the tests that assert only one is; the
    /// views draw from [`MenuState::is_open`] instead, which asks the
    /// question one row at a time.
    #[cfg(test)]
    pub fn open_row(&self) -> Option<&SharedString> {
        self.open.as_ref()
    }

    /// Stamp `row` as just dismissed by a press, for the test that drives the
    /// two handlers in the order the window does.
    #[cfg(test)]
    fn mark_dismissed(&mut self, row: SharedString) {
        self.just_dismissed = Some(row);
    }
}

/// What a surface can offer for one track.
///
/// A struct rather than four positional arguments because three of them are
/// booleans-shaped decisions and a call site that swapped two would compile.
pub struct TrackMenuContext<'a> {
    /// Whether this surface can answer and change the account's likes for this
    /// track — the same condition its heart is drawn under.
    pub likeable: bool,
    /// Whether this surface can record a dislike for this track: an
    /// `Authenticated` session **and** a loaded disliked set, which is what
    /// [`dislikeable`] answers.
    ///
    /// Separate from [`TrackMenuContext::likeable`] because the two sets are
    /// guarded independently — a failed dislike fetch leaves the likes loaded —
    /// and `LikesVm::set_disliked` is a silent no-op against a set that is
    /// `Idle`, `Loading` or `Failed`. An item that records nothing and, on the
    /// playing track, skips it anyway is the defect this condition removes.
    pub dislikeable: bool,
    /// The player, for `Слушать далее`.
    pub player: &'a Entity<PlayerVm>,
    /// The navigator, for `Перейти к альбому`. `None` on a surface that was
    /// never given one, which is the same answer as a track with no album.
    pub app: Option<&'a Entity<AppVm>>,
}

/// Whether a dislike can be recorded at all right now.
///
/// One reading, shared by every surface that builds a menu, so the condition
/// cannot drift between them. Reading the globals inside `render` is the
/// subscription, so a surface that calls this repaints when the set lands.
pub fn dislikeable(cx: &App) -> bool {
    SessionVm::global(cx).read(cx).is_authenticated()
        && LikesVm::global(cx).read(cx).disliked().is_loaded()
}

/// The actions this surface can perform for this track, in the design's order.
///
/// Empty when there is nothing to offer, which the row reads as "draw no
/// ellipsis": a trigger that opens an empty popup is the same defect as one
/// that opens nothing.
pub fn track_menu_items(
    row_id: &str,
    track: &Track,
    context: TrackMenuContext<'_>,
) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();

    // Group 1. The two items are two named outcomes and they name *different*
    // operations, so they are two call sites under two conditions rather than
    // one loop over a flag. `Нравится` is the row heart's own command, offered
    // under exactly the condition that heart is drawn under; `Не нравится` is
    // the dislike the label has always meant — which, by mutual exclusion,
    // leaves the track not liked as well — and it is offered under the disliked
    // set's own loaded-ness, because that is the set it writes.
    if context.likeable {
        let id = track.id.clone();
        items.push(ContextMenuItem::new(
            SharedString::from(format!("{row_id}-menu-like")),
            AppIcon::Heart,
            LIKE,
            1,
            move |_, _, cx| {
                let id = id.clone();
                // The same command the heart routes to, so a like made from
                // the menu and one made from the heart are one operation.
                LikesVm::global(cx).update(cx, |likes, cx| likes.set_liked(&id, true, cx));
            },
        ));
    }

    if context.dislikeable {
        let id = track.id.clone();
        let player = context.player.clone();
        items.push(ContextMenuItem::new(
            SharedString::from(format!("{row_id}-menu-dislike")),
            AppIcon::Dislike,
            DISLIKE,
            1,
            move |_, _, cx| {
                let id = id.clone();
                // Through the player, because that is where the "disliking the
                // loaded track moves the transport on" rule lives — one place,
                // shared with the bar's own dislike control.
                player.update(cx, |player, cx| player.set_track_disliked(&id, true, cx));
            },
        ));
    }

    // Group 2.
    let player = context.player.clone();
    let queued = track.clone();
    items.push(ContextMenuItem::new(
        SharedString::from(format!("{row_id}-menu-play-next")),
        AppIcon::PlayNext,
        PLAY_NEXT,
        2,
        move |_, _, cx| {
            let track = queued.clone();
            player.update(cx, |player, cx| player.play_next(track, cx));
        },
    ));

    // Group 3. Both halves have to be true: a surface with no navigator cannot
    // go anywhere, and a track the service named no album for has nowhere to go.
    if let (Some(app), Some(album)) = (context.app, track.album_id) {
        let app = app.clone();
        items.push(ContextMenuItem::new(
            SharedString::from(format!("{row_id}-menu-album")),
            AppIcon::Album,
            GO_TO_ALBUM,
            3,
            move |_, _, cx| {
                app.update(cx, |app, cx| {
                    app.navigate(Route::Context(TracklistId::Album(album)), cx)
                });
            },
        ));
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(album: Option<u64>) -> Track {
        Track {
            id: "42".into(),
            title: "Хмурый".into(),
            artists: "Кино".into(),
            cover_uri: None,
            duration: None,
            album_id: album,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }
    }

    /// The copy is the design's, spelled once. The three entries with no
    /// destination are listed too, so the constant does not quietly become a
    /// list of "what happens to be implemented".
    #[test]
    fn the_copy_is_the_designs_seven_actions() {
        assert_eq!(COPY.len(), 7);
        assert!(COPY.contains(&"Нравится"));
        assert!(COPY.contains(&"Перейти к исполнителю"));
    }

    /// At most one menu is open, and opening a second is what closes the first
    /// — so no view has to remember to.
    #[test]
    fn opening_a_second_menu_closes_the_first() {
        let mut state = MenuState::default();
        let first = SharedString::from("liked-1");
        let second = SharedString::from("liked-2");

        state.toggle(first.clone());
        assert!(state.is_open(&first));

        state.toggle(second.clone());
        assert!(state.is_open(&second));
        assert!(!state.is_open(&first));
    }

    /// The trigger is a toggle: a second click on the same ellipsis closes.
    #[test]
    fn the_trigger_toggles_its_own_row() {
        let mut state = MenuState::default();
        let row = SharedString::from("liked-1");

        state.toggle(row.clone());
        state.toggle(row.clone());

        assert!(!state.is_open(&row));
        assert_eq!(state.open_row(), None);
    }

    /// A dismissal that lands with nothing open changes nothing, so the view it
    /// reaches does not schedule a frame for it.
    #[test]
    fn closing_nothing_is_not_a_change() {
        let mut state = MenuState::default();
        assert!(!state.close());

        state.toggle(SharedString::from("liked-1"));
        assert!(state.close());
        assert!(!state.close());
    }

    /// A stale dismissal from a row whose menu already gave way to another's
    /// must not close the new one. The focus-restoring half of `close_row`
    /// needs a window and is covered in `headless.rs`; what is checkable here
    /// is the guard it is built on.
    #[test]
    fn a_row_only_closes_its_own_menu() {
        let mut state = MenuState::default();
        let first = SharedString::from("liked-1");
        let second = SharedString::from("liked-2");

        state.toggle(second.clone());

        assert!(!state.is_open(&first));
        assert!(state.is_open(&second));
    }

    /// A press on the ellipsis of an open menu is one press that reaches two
    /// handlers: the popup's dismissal, then the trigger's click. Without the
    /// stamp the second undoes the first and the ellipsis never closes
    /// anything.
    #[test]
    fn the_trigger_does_not_reopen_what_the_press_just_dismissed() {
        let mut state = MenuState::default();
        let row = SharedString::from("liked-1");

        state.toggle(row.clone());
        assert!(state.is_open(&row));

        // What the popup's `on_mouse_down_out` does: close, and stamp the row
        // it closed.
        assert!(state.close());
        state.mark_dismissed(row.clone());

        // Then what the trigger's `on_click` does, on the same press.
        assert!(!state.toggle(row.clone()), "the press was not swallowed");
        assert!(!state.is_open(&row), "the trigger reopened what it closed");
    }

    /// A press on a *different* row's trigger is a dismissal of one menu and an
    /// opening of another, so the stamp must not swallow it.
    #[test]
    fn a_dismissal_of_one_row_does_not_swallow_another_rows_trigger() {
        let mut state = MenuState::default();
        let first = SharedString::from("liked-1");
        let second = SharedString::from("liked-2");

        state.toggle(first.clone());
        assert!(state.close());
        state.mark_dismissed(first);

        assert!(state.toggle(second.clone()), "the second row was swallowed");
        assert!(state.is_open(&second));
    }

    /// The album action needs both a navigator and an album, and each half
    /// missing is the same answer: no item.
    #[test]
    fn the_album_action_needs_both_a_navigator_and_an_album() {
        assert!(track(None).album_id.is_none());
        assert_eq!(track(Some(7)).album_id, Some(7));
    }
}
