use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Bounds, BoxShadow, ClickEvent, Context, Corner, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, ParentElement, Pixels, Render, SharedString, Size, StatefulInteractiveElement,
    Styled, StyledImage, Window, canvas, div, img, point, px, relative, rgba, svg,
};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, AxisLockedScroll as _, ContextMenu, ContextMenuItem, ScrollAxis, TRACK_ROW_HEIGHT,
    TypeScaleExt as _, VerticalOnly as _, format_duration, theme,
};
use ya_music::CoverSize;

use crate::model::{PlayState, PlaybackFault, RepeatMode, TrackIdSet};
use crate::viewmodel::{AppVm, LikesVm, PlayerVm, SessionVm};
use crate::views::{MenuState, TrackMenuContext, dislikeable, track_menu_items};
use crate::windowed::{ItemSizes, reached_end};

/// Copy the design draws for the state with no track loaded (board
/// "Player bar: состояния").
pub(crate) const EMPTY_TITLE: &str = "Ничего не играет";
pub(crate) const EMPTY_ARTIST: &str = "Выберите трек или включите волну";

/// Copy this change adds: the queue panel is an extension the design does not
/// draw, recorded in the change's `design.md`.
pub(crate) const QUEUE_TITLE: &str = "Очередь";
pub(crate) const QUEUE_EMPTY: &str = "Очередь пуста";
/// Shown while the queued ids' titles are being fetched — the queue is known,
/// its metadata is not.
pub(crate) const QUEUE_LOADING: &str = "Загружаем очередь";

/// Zone widths (`Board - Player States`).
const NOW_PLAYING_WIDTH: Pixels = px(325.);
const OUTPUT_WIDTH: Pixels = px(240.);

/// The Transport's own width: `6 × 32` hit frames, the 44 play circle and six
/// 6 px gaps — 272, which is what the row measures when nothing squeezes it.
///
/// It is the zone's *minimum*, not a fixed width: the zone still fills what the
/// two side zones leave, and the controls are centred inside it. Below the
/// width that leaves 272, the deficit is taken from NowPlaying and Output
/// instead, because a squeezed transport is a row of controls that overlap each
/// other and the design has no narrow form of it.
const TRANSPORT_WIDTH: Pixels = px(272.);
/// How far the two flexible zones may be squeezed before the bar simply clips
/// them. NowPlaying keeps its 50 cover, the 8 gap and enough for a truncated
/// title; Output keeps its volume track and the glyphs nearest it, and loses
/// `mic-vocal` first because the row is right-aligned.
const NOW_PLAYING_MIN_WIDTH: Pixels = px(170.);
const OUTPUT_MIN_WIDTH: Pixels = px(120.);

/// The gap between the cover and the metadata (`Board - Player States`): 8, and
/// not `space-s 10`, which is the nearest token and the wrong number.
const NOW_PLAYING_GAP: Pixels = px(8.);

/// The bar's two rows. 4 + 50 + 2 + 12 + 2 = 70, which is
/// [`theme::PLAYER_BAR_HEIGHT`] exactly, so the frame neither overflows the
/// shell's mount nor leaves slack inside it.
const MAIN_ROW_HEIGHT: Pixels = px(50.);
const PROGRESS_ROW_HEIGHT: Pixels = px(12.);
/// The bar's own padding and gaps. Written as the design's numbers rather than
/// as tokens: 2, 4, 6, 11 and 12 are not `space-*` values, and inventing a
/// token between two existing ones for a one-off surface is what
/// *Numeric tokens are the design's whole pixel values* forbids.
const BAR_GAP: Pixels = px(2.);
const BAR_PAD_TOP: Pixels = px(4.);
const BAR_PAD_BOTTOM: Pixels = px(2.);
const BAR_PAD_X: Pixels = px(12.);
const TRANSPORT_GAP: Pixels = px(6.);
const OUTPUT_GAP: Pixels = px(11.);

/// The row id the bar's one context menu is opened under.
///
/// Deliberately not keyed to the loaded track: see [`Player::render`].
const MENU_ROW: &str = "player-bar";

/// The NowPlaying cover, 50 square at `radius-m`.
const COVER: Pixels = px(50.);

/// What a hovered control dims to. The hover affordance is the *only* thing
/// that moves a glyph off its designed tint; at rest every glyph on the bar
/// paints at full opacity.
const HOVER_OPACITY: f32 = 0.7;

/// Track geometry. Both the progress and the volume tracks are an `h_flex` with
/// a fractional fill and a `flex_1` remainder — no stacking, which GPUI could
/// not give us anyway. The two differ only in height, so the height is a
/// parameter and the radius is not.
const PROGRESS_TRACK_HEIGHT: Pixels = px(3.);
const VOLUME_TRACK_HEIGHT: Pixels = px(4.);
const TRACK_RADIUS: Pixels = px(2.);
const VOLUME_WIDTH: Pixels = px(60.);

/// The seek-hover overrides the design draws on the progress row (board
/// `Board - Player States`, state «Наведение на шкалу · точное перемещение»).
///
/// The track grows 3 → 8 and the thumb is 12 across — exactly the progress
/// row's height, so the ring fits the hit area without changing the layout.
/// The design names an 8 px `accent` ellipse with a 2 px `bg-player` *stroke*,
/// and GPUI's `border_2()` insets rather than grows, which would leave a 4 px
/// core; the ring is drawn outward instead, as a 12 px box holding an 8 px one.
const PROGRESS_TRACK_HOVER_HEIGHT: Pixels = px(8.);
const SEEK_THUMB: Pixels = px(12.);
const SEEK_THUMB_CORE: Pixels = px(8.);

/// The two popups the hovered row draws: 50×20 each.
const POPUP_WIDTH: Pixels = px(50.);
const POPUP_HEIGHT: Pixels = px(20.);
/// How far above the *bar frame's* bottom edge the popups' bottom edge sits.
///
/// Derived, not measured: the bar's bottom padding is 2 and the progress row is
/// 12, so the row spans 2..14 above the frame's bottom; an 8 px track centred in
/// that row spans 4..12. A popup bottom at 13 therefore sits 1 px above the
/// track's top edge, which is what the export draws.
///
/// It clears the track but not the row: 13 is inside the row's 2..14, so the
/// pills overlap the hit area's top pixel. That costs nothing, because a pill
/// carries no id, no `occlude` and no handler — it is inert paint and cannot
/// take the hover that produced it.
///
/// Measured off the bar frame and not off the view's root: the root is
/// `size_full()` while the frame is a fixed [`theme::PLAYER_BAR_HEIGHT`] child,
/// so a `bottom()` on the root would follow the *window's* bottom edge and, in
/// any window taller than the bar, paint the pills far below the track.
const POPUP_BOTTOM: Pixels = px(13.);

/// The transport's play circle, and the hit frame every other control in that
/// row is centred inside.
const PLAY_BUTTON: Pixels = px(44.);
const HIT_TARGET: Pixels = px(32.);

const QUEUE_PANEL_WIDTH: Pixels = px(300.);
/// How tall the queue panel's row area may grow before it scrolls.
///
/// The panel floats above the bar, so it cannot simply fill the window: an
/// unbounded one laid out a row per queued track and clipped all but the first
/// few, which drew work nobody could reach. Six rows plus a little is as much
/// as it can show above the bar on the smallest window this app opens.
const QUEUE_ROWS_MAX_HEIGHT: Pixels = px(320.);

/// The transport bar pinned to the bottom of the window.
///
/// Holds no transport state of its own: it all lives on [`PlayerVm`] so that
/// surfaces other than this bar can read and drive it.
pub struct Player {
    vm: Entity<PlayerVm>,
    /// The navigator, so the title's `⋯` can offer `Перейти к альбому` for the
    /// track it is playing — the one surface where "where is this from?" is
    /// asked with no list on screen to answer it.
    app: Entity<AppVm>,
    /// Whether the title's context menu is open. The app's one menu rule,
    /// shared with every other surface that opens this popup.
    menu: MenuState,
    /// The focus the open menu takes, so Escape reaches it.
    menu_focus: FocusHandle,
    /// The progress track's bounds, recorded during paint so a click can be
    /// mapped to a position. GPUI hands a mouse handler a window coordinate and
    /// not the element it hit, so the bounds have to be captured.
    progress_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The bar's own painted bounds, recorded the same way.
    ///
    /// An absolutely positioned child's `left` is measured from its parent's
    /// origin, while the pointer and the recorded track are window coordinates;
    /// recording the root's origin is what keeps "the bar is mounted at the
    /// window's full width" a fact about the mount rather than an assumption
    /// inside the popups' arithmetic.
    root_bounds: Rc<Cell<Bounds<Pixels>>>,
    volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The pointer's **window** x while it is inside the progress row, `None`
    /// otherwise.
    ///
    /// A plain field and not an `Rc<Cell<..>>` like the two above: its whole
    /// purpose is to change what is painted, so every write has to be paired
    /// with a `cx.notify()` of this view's own — the ViewModel knows nothing
    /// about a hover and will not notify on our behalf. It is render-local
    /// interaction state, the same class as `dragging_volume`, and the
    /// ViewModel must not learn about it.
    seek_hover: Option<Pixels>,
    /// Whether a volume drag is in progress. Render-local interaction state.
    dragging_volume: Rc<Cell<bool>>,
    /// The queue panel's scroll position. Render-local, like every other scroll
    /// handle in the app: it is meaningless once the panel is gone.
    ///
    /// A windowed list's handle, because the panel's rows are windowed: the
    /// list handles its own wheel events and derives the visible range from
    /// this offset. `Deref`s to `ScrollHandle`, so a reset is the same call
    /// every other surface makes.
    queue_scroll: VirtualListScrollHandle,
    /// Item sizes for the queue panel's windowed list, memoised on the row
    /// count that built them.
    ///
    /// One `Size` per row, so rebuilding it in `render` would be a
    /// queue-length-sized allocation every frame — panel open or not. The memo
    /// is [`crate::windowed::ItemSizes`], the same one Collection and search
    /// keep; this list is nothing but rows, so it declares no extras at either
    /// end.
    queue_sizes: ItemSizes,
    /// Test-only: how many queue rows the windowed builder was asked to build
    /// on the last frame.
    ///
    /// Not observable state — nothing reads it but a `#[gpui::test]`, and
    /// writing it cannot change what anything renders. It exists because the
    /// window bound is otherwise checkable only by eye, and that is exactly the
    /// kind of property that regresses silently.
    #[cfg(test)]
    queue_built_rows: Rc<Cell<usize>>,
}

impl Player {
    pub fn new(vm: Entity<PlayerVm>, app: Entity<AppVm>, cx: &mut Context<Self>) -> Self {
        Self {
            vm,
            app,
            menu: MenuState::default(),
            menu_focus: cx.focus_handle(),
            progress_bounds: Rc::new(Cell::new(Bounds::default())),
            root_bounds: Rc::new(Cell::new(Bounds::default())),
            volume_bounds: Rc::new(Cell::new(Bounds::default())),
            seek_hover: None,
            dragging_volume: Rc::new(Cell::new(false)),
            queue_scroll: VirtualListScrollHandle::new(),
            queue_sizes: ItemSizes::default(),
            #[cfg(test)]
            queue_built_rows: Rc::new(Cell::new(0)),
        }
    }

    /// Test-only: how many queue rows the windowed builder was asked for on the
    /// last frame.
    #[cfg(test)]
    pub(crate) fn queue_built_rows(&self) -> usize {
        self.queue_built_rows.get()
    }

    /// Test-only: which row the bar's one menu is open for, if any.
    ///
    /// The row is the constant [`MENU_ROW`], so this answers "is the menu open"
    /// — and, after a track change under an open menu, whether the state that
    /// draws it survived.
    #[cfg(test)]
    pub(crate) fn menu_open_for_test(&self) -> Option<SharedString> {
        self.menu.open_row().cloned()
    }

    /// Test-only: the pointer x the seek-hover state is holding.
    ///
    /// Absence is asserted through this rather than through `debug_bounds`,
    /// which accumulates across frames and so keeps answering for anything that
    /// has ever painted in the window.
    #[cfg(test)]
    pub(crate) fn seek_hover_for_test(&self) -> Option<Pixels> {
        self.seek_hover
    }

    fn toggle_play(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // The command owns both the mutation and the notify. Updating a
        // *different* entity from inside this one's context is not re-entrant.
        self.vm.update(cx, |vm, cx| vm.toggle_play(cx));

        // Capability is re-read whenever the transport starts, so the limit the
        // seek clamp reads reflects the current session rather than a verdict
        // from an older one.
        let Some(track_id) = self.vm.read(cx).track().map(|track| track.id.clone()) else {
            return;
        };

        SessionVm::global(cx).update(cx, |session, cx| session.evaluate_playback(&track_id, cx));
    }

    fn previous_track(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.previous_track(cx));
    }

    fn next_track(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.vm.update(cx, |vm, cx| vm.next_track(cx));
    }

    /// Command: the `⋯`'s own click, which is a toggle.
    ///
    /// Takes the window because opening moves focus to the popup: Escape is
    /// dispatched from the focused element outwards, and the bar is not on that
    /// path unless something in it holds focus.
    fn toggle_menu(&mut self, row: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.menu_focus.clone();
        if self.menu.toggle_focused(row, &focus, window, cx) {
            cx.notify();
        }
    }

    /// Command: close the open menu because one of its items was chosen.
    ///
    /// Not [`Self::close_menu`]: that one stamps the row so its own trigger does
    /// not reopen what the press dismissed, and an item is not that press.
    fn close_menu_after_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_after_action(window, cx) {
            cx.notify();
        }
    }

    /// Command: close the menu, for a press outside it or an Escape.
    fn close_menu(&mut self, row: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_row(row, window, cx) {
            cx.notify();
        }
    }

    /// Toggle the loaded track's like.
    ///
    /// The command lives on [`LikesVm`], because the bar is one of three
    /// surfaces drawing this heart and the answer has to be the same in all
    /// three. Updating a *different* entity from inside this one's context is
    /// not re-entrant.
    fn toggle_like(&mut self, id: &str, cx: &mut Context<Self>) {
        LikesVm::global(cx).update(cx, |likes, cx| likes.toggle(id, cx));
    }

    /// Make sure both opinion sets are on their way, so the hearts drawn this
    /// frame are answering from real sets rather than from `Idle`.
    ///
    /// The session watch armed in `AppLayout::new` loads on the transition to
    /// `Authenticated`, which covers signing in while the app is running. This
    /// covers the frame where the bar finds itself already signed in and no
    /// transition is coming.
    ///
    /// Only from `Idle`, and deliberately: [`LikesVm::ensure_loaded`] treats a
    /// previous `Failed` as retryable, so calling it unconditionally from
    /// `render` would turn one failed fetch into one request per frame. Until
    /// something else clears it the bar draws no heart, because a set that
    /// never loaded can answer no click.
    ///
    /// Both sets are asked, and either one being `Idle` is enough to defer the
    /// call: the two are guarded independently inside `ensure_loaded`, so a
    /// liked set that already loaded issues no second request while the disliked
    /// set still gets its first. Reading only the liked half here would leave a
    /// bar whose likes loaded and whose dislikes failed with no way back.
    ///
    /// Through `cx.defer`, because this runs inside `render` and updating
    /// another entity there is a mutation during the draw phase — which GPUI
    /// discards silently.
    fn ensure_likes_loaded(&self, cx: &mut Context<Self>) {
        if !SessionVm::global(cx).read(cx).is_authenticated() {
            return;
        }

        let likes = LikesVm::global(cx);
        let settled =
            |state: &TrackIdSet| state.is_loaded() || state.is_loading() || state.has_failed();
        let vm = likes.read(cx);

        if settled(vm.liked()) && settled(vm.disliked()) {
            return;
        }

        cx.defer(move |cx| {
            likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
        });
    }
}

/// The fraction of `bounds`' width that `x` sits at, clamped to `0.0..=1.0`.
fn fraction_at(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width);
    if width <= 0. {
        return 0.;
    }

    ((f32::from(x) - f32::from(bounds.origin.x)) / width).clamp(0., 1.)
}

/// What the seek-hover state names, for one pointer position.
pub(crate) struct SeekPreview {
    /// The time under the pointer, for the Current Time popup's text.
    pub(crate) time: Duration,
    /// The popup's left edge, relative to the container's origin.
    pub(crate) left: Pixels,
}

/// The time under `pointer_x` and where the Current Time popup goes.
///
/// Pure, and the one piece of this state a rendered test cannot pin cheaply: a
/// headless test can see *that* a popup painted, not that its left edge stopped
/// exactly at the track's end.
///
/// `time` is derived through [`fraction_at`] — the very function the click
/// handler uses — so the label and a click at the same x cannot drift apart.
/// `left` centres the popup on the pointer and then clamps it into the track,
/// low bound applied *last* so a track narrower than the popup pins the popup to
/// the track's left edge instead of inverting the range.
pub(crate) fn seek_preview(
    track: Bounds<Pixels>,
    container: Bounds<Pixels>,
    pointer_x: Pixels,
    duration: Duration,
) -> SeekPreview {
    let centred = f32::from(pointer_x) - f32::from(POPUP_WIDTH) / 2.;
    let high = f32::from(track.right()) - f32::from(POPUP_WIDTH);
    let low = f32::from(track.left());

    SeekPreview {
        time: duration.mul_f32(fraction_at(track, pointer_x)),
        // The pointer and the track are window coordinates; an absolute `left`
        // is measured from the parent's origin, so the container's origin comes
        // off at the end.
        left: px(centred.min(high).max(low) - f32::from(container.origin.x)),
    }
}

/// The End Time popup's left edge, relative to the container's origin.
///
/// Right-aligned to the track's right end and nothing else: this popup names the
/// whole track, so the pointer does not move it.
fn end_popup_left(track: Bounds<Pixels>, container: Bounds<Pixels>) -> Pixels {
    let high = f32::from(track.right()) - f32::from(POPUP_WIDTH);
    // The same low clamp [`seek_preview`] carries, for the same reason: a track
    // narrower than the popup would otherwise put the pill's left edge before
    // the track's left end.
    let low = f32::from(track.left());

    px(high.max(low) - f32::from(container.origin.x))
}

/// A track with a fractional fill: `h_flex` of a sized fill plus a `flex_1`
/// remainder, which is the construction the design's own notes prescribe.
///
/// The height is a parameter because the design gives the progress track 3 px
/// and the volume track 4; the radius is 2 for both, so it is not.
fn filled_track(
    filled: f32,
    height: Pixels,
    fill: gpui::Hsla,
    background: gpui::Hsla,
    bounds: &Rc<Cell<Bounds<Pixels>>>,
) -> impl IntoElement {
    let bounds = bounds.clone();

    v_flex()
        .w_full()
        .child(
            // Records where the track sits, so a click can be mapped onto it.
            // Zero height, full width, above the track in a column: it takes no
            // vertical space and its horizontal bounds are the track's, so no
            // absolute positioning is needed to measure.
            canvas(move |painted, _, _| bounds.set(painted), |_, _, _, _| {})
                .w_full()
                .h(px(0.)),
        )
        .child(
            h_flex()
                .w_full()
                .h(height)
                .rounded(TRACK_RADIUS)
                .bg(background)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(filled))
                        .rounded(TRACK_RADIUS)
                        .bg(fill),
                )
                .child(div().h_full().flex_1()),
        )
}

/// A transport control: a transparent hit target around a tinted glyph.
///
/// GPUI's `svg` paints with its own computed text colour rather than inheriting
/// one, so the tint is applied to the glyph and not to the surrounding button.
fn control(
    id: impl Into<ElementId>,
    icon: AppIcon,
    size: Pixels,
    color: impl Into<gpui::Hsla>,
) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id(id)
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        // Full opacity at rest, dimmed on hover. A resting ramp of 0.9 was a
        // second, invisible tint on top of the design's: `text-on-dark` at 0.9
        // is not `text-on-dark`, and the row then drew its wired glyphs and its
        // inert ones — which paint at 1.0 — in two different colours.
        .hover(|this| this.opacity(HOVER_OPACITY))
        .child(svg().path(icon.path()).size(size).text_color(color))
}

/// A glyph the design draws and this change gives no behaviour.
///
/// A bare `svg()` and nothing else: no id, so there is no interactive element
/// at all; no listener; no cursor; no hover ramp; no tooltip. A pointer cursor
/// over something that does nothing is a promise the app breaks on click, and
/// hover feedback is the same promise with a shorter fuse. It is deliberately
/// *not* styled as disabled either — a disabled control says "not now", and the
/// truth here is "not implemented", which the user has no way to change.
///
/// The tint is still set, because `svg()` rasterises to an alpha mask and a
/// glyph that names no colour paints nothing at all.
///
/// `_selector` is a test-only handle on where the glyph paints. It registers no
/// hitbox and no listener — `debug_selector` only records bounds — so the glyph
/// stays exactly as inert as it reads, and a test can now click *where it is*
/// rather than guess.
fn inert_glyph(
    icon: AppIcon,
    size: Pixels,
    color: impl Into<gpui::Hsla>,
    _selector: &'static str,
) -> gpui::Svg {
    let glyph = svg()
        .path(icon.path())
        .size(size)
        .flex_none()
        .text_color(color);

    #[cfg(test)]
    let glyph = glyph.debug_selector(move || _selector.to_string());

    glyph
}

/// Whether the transport draws a like control, and in which state.
///
/// Absent is a real answer and not a styling of Present: with no track loaded
/// there is nothing to like, an anonymous session has no library to put it in,
/// and a liked set that has not loaded has no membership to flip — so in all
/// three the control is *not rendered* rather than rendered dimmed or rendered
/// inert. A disabled heart in the bar would advertise an account the user does
/// not have, and a heart drawn over an unloaded set would swallow every click
/// in silence, because [`LikesVm::toggle`] is a no-op against a set that is not
/// `Loaded`.
///
/// `Present` carries the id it would toggle, because that is the only thing the
/// click needs and carrying it here keeps the decision and the action from
/// disagreeing about which track the heart belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LikeControl {
    /// No control at all: no loaded track, an anonymous session, or a liked set
    /// that is not loaded.
    Absent,
    /// A control for the loaded track. `liked` chooses both the glyph and the
    /// tint, so the two cannot drift apart.
    Present { id: String, liked: bool },
}

impl LikeControl {
    /// The id to toggle and the state to draw, or `None` when there is no
    /// control. Shaped for `when_some`, so absence is expressed by building no
    /// element at all rather than by a second branch that builds a disabled one.
    fn into_parts(self) -> Option<(String, bool)> {
        match self {
            Self::Absent => None,
            Self::Present { id, liked } => Some((id, liked)),
        }
    }
}

/// Decide whether the like control exists this frame.
///
/// A pure function, like [`secondary_line`] beside it, so the guard is checkable
/// without a window — which is the only way to assert *absence* rather than
/// assert that something inert was drawn.
///
/// The whole liked set is taken rather than a pre-computed `liked` flag, so the
/// two things the decision needs — is the set loaded, and is this id in it —
/// come from one value and cannot be passed in disagreeing with each other.
pub(crate) fn like_control(
    track: Option<&str>,
    authenticated: bool,
    likes: &TrackIdSet,
) -> LikeControl {
    match (track, authenticated && likes.is_loaded()) {
        (Some(id), true) => LikeControl::Present {
            id: id.to_string(),
            liked: likes.contains(id),
        },
        _ => LikeControl::Absent,
    }
}

/// Decide whether the transport draws a dislike control this frame, and for
/// which id.
///
/// The same three questions [`like_control`] asks — is there a track, is there
/// an account, has the set answered — read against the **disliked** set, which
/// is the set this control renders from. In practice the two coincide, because
/// one `ensure_loaded` starts both fetches; if they ever diverge, this is the
/// binding condition, because it is what the glyph reads.
///
/// Shaped as `when_some` parts rather than as a second enum: absence here is
/// expressed by building no element at all, and the pair `(id, disliked)` is
/// everything the click and the tint need.
pub(crate) fn dislike_control(
    track: Option<&str>,
    authenticated: bool,
    disliked: &TrackIdSet,
) -> Option<(String, bool)> {
    match (track, authenticated && disliked.is_loaded()) {
        (Some(id), true) => Some((id.to_string(), disliked.contains(id))),
        _ => None,
    }
}

/// What the line under the title says: the fault, the artists, or the empty
/// state's copy.
///
/// The design has no pill of any kind and always draws the Output cluster, so
/// the three-way `output_slot` this replaces had nothing left to rank — but
/// deleting the fault surface with it would mean a stream that would not start
/// says nothing at all, which is the one outcome none of the old slot's
/// occupants was allowed to produce. The fault takes this line instead, so the
/// bar's geometry is *identical* whether or not playback failed: no element
/// appears, disappears or resizes.
///
/// Pure, so the precedence is assertable in an ordinary test with no window;
/// and one function, so what is drawn and what is checked cannot disagree.
pub(crate) fn secondary_line(artist: Option<&str>, fault: Option<PlaybackFault>) -> &str {
    match (fault, artist) {
        (Some(fault), _) => fault.message(),
        (None, Some(artist)) => artist,
        (None, None) => EMPTY_ARTIST,
    }
}

/// The title row's `⋯` and the popup it opens, or `None` when no track is
/// loaded.
///
/// A trigger that opens nothing is the same defect as one that opens an empty
/// popup, which is why absence is a value here rather than a disabled glyph.
struct TitleMenu {
    /// Names both the popup's debug selector (`{id}-popup`) and the row this
    /// bar's [`MenuState`] tracks.
    id: SharedString,
    items: Vec<ContextMenuItem>,
    open: bool,
    focus: FocusHandle,
}

impl Render for Player {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading the ViewModel here is the subscription: it registers `vm` as a
        // dependency of the window, so a command's notify redraws this bar with
        // no explicit observation.
        let vm = self.vm.read(cx);
        let play_state = vm.play_state();
        let track = vm.track().cloned();
        let progress = vm.progress();
        let volume = vm.volume();
        let repeat = vm.repeat();
        let shuffle = vm.shuffle();
        let queue_visible = vm.queue_visible();
        // The loaded track's whole length: what the End Time popup names, and
        // what the Current Time popup's fraction is taken of. `None` is the
        // state with no track loaded, in which the hover treatment still draws
        // and neither popup does.
        let duration = vm.duration();
        // A refcount bump, not a copy of every summary. This ends the borrow on
        // the context just as `to_vec()` did, but a play-all over a large
        // library makes this list thousands of entries and it was being deep
        // copied on every frame, panel open or not.
        let queue = vm.queue();
        let upcoming = vm.upcoming_count();
        let fault = vm.fault();

        let tokens = theme::tokens(cx);

        // Read, not written: `render` may not mutate state, because a redraw
        // requested during the draw phase is discarded. Leaving the row clears
        // this through `on_hover(false)`, and leaving the *window* — the common
        // path, the row being 2 px from the bar's bottom edge — through the
        // window-level `MouseExitEvent` listener registered below.
        let track_bounds = self.progress_bounds.get();
        let seek_hover = self.seek_hover;

        // Asked for here rather than in a constructor, because the bar outlives
        // every session the app has and the set has to follow the account.
        // Deferred, so the request leaves after the draw phase rather than
        // during it.
        self.ensure_likes_loaded(cx);

        // Reading the liked set's entity is the subscription, exactly as the
        // reads above are: a toggle made on any other surface repaints this
        // heart with no observation registered anywhere. The global holds the
        // *entity*, and it is reading that entity that subscribes this bar to
        // it — a global's own value is not tracked.
        let authenticated = SessionVm::global(cx).read(cx).is_authenticated();
        let track_id = track.as_ref().map(|track| track.id.as_str());
        let likes = LikesVm::global(cx).read(cx).liked().clone();
        let likeable = authenticated && likes.is_loaded();
        let like = like_control(track_id, authenticated, &likes);
        // Read from the disliked set, which the same entity owns and the same
        // read subscribes this bar to.
        let dislike = dislike_control(
            track_id,
            authenticated,
            LikesVm::global(cx).read(cx).disliked(),
        );

        // The line under the title, decided once for the frame by the pure
        // function the test reads.
        let secondary =
            secondary_line(track.as_ref().map(|track| track.artists.as_str()), fault).to_string();

        // The app's one track menu, for the track this bar is playing. Built
        // here because it needs the player and the navigator, both of which the
        // zone builder below would otherwise have to be handed.
        let menu = track.as_ref().map(|track| {
            // The bar has one menu and it belongs to *the bar*, not to a track:
            // an id keyed to the loaded track stranded `MenuState` whenever the
            // track changed under an open menu — an auto-advance left `open`
            // holding an id nothing renders any more, so the popup vanished,
            // focus stayed parked on `menu_focus`, Escape had no popup to reach
            // and the next press on the `⋯` did not reopen it. A stable id
            // makes the open menu simply follow the track the bar is playing.
            let id = SharedString::from(MENU_ROW);

            TitleMenu {
                items: track_menu_items(
                    &id,
                    track,
                    TrackMenuContext {
                        likeable,
                        dislikeable: dislikeable(cx),
                        player: &self.vm,
                        // The shell owns the navigator, so unlike Search this
                        // bar can offer `Перейти к альбому`.
                        app: Some(&self.app),
                    },
                ),
                open: self.menu.is_open(&id),
                focus: self.menu_focus.clone(),
                id,
            }
        });

        let play_icon = match play_state {
            PlayState::Paused => AppIcon::Play,
            PlayState::Playing => AppIcon::Pause,
        };

        // Taken before the tree is built, so the panel's closure borrows
        // nothing of `self`: the windowed list outlives the frame that made it
        // and reads its rows back through the ViewModel.
        let queue_sizes = self
            .queue_sizes
            .get(&[], queue.len(), TRACK_ROW_HEIGHT, &[]);
        let queue_scroll = self.queue_scroll.clone();
        let vm_handle = self.vm.clone();

        let root_bounds = self.root_bounds.clone();

        v_flex()
            .relative()
            .size_full()
            // Records where the bar sits, so an absolutely positioned popup's
            // `left` can be made relative to this origin. Zero height and full
            // width, exactly as `filled_track`'s recorder is: it takes no
            // vertical space and changes no layout.
            //
            // Its paint closure is also where the window-level mouse-exit
            // listener is registered: `Window::on_mouse_event` asserts the paint
            // phase, and `render` runs in the layout phase, so a canvas is the
            // only place in a view that can reach it.
            .child(
                canvas(move |painted, _, _| root_bounds.set(painted), {
                    let this = cx.entity().downgrade();

                    move |_, _, window, _| {
                        let for_move = this.clone();
                        let this = this.clone();

                        // GPUI delivers `MouseExitEvent` to every window-level
                        // listener regardless of hit testing, which is the only
                        // way this bar hears about a pointer that left through
                        // the window's own edge. `on_hover(false)` cannot: it
                        // rides on `MouseMoveEvent`, and there is no move to the
                        // outside of the window.
                        window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                            if phase != gpui::DispatchPhase::Bubble {
                                return;
                            }

                            // Consumes nothing: the exit is not "handled", it is
                            // only observed, so no `stop_propagation`.
                            this.update(cx, |player, cx| {
                                // The drag ends with the pointer: the window
                                // never hears the release that happened outside
                                // it, so a drag left standing here came back on
                                // the next hover still rewriting the volume.
                                let was_dragging = player.dragging_volume.replace(false);

                                if player.seek_hover.take().is_some() || was_dragging {
                                    cx.notify();
                                }
                            })
                            .ok();
                        });

                        // The volume drag's own move. Registered at the window
                        // rather than on the bar frame because a window-level
                        // listener is dispatched with no hit testing at all
                        // (`gpui-0.2.2/src/window.rs:3676-3714`), so it hears a
                        // pointer that has left the 70 px bar — which the frame's
                        // `on_mouse_move` could not, that firing only while its
                        // own element is hovered.
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if phase != gpui::DispatchPhase::Bubble {
                                return;
                            }

                            // A mouse-up swallowed by another surface leaves
                            // `dragging_volume` set. Without the button check
                            // every later move over the window would rewrite the
                            // volume, so the button — not the flag alone — is
                            // what says a drag is live.
                            if event.pressed_button != Some(MouseButton::Left) {
                                return;
                            }

                            for_move
                                .update(cx, |player, cx| {
                                    if !player.dragging_volume.get() {
                                        return;
                                    }

                                    let level =
                                        fraction_at(player.volume_bounds.get(), event.position.x);
                                    player.vm.update(cx, |vm, cx| vm.set_volume(level, cx));
                                })
                                .ok();
                        });
                    }
                })
                .w_full()
                .h(px(0.)),
            )
            .child(
                // The frame is *vertical*: a 50 px row of three zones over a
                // full-bleed progress row. The arithmetic closes exactly on
                // `PLAYER_BAR_HEIGHT`, so the shell's mount is unchanged.
                v_flex()
                    .id("player")
                    // No move handler here: the drag is followed by the
                    // window-level listener registered in the canvas above,
                    // because a handler on this frame stopped at the bar's own
                    // 70 px edge exactly as the strip's stopped at 60 px.
                    .w_full()
                    .h(theme::PLAYER_BAR_HEIGHT)
                    .gap(BAR_GAP)
                    .pt(BAR_PAD_TOP)
                    .pb(BAR_PAD_BOTTOM)
                    .px(BAR_PAD_X)
                    .rounded(theme::RADIUS_L)
                    .bg(tokens.bg_player)
                    .child(
                        h_flex()
                            .w_full()
                            .h(MAIN_ROW_HEIGHT)
                            .flex_none()
                            .items_center()
                            .gap(theme::SPACE_M)
                            .child(now_playing(track.as_ref(), &secondary, menu, &tokens, cx))
                            .child(transport(
                                play_icon, repeat, shuffle, like, dislike, &tokens, cx,
                            ))
                            // No longer a slot with three mutually exclusive
                            // occupants: the cluster renders in every session
                            // state, and a fault is stated in the artist line
                            // above without moving anything.
                            .child(output_cluster(
                                volume,
                                &self.volume_bounds,
                                &self.dragging_volume,
                                &tokens,
                                cx,
                            )),
                    )
                    .child(progress_row(
                        progress,
                        seek_hover.is_some(),
                        &self.progress_bounds,
                        &tokens,
                        cx,
                    )),
            )
            // The two seek popups, drawn only while the pointer is on the row
            // *and* a duration is known — with no track loaded there is no time
            // to name, so the row keeps its hover treatment and draws neither
            // pill. Later siblings of the bar and absolutely positioned inside
            // this `relative()` root: GPUI has no z-index, so paint order is the
            // whole mechanism. Neither carries an id, an `occlude` or a handler
            // — they are inert paint that cannot steal the hover that made them.
            .when_some(seek_hover.zip(duration), |this, (pointer_x, total)| {
                let container = self.root_bounds.get();
                let preview = seek_preview(track_bounds, container, pointer_x, total);

                // End Time first, Current Time second, so where the two overlap
                // near the track's right end the pointer's own time paints on
                // top.
                this.child(seek_popup(
                    end_popup_left(track_bounds, container),
                    format_duration(total),
                    tokens.text_on_dark,
                    "player-seek-total",
                ))
                .child(seek_popup(
                    preview.left,
                    format_duration(preview.time),
                    tokens.accent,
                    "player-seek-time",
                ))
            })
            // Last child of this view, and the bar's own overlay: GPUI has no
            // z-index, so paint order is the only mechanism.
            .when(queue_visible, |this| {
                this.child(queue_panel(
                    &queue,
                    upcoming,
                    // The same set and the same guard the transport's heart
                    // above was built from, read once for the whole frame:
                    // the panel maps over a page of tracks, so a per-row
                    // global read would be a borrow per row.
                    Hearts {
                        liked: &likes,
                        likeable,
                    },
                    queue_sizes,
                    &tokens,
                    PanelHandles {
                        vm: &vm_handle,
                        scroll: &queue_scroll,
                    },
                    cx,
                ))
            })
    }
}

/// Cover, title with its `⋯`, and the line under it.
///
/// Takes the line already decided rather than the artists and the fault, so the
/// precedence is one pure function this cannot contradict.
fn now_playing(
    track: Option<&ya_music::Track>,
    secondary: &str,
    menu: Option<TitleMenu>,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    // The states board's literals, not the `cover-placeholder` token: that token
    // is designed for cards on `bg-surface` and is themed, where this square sits
    // on a bar that is dark in both themes. This stays the square's fill whatever
    // happens to the artwork: it is what shows while a cover loads, after a fetch
    // or decode fails, and for a track the service has no cover for.
    let cover_fill = match track {
        Some(_) => rgba(0xD8D4CCFF),
        None => rgba(0xFFFFFF14),
    };

    // 50 px is 100 device px at 2×, so `Bar` (200×200) is the smallest named
    // size that covers the square. The view constructs nothing and fetches
    // nothing: `ya_music::cover_url` owns the service's size template and the cache
    // mounted on the shell's root owns the request.
    let cover_url = track
        .and_then(|track| track.cover_uri.as_deref())
        .and_then(|uri| ya_music::cover_url(uri, ya_music::CoverSize::Medium));

    let title = match track {
        Some(track) => track.title.clone(),
        None => EMPTY_TITLE.to_string(),
    };

    let title_color = if track.is_some() {
        tokens.text_on_dark
    } else {
        tokens.text_on_dark_dim
    };

    let zone = h_flex()
        // 325 is the zone's width, not a floor: NowPlaying is one of the two
        // zones that give way so the transport can keep its 272. It shrinks to
        // `NOW_PLAYING_MIN_WIDTH` and clips after that, which is why the title
        // block below already truncates inside it.
        .flex_shrink()
        .w(NOW_PLAYING_WIDTH)
        .min_w(NOW_PLAYING_MIN_WIDTH)
        .overflow_hidden()
        .items_center()
        .gap(NOW_PLAYING_GAP)
        .child(
            div()
                .flex_none()
                .size(COVER)
                .rounded(theme::RADIUS_M)
                // The crop. `ObjectFit::Cover` deliberately returns bounds
                // *larger* than the box on one axis for non-square artwork
                // (`gpui-0.2.2/src/style.rs:112-132`) and `Img::paint` paints at
                // exactly those bounds (`.../elements/img.rs:467-483`), so without
                // a clip a tall cover is drawn straight over the title beside it.
                // A box's own `rounded()` shapes its quad and clips nothing: GPUI
                // installs a clip only through `style.overflow_mask`, which is
                // `None` while both axes are the default `Overflow::Visible`
                // (`.../style.rs:559-563`), applied at
                // `.../elements/div.rs:1673-1674`.
                //
                // The mask is a plain rectangle — `ContentMask` is one `Bounds`
                // and nothing else (`.../window.rs:1283-1286`) — so it stops the
                // bleed and rounds nothing. The radius on the image below is
                // still what rounds the corners, and it lands on the box's own
                // corners exactly when the fitted bounds equal the box, which is
                // every square cover: the service's `WxH` sizes are all square.
                // Genuinely non-square artwork keeps square corners on the
                // overflowing axis, because GPUI has no rounded content mask to
                // ask for.
                //
                // Layout is untouched: `flex_none` with an explicit `size(COVER)`
                // leaves nothing for the automatic minimum size this property
                // alters (`.../style.rs:1155-1165`).
                .overflow_hidden()
                .bg(cover_fill)
                // A child, not a replacement: paint order is child order and GPUI
                // has no z-index, so the image lands on top of the fill and the
                // fill remains the fallback with no second branch to keep in sync.
                // `size_full()` inside a `size(COVER)` box gives both dimensions
                // explicitly, because a loaded image otherwise sets
                // `style.aspect_ratio` from its own pixels (`gpui-0.2.2`
                // `src/elements/img.rs:335-336`) and would resize the square.
                // The radius is repeated on the image because a box's corner
                // radius shapes its own quad and clips nothing — the same
                // reason `ui::Avatar` rounds both the box and the `img`.
                .when_some(cover_url, |this, url| {
                    this.child(
                        img(url)
                            .size_full()
                            .rounded(theme::RADIUS_M)
                            .object_fit(ObjectFit::Cover),
                    )
                }),
        )
        .child(
            v_flex()
                // The text block is the one that yields, so a long title cannot
                // push the transport out of its zone.
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .overflow_hidden()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(px(3.))
                        .child(
                            div()
                                .flex_shrink()
                                .min_w_0()
                                .truncate()
                                .type_scale(theme::TEXT_STATE_TITLE)
                                .text_color(title_color)
                                .child(title),
                        )
                        .when_some(menu, |this, menu| this.child(title_menu(menu, tokens, cx))),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .type_scale(theme::TEXT_SMALL)
                        .text_color(tokens.text_on_dark_dim)
                        .child(secondary.to_string()),
                ),
        );

    // Test-only handle on the zone's own painted box, so a test can say the
    // three zones tile the main row rather than overlap it.
    #[cfg(test)]
    let zone = zone.debug_selector(|| "player-now-playing".to_string());

    zone
}

/// The `⋯` beside the title, and the popup it opens.
///
/// The bar is a plain consumer of the app's one menu widget, exactly as a
/// `TrackRow` is: it hands over the actions it can perform, the corner to hang
/// from, the focus the open menu takes and what a dismissal does, and
/// [`ContextMenu`] owns the chrome, the deferral and the Escape handling.
///
/// `Corner::BottomRight` rather than the widget's `TopRight` default: this
/// trigger sits at the bottom of the window, so a menu anchored *below* it would
/// open off-screen. The anchor box is at the trigger's top-right, so the popup's
/// bottom-right lands there and it grows upwards.
fn title_menu(
    menu: TitleMenu,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let TitleMenu {
        id,
        items,
        open,
        focus,
    } = menu;

    let popup = ContextMenu::new(id.clone(), items)
        .corner(Corner::BottomRight)
        .focus(focus)
        .on_dismiss({
            let row = id.clone();
            let view = cx.entity();
            move |window, cx| {
                let row = row.clone();
                view.update(cx, |this, cx| this.close_menu(&row, window, cx));
            }
        })
        .on_activate({
            let view = cx.entity();
            Rc::new(move |window: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |this, cx| this.close_menu_after_action(window, cx));
            })
        });
    let empty = popup.is_empty();

    let trigger = h_flex()
        .id("player-menu")
        .relative()
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        // Full opacity at rest, like every other control on the bar: the ramp
        // is the hover affordance and nothing else.
        .hover(|this| this.opacity(HOVER_OPACITY))
        .child(inert_glyph(
            AppIcon::Ellipsis,
            px(16.),
            tokens.text_on_dark_dim,
            "player-menu-glyph",
        ))
        .on_click(cx.listener({
            let row = id.clone();
            move |this, _: &ClickEvent, window, cx| this.toggle_menu(row.clone(), window, cx)
        }))
        // The anchor point, and nothing else: a zero-sized box at the trigger's
        // top-right corner. `anchored()` with no explicit position anchors at
        // the element's own rendered location, so nothing is measured here and
        // nothing goes stale when the bar reflows.
        .when(open && !empty, |this| {
            this.child(div().absolute().right_0().top_0().size(px(0.)).child(popup))
        });

    // Test-only handle on the trigger's painted bounds, so a test can press the
    // `⋯` the bar really draws — and so its *absence* with no track loaded is
    // checkable, which is otherwise only observable by eye.
    #[cfg(test)]
    let trigger = trigger.debug_selector(|| "player-menu-trigger".to_string());

    trigger
}

/// The seven controls of the design's transport row, centred.
///
/// Dislike is drawn and does nothing: it is wired by `player-dislike`, which
/// changes one call site here and no geometry.
fn transport(
    play_icon: AppIcon,
    repeat: RepeatMode,
    shuffle: bool,
    like: LikeControl,
    dislike: Option<(String, bool)>,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> gpui::Div {
    let repeat_color = if repeat.is_on() {
        tokens.text_on_dark
    } else {
        tokens.text_on_dark_dim
    };

    // The same two tokens repeat uses, and the same meaning: dim is *off*, not
    // disabled. The control is interactive in every state — shuffle is a
    // property of the queue policy and can be armed before anything is
    // playing — so it is never removed or greyed the way the heart is absent.
    let shuffle_color = if shuffle {
        tokens.text_on_dark
    } else {
        tokens.text_on_dark_dim
    };

    let zone = h_flex()
        .flex_1()
        // The floor the two side zones shrink against. `min_w_0` let the row be
        // squeezed until its seven `flex_none` controls painted over each other
        // and over NowPlaying; 272 is what the row measures, so below the width
        // that leaves it the deficit is taken from the zones either side.
        .min_w(TRANSPORT_WIDTH)
        .items_center()
        .justify_center()
        .gap(TRANSPORT_GAP)
        .when_some(dislike, |this, (id, disliked)| {
            // `text-on-dark` is what this row already means by "this mode is
            // on" — repeat says it three controls away, at the same size. Not
            // `like-active`, which means *liked* on every surface, and not
            // `accent`, which the play button and the progress fill already
            // use. The glyph and the frame are the same in both states, so the
            // control does not move or resize when it toggles.
            let color = if disliked {
                tokens.text_on_dark
            } else {
                tokens.text_on_dark_dim
            };

            let dislike = control("dislike", AppIcon::Dislike, px(19.), color)
                .size(HIT_TARGET)
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.vm
                        .update(cx, |vm, cx| vm.toggle_track_disliked(&id, cx));
                }));

            // Test-only handle on this control's painted bounds, so a test can
            // click the glyph the bar really draws rather than call the command
            // by hand. `debug_selector` is a no-op outside a test build.
            #[cfg(test)]
            let dislike = dislike.debug_selector(|| "player-dislike".to_string());

            this.child(dislike)
        })
        .child({
            let shuffle = control("shuffle", AppIcon::Shuffle, px(18.), shuffle_color)
                .size(HIT_TARGET)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.vm.update(cx, |vm, cx| vm.toggle_shuffle(cx));
                }));

            // Test-only handle on where the glyph paints, so a test can click
            // the control the row actually carries rather than a re-derived
            // callback.
            #[cfg(test)]
            let shuffle = shuffle.debug_selector(|| "player-shuffle".to_string());

            shuffle
        })
        .child(
            control("skip-back", AppIcon::SkipBack, px(20.), tokens.text_on_dark)
                .size(HIT_TARGET)
                .on_click(cx.listener(Player::previous_track)),
        )
        .child({
            let play = h_flex()
                .id("play-pause")
                .flex_none()
                .size(PLAY_BUTTON)
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(tokens.accent)
                .cursor_pointer()
                .hover(|this| this.opacity(0.9))
                .child(
                    svg()
                        .path(play_icon.path())
                        .size(px(19.))
                        // Pinned, not themed. The design names this
                        // `text-primary`, which is #F2F0EC in dark mode and
                        // about 1.5:1 on the yellow; the spec gives the figure
                        // it means, #1A1A1A at 11.6:1. `accent` is
                        // theme-independent, so its foreground must be.
                        .text_color(theme::Tokens::light().text_primary),
                )
                .on_click(cx.listener(Player::toggle_play));

            // Test-only handle on the row's centre, so a test can say *where*
            // the transport is — which is what "the heart moved out of
            // NowPlaying" is a claim about.
            #[cfg(test)]
            let play = play.debug_selector(|| "player-play".to_string());

            play
        })
        .child(
            control(
                "skip-forward",
                AppIcon::SkipForward,
                px(20.),
                tokens.text_on_dark,
            )
            .size(HIT_TARGET)
            .on_click(cx.listener(Player::next_track)),
        )
        .child(
            // Moved here from the Output cluster, which draws no `repeat` now.
            control("repeat", AppIcon::Repeat, px(18.), repeat_color)
                .size(HIT_TARGET)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.vm.update(cx, |vm, cx| vm.cycle_repeat(cx));
                })),
        )
        .when_some(like.into_parts(), |this, (id, liked)| {
            // The same flag chooses the glyph and the tint, so there is one
            // branch rather than two that can disagree. `control` is the
            // transport's own hit target, which already carries the cursor and
            // the hover ramp — the heart is a button, not an indicator.
            let (icon, color) = if liked {
                (AppIcon::HeartFilled, tokens.like_active)
            } else {
                (AppIcon::Heart, tokens.text_on_dark_dim)
            };

            let heart = control("like", icon, px(18.), color)
                .size(HIT_TARGET)
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _window, cx| this.toggle_like(&id, cx)),
                );

            // Test-only handle on this control's painted bounds, so a test can
            // click the heart the bar really draws instead of calling the
            // command by hand — the only way a click wired to the wrong method
            // can be caught. `debug_selector` is a no-op outside a test build
            // (`gpui-0.2.2/src/elements/div.rs:704-721`); the `cfg` says so at
            // this call site too, so nothing about the shipped bar changes.
            #[cfg(test)]
            let heart = heart.debug_selector(|| "player-like".to_string());

            this.child(heart)
        });

    // Test-only handle on the zone's own painted box: "the transport is centred
    // and never squeezed" is a claim about this box and nothing else.
    #[cfg(test)]
    let zone = zone.debug_selector(|| "player-transport".to_string());

    zone
}

/// The bar's second row: one full-bleed track, and no label.
///
/// The design disables the inline elapsed and total labels in every state, so
/// this row has exactly one child. `ui::format_duration` is called for the two
/// seek popups instead, which `Player::render` draws over the bar.
///
/// `hovered` is the seek-hover state's only input here: it swaps the 3 px
/// resting track for the design's 8 px one and adds the thumb. It is a
/// parameter rather than a `.hover(..)` style, because the popups need the
/// pointer's x anyway and one state with two sources of truth could draw a
/// thick row with no pill, or the reverse, for a frame.
fn progress_row(
    progress: f32,
    hovered: bool,
    bounds: &Rc<Cell<Bounds<Pixels>>>,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> gpui::Div {
    let bounds_for_click = bounds.clone();

    let track = h_flex()
        .id("progress")
        .w_full()
        // The whole 12 px row is the hit area, not the 3 px track: a click that
        // must land within 3 px is a control the user cannot aim.
        .h(PROGRESS_ROW_HEIGHT)
        .items_center()
        .cursor_pointer()
        .child(if hovered {
            hovered_track(progress, tokens, bounds).into_any_element()
        } else {
            filled_track(
                progress,
                PROGRESS_TRACK_HEIGHT,
                tokens.accent,
                // The design records this as a deliberate literal rather than a
                // token: this surface is dark in both themes and a themed token
                // would move under it.
                rgba(0xFFFFFF2E).into(),
                bounds,
            )
            .into_any_element()
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                let fraction = fraction_at(bounds_for_click.get(), event.position.x);
                let Some(total) = this.vm.read(cx).duration() else {
                    return;
                };

                let target = total.mul_f32(fraction);
                this.vm.update(cx, |vm, cx| vm.seek_to(target, cx));
            }),
        )
        // The pointer's x, for the popups. Guarded, so a mouse resting still on
        // the row notifies once and then not again: a notify repaints the whole
        // window.
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            // A volume drag owns the pointer for its whole duration. Without
            // this the drag's own moves — which pass over this row on their way
            // across the bar — raised the seek hover, so the progress track
            // thickened and both pills painted while the user was setting the
            // volume.
            if this.dragging_volume.get() {
                return;
            }

            if this.seek_hover != Some(event.position.x) {
                this.seek_hover = Some(event.position.x);
                cx.notify();
            }
        }))
        // The leave edge. `take().is_some()` so a leave that was never an enter
        // repaints nothing.
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            if !*hovered && this.seek_hover.take().is_some() {
                cx.notify();
            }
        }));

    // Test-only handle on the track's painted bounds, so a seek can be driven by
    // clicking the row the bar really paints rather than by calling the command.
    #[cfg(test)]
    let track = track.debug_selector(|| "player-progress".to_string());

    h_flex()
        .w_full()
        .h(PROGRESS_ROW_HEIGHT)
        .flex_none()
        .items_center()
        .child(track)
}

/// The progress track while the pointer is on the row: 8 px, with a thumb.
///
/// Built here rather than through [`filled_track`] because the thumb has to sit
/// *between* the fill and the remainder — inside the flex row, so there is no
/// stacking, which is what *The progress and volume tracks need no stacking*
/// requires of this row. The thumb is pulled back half its width so its centre
/// lands on the fill's end; at fraction 0 that lets it hang into the bar's own
/// 12 px padding rather than pushing the fill along.
fn hovered_track(
    filled: f32,
    tokens: &theme::Tokens,
    bounds: &Rc<Cell<Bounds<Pixels>>>,
) -> impl IntoElement + use<> {
    let bounds = bounds.clone();

    let track = h_flex()
        .w_full()
        .h(PROGRESS_TRACK_HOVER_HEIGHT)
        .items_center()
        // The hovered fill the design names, written here as a literal
        // for the same reason the resting `#FFFFFF2E` above is: the bar
        // is dark in both themes, so a themed token would move under it
        // (`Board - Player States`, «Наведение на шкалу»).
        .bg(rgba(0xFFFFFF52))
        .rounded(TRACK_RADIUS)
        .child(
            div()
                .h(PROGRESS_TRACK_HOVER_HEIGHT)
                .w(relative(filled))
                // The thumb is 12 wide and pulled back only 6, so near
                // the end the row's children want 6 px more than the
                // track has. Without this the fill is the flexible one
                // and shrinks, which would walk the fill's end away from
                // the thumb exactly where the two must agree.
                .flex_none()
                .rounded(TRACK_RADIUS)
                .bg(tokens.accent),
        )
        .child(
            // The ring, drawn outward: a `bg-player` box with the
            // `accent` core centred inside it.
            h_flex()
                .flex_none()
                .size(SEEK_THUMB)
                .ml(-(SEEK_THUMB / 2.))
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(tokens.bg_player)
                .child(div().size(SEEK_THUMB_CORE).rounded_full().bg(tokens.accent)),
        )
        .child(div().h(PROGRESS_TRACK_HOVER_HEIGHT).flex_1());

    // Test-only handle on the *hovered* track's painted box, so a test can read
    // the 8 px growth and the popups' position relative to it rather than
    // reading the view's own `seek_hover` field back.
    #[cfg(test)]
    let track = track.debug_selector(|| "player-progress-track".to_string());

    v_flex()
        .w_full()
        .child(
            canvas(move |painted, _, _| bounds.set(painted), |_, _, _, _| {})
                .w_full()
                .h(px(0.)),
        )
        .child(track)
}

/// One of the two seek popups: a 50×20 pill at `radius-s` with a centred label.
///
/// Inert paint — no id, no `occlude`, no handler — sitting 1 px above the track
/// and therefore mostly over the main row. It clips the hit row's topmost pixel
/// (see [`POPUP_BOTTOM`]), which costs nothing precisely because it is inert: it
/// cannot steal the hover that produced it.
///
/// Positioned by `top`, not by `bottom`: the parent this is absolute inside is
/// the view's `size_full()` root, whose bottom is the *window's* bottom, while
/// the geometry [`POPUP_BOTTOM`] describes is the bar frame's. The frame starts
/// at the root's top, so a top offset names the same edge in any window.
fn seek_popup(
    left: Pixels,
    label: String,
    fill: gpui::Hsla,
    _selector: &'static str,
) -> impl IntoElement + use<> {
    let popup = h_flex()
        .absolute()
        .top(theme::PLAYER_BAR_HEIGHT - POPUP_BOTTOM - POPUP_HEIGHT)
        .left(left)
        .w(POPUP_WIDTH)
        .h(POPUP_HEIGHT)
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_S)
        .bg(fill)
        // The board's own drop shadow, and not the menu's: `theme` splits that
        // one into constants that mean *the menu*, and this is a second,
        // different shadow. The construction is `ui::ContextMenu`'s.
        .shadow(vec![BoxShadow {
            color: rgba(0x00000052).into(),
            offset: point(px(0.), px(2.)),
            blur_radius: px(6.),
            spread_radius: px(0.),
        }])
        .type_scale(theme::TEXT_MICRO_STRONG)
        // Pinned, not themed, exactly as the play glyph is: both pills sit on a
        // theme-independent fill, so their foreground must be too.
        .text_color(theme::Tokens::light().text_primary)
        .child(label);

    // Test-only handle on each pill's painted bounds: whether a popup drew at
    // all is otherwise only observable by eye.
    #[cfg(test)]
    let popup = popup.debug_selector(move || _selector.to_string());

    popup
}

/// Lyrics, the queue, sound settings and volume — in every session state.
///
/// Two of the four glyphs are inert: nothing behind lyrics or sound settings
/// exists in this app, and no change proposes either surface, so they are drawn
/// exactly as the design draws them and as nothing else.
fn output_cluster(
    volume: f32,
    volume_bounds: &Rc<Cell<Bounds<Pixels>>>,
    dragging: &Rc<Cell<bool>>,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> gpui::Div {
    let bounds_for_down = volume_bounds.clone();
    let dragging_on_down = dragging.clone();
    let dragging_on_up = dragging.clone();
    let dragging_on_track_up = dragging.clone();

    let zone = h_flex()
        // The second zone that gives way, for the same reason NowPlaying does.
        // The row is right-aligned, so what a clipped zone loses is the glyph
        // furthest from the volume track — `mic-vocal` first, the volume last.
        .flex_shrink()
        .w(OUTPUT_WIDTH)
        .min_w(OUTPUT_MIN_WIDTH)
        .overflow_hidden()
        .items_center()
        .justify_end()
        .gap(OUTPUT_GAP)
        // Lyrics. `AppIcon::Artist` is the microphone the design named
        // `mic-vocal`; a Lucide lookalike beside it would put one glyph behind
        // two names.
        .child(inert_glyph(
            AppIcon::Artist,
            px(18.),
            tokens.text_on_dark_dim,
            "player-lyrics",
        ))
        .child({
            let queue = control(
                "queue",
                AppIcon::ListMusic,
                px(18.),
                tokens.text_on_dark_dim,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.vm.update(cx, |vm, cx| vm.toggle_queue(cx));
            }));

            // Test-only handle: the cluster's claim is that it renders in every
            // session state, and only a test with a window can read a painted
            // box. It is also the anchor the inert glyphs either side of it are
            // located from, since they register no id of their own.
            #[cfg(test)]
            let queue = queue.debug_selector(|| "player-queue".to_string());

            queue
        })
        // Sound settings.
        .child(inert_glyph(
            AppIcon::SlidersHorizontal,
            px(18.),
            tokens.text_on_dark_dim,
            "player-sound-settings",
        ))
        .child(inert_glyph(
            AppIcon::Volume2,
            px(19.),
            tokens.text_on_dark,
            "player-volume-glyph",
        ))
        .child({
            let volume = div()
                .id("volume")
                .flex_none()
                .w(VOLUME_WIDTH)
                .cursor_pointer()
                .child(filled_track(
                    volume,
                    VOLUME_TRACK_HEIGHT,
                    tokens.text_on_dark,
                    rgba(0xFFFFFF33).into(),
                    volume_bounds,
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        dragging_on_down.set(true);
                        let level = fraction_at(bounds_for_down.get(), event.position.x);
                        this.vm.update(cx, |vm, cx| vm.set_volume(level, cx));
                    }),
                )
                // The move that follows the drag is handled on the *bar*, not
                // here: `on_mouse_move` fires only while its own element is
                // hovered (`gpui-0.2.2/src/elements/div.rs:263-273`), so a
                // handler on this 60×4 strip stopped tracking the pointer the
                // moment the drag left it.
                //
                // GPUI has no pointer capture, so a drag that leaves the strip
                // would never end either. The window-level up is what ends it.
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |_, _: &MouseUpEvent, _, _| {
                        dragging_on_up.set(false);
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |_, _: &MouseUpEvent, _, _| {
                        dragging_on_track_up.set(false);
                    }),
                );

            // Test-only handle, for the same reason the queue button carries
            // one: the cluster is now drawn in every session state and that is
            // checkable only against a painted box.
            #[cfg(test)]
            let volume = volume.debug_selector(|| "player-volume".to_string());

            volume
        });

    // Test-only handle on the zone's own painted box, beside the two the other
    // zones carry.
    #[cfg(test)]
    let zone = zone.debug_selector(|| "player-output".to_string());

    zone
}

/// The queue panel. An extension beyond the design, which draws the button but
/// no surface — recorded in this change's `design.md`.
///
/// The row area is bounded, scrolls, and is **windowed**. It used to build one
/// `TrackRow` per fetched queue entry, so a play-all over a liked library that
/// paged its way to a few hundred titles laid out a few hundred rows on every
/// frame the panel was open — the same cost that froze Collection before its
/// list was windowed. Now the list is `v_virtual_list`, so the per-frame row
/// count follows the panel's height and not the queue's length.
///
/// `liked` and `likeable` are passed in rather than read here, the way search's
/// rows take them: this builds one row per *visible* queue entry and reading a
/// ViewModel inside that loop would be a borrow per row. Both are read once per
/// frame in [`Player::render`], and that read is what subscribes the bar to
/// them, so an explicit observation beside it would be dead code.
///
/// `likeable` is the surface's answer and not the track's: the session is
/// authenticated **and** the liked set is loaded. Both halves are required
/// because a heart can only act when both hold — an anonymous session has no
/// library to put anything in, and [`LikesVm::toggle`] is a silent no-op
/// against a set that is `Idle`, `Loading` or `Failed`. When it does not hold
/// the control is *absent*, exactly as it is in the bar's own NowPlaying zone
/// and in search results.
/// The two halves of the one condition a queue row's heart is drawn under,
/// read once per frame in [`Player::render`] and handed down together so the
/// row builder cannot take one without the other.
struct Hearts<'a> {
    liked: &'a TrackIdSet,
    likeable: bool,
}

/// The panel's render-local handles: the ViewModel its controls command, and
/// the windowed list's own scroll position.
struct PanelHandles<'a> {
    vm: &'a Entity<PlayerVm>,
    scroll: &'a VirtualListScrollHandle,
}

fn queue_panel(
    queue: &Rc<[ya_music::Track]>,
    upcoming: usize,
    hearts: Hearts<'_>,
    sizes: Rc<Vec<Size<Pixels>>>,
    tokens: &theme::Tokens,
    handles: PanelHandles<'_>,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let PanelHandles { vm, scroll } = handles;
    let Hearts { liked, likeable } = hearts;

    // Three states, not two. The queue holds *ids*; their metadata is fetched
    // when this panel opens, so "no rows" can mean either nothing is queued or
    // the titles have not arrived. Saying `"Очередь пуста"` in the second case
    // would be false about a queue the user just started.
    let empty = upcoming == 0;
    let waiting = queue.is_empty() && !empty;

    // What the list may grow to before it scrolls. Six rows plus a little is as
    // much as the panel can show above the bar on the smallest window this app
    // opens; a shorter queue takes only the height it needs, so the panel does
    // not draw empty space under two rows.
    let rows_height =
        px((queue.len() as f32 * f32::from(TRACK_ROW_HEIGHT))
            .min(f32::from(QUEUE_ROWS_MAX_HEIGHT)));

    // A liked set the rows can read without a global lookup each. Cloning is a
    // refcount bump, and it is what lets the closure below outlive this frame.
    let liked = liked.clone();

    let list = v_virtual_list(
        cx.entity(),
        "queue-rows",
        sizes,
        move |this, range, _window, cx| {
            // Read through rather than capture: this closure outlives the frame
            // that built it, and the queue it should describe is whichever one
            // is current when it runs.
            let (rows, upcoming) = {
                let vm = this.vm.read(cx);
                (vm.queue(), vm.upcoming_count())
            };

            // Test-only, and not observable state: the window bound is what
            // windowing exists to deliver, and nothing else can see it.
            #[cfg(test)]
            this.queue_built_rows.set(range.len());

            // The paging trigger, and the whole of it. The visible range is what
            // the windowing element already computes, for every way of scrolling
            // — a wheel notch, a trackpad flick, a keyboard, and a scrollbar
            // drag, which emits no wheel event at all and is why the wheel
            // listener this replaced was not enough. Expressed in items rather
            // than pixels, so no margin constant needs tuning.
            //
            // Through `cx.defer`: this runs during prepaint, so spawning a
            // request inline would start work inside the draw phase. The
            // command's own guard makes a duplicate dispatch from two
            // consecutive frames harmless — a burst costs one request.
            if rows.len() < upcoming && reached_end(&range, rows.len()) {
                let vm = this.vm.clone();
                cx.defer(move |cx| {
                    vm.update(cx, |vm, cx| vm.extend_queue(cx));
                });
            }

            range
                .map(|index| {
                    // The item count comes from the size vector, which is built
                    // from the row count in the same frame — but a page can land
                    // between the two, so a missing row is a possibility rather
                    // than an impossibility.
                    let Some(track) = rows.get(index) else {
                        return div().w_full().h(TRACK_ROW_HEIGHT).into_any_element();
                    };

                    queue_row(track, &liked, likeable).into_any_element()
                })
                .collect::<Vec<_>>()
        },
    )
    .w_full()
    .h(rows_height)
    .track_scroll(scroll)
    .vertical_only();

    let dismiss = {
        let vm = vm.clone();
        move |_: &MouseDownEvent, _: &mut Window, cx: &mut gpui::App| {
            vm.update(cx, |vm, cx| vm.close_queue(cx));
        }
    };

    div()
        .absolute()
        .bottom(theme::PLAYER_BAR_HEIGHT)
        .right(theme::SPACE_M)
        .child(
            v_flex()
                .id("queue-panel")
                // The panel frames the windowed list, which cannot take the
                // lock itself; see `ui::AxisLockedScroll`.
                .lock_scroll_axis(ScrollAxis::Vertical, scroll)
                .w(QUEUE_PANEL_WIDTH)
                .p(theme::SPACE_S)
                .gap(theme::SPACE_XS)
                // The account popover's construction (§7), the only surface
                // treatment the design defines for a floating panel.
                .rounded(theme::RADIUS_L)
                .bg(tokens.bg_surface)
                .border_1()
                .border_color(tokens.border_hairline)
                .overflow_hidden()
                // The panel is a floating overlay over whatever route is
                // showing, and GPUI's scroll listener is bubble-phase with no
                // `stop_propagation`: without this, one wheel notch over the
                // panel scrolled the panel *and* the list behind it. `occlude`
                // sets `HitboxBehavior::BlockMouse`, which makes every hitbox
                // behind this one report `should_handle_scroll() == false`.
                .occlude()
                .child(
                    div()
                        .type_scale(theme::TEXT_SECTION_TITLE)
                        .text_color(tokens.text_primary)
                        .child(QUEUE_TITLE),
                )
                .when(empty, |this| {
                    this.child(
                        // A statement, not a failure: nothing has queued
                        // anything yet.
                        div()
                            .type_scale(theme::TEXT_SMALL)
                            .text_color(tokens.text_tertiary)
                            .child(QUEUE_EMPTY),
                    )
                })
                .when(waiting, |this| {
                    this.child(
                        div()
                            .type_scale(theme::TEXT_SMALL)
                            .text_color(tokens.text_tertiary)
                            .child(QUEUE_LOADING),
                    )
                })
                // The windowed list. Drawn only when there is something to
                // window: a `v_virtual_list` with no items still measures item
                // zero, and there is no item zero to measure.
                .when(!queue.is_empty(), |this| this.child(list))
                // Dismiss on an outside click, matching the account popover.
                .on_mouse_down_out(dismiss),
        )
}

/// One queue row: cover, title, artist, duration and the shared heart.
///
/// These rows now carry a cover, which the un-windowed list deliberately opted
/// out of: it built one row per fetched track, so a long queue asked for a
/// cache entry and a fetch task per row in a single frame. A windowed list
/// builds only what is on screen, which is the same bound Collection, Home and
/// search already draw covers under.
fn queue_row(track: &ya_music::Track, liked: &TrackIdSet, likeable: bool) -> ui::TrackRow {
    let row = ui::TrackRow::new(
        gpui::SharedString::from(format!("queue-{}", track.id)),
        track.title.clone(),
    )
    .artist(track.artists.clone())
    .duration(track.duration)
    // `Row` (100×100) covers the 40 px box at 2×, the same slot size
    // Collection's and search's rows ask for, so a track showing in two lists
    // at once shares one cache entry.
    .cover(
        track
            .cover_uri
            .as_deref()
            .and_then(|uri| ya_music::cover_url(uri, CoverSize::Small)),
    );

    // These are real service tracks, so they are likeable like any other — but
    // only on a surface that can act. When it cannot, the row draws no trailing
    // control at all rather than a heart whose every click is swallowed.
    if !likeable {
        return row.trailing(ui::TrailingControl::Absent);
    }

    // The one answer to "is this liked", the same one the bar's own NowPlaying
    // heart and search's rows read, so a track showing in two places at once
    // cannot disagree with itself. The toggle is a sibling of the row's
    // activate target rather than a child of it, which is what keeps liking a
    // queued track from also skipping to it.
    let id = track.id.clone();

    row.liked(liked.contains(&track.id))
        .on_trailing_click(move |_, _, cx| {
            let id = id.clone();
            LikesVm::global(cx).update(cx, |likes, cx| likes.toggle(&id, cx));
        })
}

/// The seek-hover state's pure arithmetic.
///
/// Plain `#[test]`s and no `App`: the two functions under test speak only
/// `Bounds<Pixels>`, a pointer x and a `Duration`, which is exactly why they are
/// separate from the elements that draw their results. A rendered test can see
/// *that* a pill painted; only this can see that its left edge stopped at the
/// track's end.
#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Point, Size, size};

    /// A track `width` wide starting at `origin_x`, on the row the bar draws.
    fn track(origin_x: f32, width: f32) -> Bounds<Pixels> {
        Bounds {
            origin: Point {
                x: px(origin_x),
                y: px(56.),
            },
            size: size(px(width), PROGRESS_TRACK_HOVER_HEIGHT),
        }
    }

    /// The bar's own box, at `origin_x`.
    fn container(origin_x: f32) -> Bounds<Pixels> {
        Bounds {
            origin: Point {
                x: px(origin_x),
                y: px(0.),
            },
            size: Size {
                width: px(1000.),
                height: px(70.),
            },
        }
    }

    /// The whole point of deriving the label through `fraction_at`: the pill and
    /// a click at the same x ask for the same time.
    #[test]
    fn seek_preview_names_the_time_under_the_pointer() {
        let total = Duration::from_secs(240);
        let previewed = seek_preview(track(0., 200.), container(0.), px(100.), total);

        assert_eq!(
            previewed.time,
            Duration::from_secs(120),
            "the midpoint of a four-minute track was not 2:00"
        );
    }

    /// The clamp is `fraction_at`'s, so the ends are the ends.
    #[test]
    fn seek_preview_clamps_the_time_to_the_track() {
        let total = Duration::from_secs(240);
        let bar = container(0.);

        assert_eq!(
            seek_preview(track(100., 200.), bar, px(20.), total).time,
            Duration::ZERO,
            "a pointer left of the track named a time inside it"
        );
        assert_eq!(
            seek_preview(track(100., 200.), bar, px(900.), total).time,
            total,
            "a pointer right of the track did not name the whole track"
        );
    }

    /// The first frame records a zero-width track, and a division by it would
    /// be a panic on the way in.
    #[test]
    fn seek_preview_survives_a_track_of_no_width() {
        let previewed = seek_preview(
            track(100., 0.),
            container(0.),
            px(140.),
            Duration::from_secs(240),
        );

        assert_eq!(previewed.time, Duration::ZERO);
        assert_eq!(
            previewed.left,
            px(100.),
            "a zero-width track did not pin the popup to its own left edge"
        );
    }

    /// Centred on the pointer, which is what makes the pill read as a label of
    /// the position it is over.
    #[test]
    fn seek_preview_centres_the_popup_on_the_pointer() {
        let previewed = seek_preview(
            track(0., 600.),
            container(0.),
            px(300.),
            Duration::from_secs(240),
        );

        assert_eq!(previewed.left, px(300.) - POPUP_WIDTH / 2.);
    }

    /// Neither end may push the pill past the track — which, on this bar, is
    /// also past the frame's 12 px padding.
    #[test]
    fn seek_preview_pins_the_popup_inside_the_track() {
        let total = Duration::from_secs(240);
        let bar = container(0.);
        let row = track(100., 600.);

        assert_eq!(
            seek_preview(row, bar, px(100.), total).left,
            px(100.),
            "a pointer at the left end let the popup out of the track"
        );
        assert_eq!(
            seek_preview(row, bar, px(700.), total).left,
            px(700.) - POPUP_WIDTH,
            "a pointer at the right end let the popup out of the track"
        );
    }

    /// The pointer and the track are window coordinates; an absolute `left` is
    /// not. The container's origin is the whole difference.
    #[test]
    fn seek_preview_is_relative_to_the_container() {
        let total = Duration::from_secs(240);
        let row = track(0., 600.);
        let at_origin = seek_preview(row, container(0.), px(300.), total);
        let shifted = seek_preview(row, container(40.), px(300.), total);

        assert_eq!(
            shifted.left,
            at_origin.left - px(40.),
            "a container away from the window's edge did not shift the popup"
        );
        assert_eq!(
            shifted.time, at_origin.time,
            "the container's origin changed the time under the pointer"
        );
    }

    /// The End Time pill names the whole track, so the pointer does not move it:
    /// it is the track's right end minus its own width, and nothing else.
    #[test]
    fn end_popup_left_is_right_aligned_to_the_track() {
        assert_eq!(
            end_popup_left(track(100., 600.), container(0.)),
            px(700.) - POPUP_WIDTH
        );
        assert_eq!(
            end_popup_left(track(100., 600.), container(40.)),
            px(700.) - POPUP_WIDTH - px(40.)
        );
    }

    /// The same low clamp the Current Time pill carries: a track narrower than
    /// the pill pins it to the track's left end rather than letting it out.
    #[test]
    fn end_popup_left_pins_to_a_track_narrower_than_the_popup() {
        assert_eq!(
            end_popup_left(track(100., 20.), container(0.)),
            px(100.),
            "a 20 px track let the end pill start before the track's left end"
        );
        assert_eq!(
            end_popup_left(track(100., 20.), container(40.)),
            px(60.),
            "the pinned left edge ignored the container's origin"
        );
    }
}
