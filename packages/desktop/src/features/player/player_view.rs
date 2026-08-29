use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Bounds, ClickEvent, Context, ElementId, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement, Pixels, Render, Size,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, px, relative, rgba,
    svg,
};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{AppIcon, TRACK_ROW_HEIGHT, TypeScaleExt as _, format_duration, theme};
use ymapi::CoverSize;

use crate::model::{LikedTracks, PlayState, PlaybackFault, PlaybackNotice, RepeatMode};
use crate::viewmodel::{LikesVm, PlayerVm, SessionVm};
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

/// Zone widths (design §8).
const NOW_PLAYING_WIDTH: Pixels = px(300.);
const OUTPUT_WIDTH: Pixels = px(260.);

/// Track geometry (design §8). Both the progress and the volume tracks are an
/// `h_flex` with a fractional fill and a `flex_1` remainder — no stacking, which
/// GPUI could not give us anyway.
const TRACK_HEIGHT: Pixels = px(3.);
const TRACK_RADIUS: Pixels = px(2.);
const VOLUME_WIDTH: Pixels = px(72.);

const PLAY_BUTTON: Pixels = px(38.);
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
    /// The progress track's bounds, recorded during paint so a click can be
    /// mapped to a position. GPUI hands a mouse handler a window coordinate and
    /// not the element it hit, so the bounds have to be captured.
    progress_bounds: Rc<Cell<Bounds<Pixels>>>,
    volume_bounds: Rc<Cell<Bounds<Pixels>>>,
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
    pub fn new(vm: Entity<PlayerVm>) -> Self {
        Self {
            vm,
            progress_bounds: Rc::new(Cell::new(Bounds::default())),
            volume_bounds: Rc::new(Cell::new(Bounds::default())),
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

    fn toggle_play(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // The command owns both the mutation and the notify. Updating a
        // *different* entity from inside this one's context is not re-entrant.
        self.vm.update(cx, |vm, cx| vm.toggle_play(cx));

        // Capability is re-read whenever the transport starts, so the notice
        // reflects the current session rather than a verdict from an older one.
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

    fn sign_in(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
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

    /// Make sure the liked set is on its way, so the heart drawn this frame is
    /// answering from a real set rather than from `Idle`.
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
    /// Through `cx.defer`, because this runs inside `render` and updating
    /// another entity there is a mutation during the draw phase — which GPUI
    /// discards silently.
    fn ensure_likes_loaded(&self, cx: &mut Context<Self>) {
        if !SessionVm::global(cx).read(cx).is_authenticated() {
            return;
        }

        let likes = LikesVm::global(cx);
        let state = likes.read(cx).state();

        if state.is_loaded() || state.is_loading() || state.has_failed() {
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

/// A track with a fractional fill: `h_flex` of a sized fill plus a `flex_1`
/// remainder, which is the construction the design's own notes prescribe (§9).
fn filled_track(
    filled: f32,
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
                .h(TRACK_HEIGHT)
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
        .opacity(0.9)
        .hover(|this| this.opacity(1.))
        .child(svg().path(icon.path()).size(size).text_color(color))
}

/// Whether the NowPlaying zone draws a like control, and in which state.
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
/// A pure function, like [`output_slot`] beside it, so the guard is checkable
/// without a window — which is the only way to assert *absence* rather than
/// assert that something inert was drawn.
///
/// The whole liked set is taken rather than a pre-computed `liked` flag, so the
/// two things the decision needs — is the set loaded, and is this id in it —
/// come from one value and cannot be passed in disagreeing with each other.
pub(crate) fn like_control(
    track: Option<&str>,
    authenticated: bool,
    likes: &LikedTracks,
) -> LikeControl {
    match (track, authenticated && likes.is_loaded()) {
        (Some(id), true) => LikeControl::Present {
            id: id.to_string(),
            liked: likes.contains(id),
        },
        _ => LikeControl::Absent,
    }
}

/// Which of the three mutually exclusive occupants the Output slot shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputSlot {
    /// Playback failed.
    Fault,
    /// The service limited what this session may play.
    Notice,
    /// Repeat, volume and the queue button.
    Cluster,
}

/// Decide the slot's occupant.
///
/// A pure function, like Settings' `quality_control`, so the precedence is
/// checkable without a window. A fault outranks a notice: when the stream would
/// not start, the preview window is no longer the reason nothing is playing, and
/// showing the preview pill would misdescribe the failure.
pub(crate) fn output_slot(
    fault: Option<PlaybackFault>,
    notice: Option<&PlaybackNotice>,
) -> OutputSlot {
    match (fault, notice) {
        (Some(_), _) => OutputSlot::Fault,
        (None, Some(_)) => OutputSlot::Notice,
        (None, None) => OutputSlot::Cluster,
    }
}

impl Render for Player {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading the ViewModel here is the subscription: it registers `vm` as a
        // dependency of the window, so a command's notify redraws this bar with
        // no explicit observation.
        let vm = self.vm.read(cx);
        let play_state = vm.play_state();
        let track = vm.track().cloned();
        let position = vm.position();
        let total = vm.duration();
        let progress = vm.progress();
        let volume = vm.volume();
        let repeat = vm.repeat();
        let queue_visible = vm.queue_visible();
        // A refcount bump, not a copy of every summary. This ends the borrow on
        // the context just as `to_vec()` did, but a play-all over a large
        // library makes this list thousands of entries and it was being deep
        // copied on every frame, panel open or not.
        let queue = vm.queue();
        let upcoming = vm.upcoming_count();
        let fault = vm.fault();

        // Reading the session here too. The global holds the *entity*, and it is
        // reading that entity that subscribes this bar to it — a global's own
        // value is not tracked. When the session becomes Authenticated the
        // notice is re-derived and disappears if it no longer applies.
        let notice = SessionVm::global(cx).read(cx).playback_notice();
        let tokens = theme::tokens(cx);

        // Asked for here rather than in a constructor, because the bar outlives
        // every session the app has and the set has to follow the account.
        // Deferred, so the request leaves after the draw phase rather than
        // during it.
        self.ensure_likes_loaded(cx);

        // Reading the liked set's entity is the subscription, exactly as the
        // reads above are: a toggle made on any other surface repaints this
        // heart with no observation registered anywhere.
        let authenticated = SessionVm::global(cx).read(cx).is_authenticated();
        let track_id = track.as_ref().map(|track| track.id.as_str());
        let likes = LikesVm::global(cx).read(cx).state().clone();
        let like = like_control(track_id, authenticated, &likes);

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

        v_flex()
            .relative()
            .size_full()
            .child(
                h_flex()
                    .id("player")
                    .w_full()
                    .flex_1()
                    .items_center()
                    .gap(theme::SPACE_M)
                    .px(theme::SPACE_M)
                    .rounded(theme::RADIUS_L)
                    .bg(tokens.bg_player)
                    .child(now_playing(track.as_ref(), like, &tokens, cx))
                    .child(transport(
                        play_icon,
                        position,
                        total,
                        progress,
                        &self.progress_bounds,
                        &tokens,
                        cx,
                    ))
                    // One slot, three mutually exclusive occupants. The
                    // precedence is `output_slot`'s, so what is checked by test
                    // and what is drawn cannot disagree.
                    .child(match output_slot(fault, notice.as_ref()) {
                        OutputSlot::Fault => {
                            fault_pill(fault.expect("the slot resolved to a fault"), &tokens)
                                .into_any_element()
                        }
                        OutputSlot::Notice => notice_pill(
                            &notice.expect("the slot resolved to a notice"),
                            &tokens,
                            cx,
                        )
                        .into_any_element(),
                        OutputSlot::Cluster => output_cluster(
                            volume,
                            repeat,
                            &self.volume_bounds,
                            &self.dragging_volume,
                            &tokens,
                            cx,
                        )
                        .into_any_element(),
                    }),
            )
            // Last child of this view, and the bar's own overlay: GPUI has no
            // z-index, so paint order is the only mechanism.
            .when(queue_visible, |this| {
                this.child(queue_panel(
                    &queue,
                    upcoming,
                    // The same set and the same guard the NowPlaying heart
                    // above was built from, read once for the whole frame:
                    // the panel maps over a page of tracks, so a per-row
                    // global read would be a borrow per row.
                    Hearts {
                        liked: &likes,
                        likeable: authenticated && likes.is_loaded(),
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

/// Cover, title, artist and the like control (design §8).
///
/// Takes the control's decision rather than the raw flags, so the guard that
/// says whether a heart exists at all is one pure function this cannot
/// contradict, and takes a context because the heart is now a button.
fn now_playing(
    track: Option<&ymapi::TrackSummary>,
    like: LikeControl,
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

    // 52 px is 104 device px at 2×, so `Bar` (200×200) is the smallest named size
    // that covers the square. The view constructs nothing and fetches nothing:
    // `ymapi::cover_url` owns the service's size template and the cache mounted
    // on the shell's root owns the request.
    let cover_url = track
        .and_then(|track| track.cover_uri.as_deref())
        .and_then(|uri| ymapi::cover_url(uri, ymapi::CoverSize::Bar));

    let (title, artist) = match track {
        Some(track) => (track.title.clone(), track.artists.clone()),
        None => (EMPTY_TITLE.to_string(), EMPTY_ARTIST.to_string()),
    };

    let title_color = if track.is_some() {
        tokens.text_on_dark
    } else {
        tokens.text_on_dark_dim
    };

    h_flex()
        .flex_none()
        .w(NOW_PLAYING_WIDTH)
        .items_center()
        .gap(theme::SPACE_S)
        .child(
            div()
                .flex_none()
                .size(theme::COVER_SIZE)
                .rounded(theme::RADIUS_S)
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
                // Layout is untouched: `flex_none` with an explicit
                // `size(COVER_SIZE)` leaves nothing for the automatic minimum
                // size this property alters (`.../style.rs:1155-1165`).
                .overflow_hidden()
                .bg(cover_fill)
                // A child, not a replacement: paint order is child order and GPUI
                // has no z-index, so the image lands on top of the fill and the
                // fill remains the fallback with no second branch to keep in sync.
                // `size_full()` inside a `size(COVER_SIZE)` box gives both
                // dimensions explicitly, because a loaded image otherwise sets
                // `style.aspect_ratio` from its own pixels (`gpui-0.2.2`
                // `src/elements/img.rs:335-336`) and would resize the square.
                // The radius is repeated on the image because a box's corner
                // radius shapes its own quad and clips nothing — the same
                // reason `ui::Avatar` rounds both the box and the `img`.
                .when_some(cover_url, |this, url| {
                    this.child(
                        img(url)
                            .size_full()
                            .rounded(theme::RADIUS_S)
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
                    div()
                        .type_scale(theme::TEXT_BODY_STRONG)
                        .text_color(title_color)
                        .child(title),
                )
                .child(
                    div()
                        .type_scale(theme::TEXT_SMALL)
                        .text_color(tokens.text_on_dark_dim)
                        .child(artist),
                ),
        )
        .when_some(like.into_parts(), |this, (id, liked)| {
            // The same flag chooses the glyph and the tint, so there is one
            // branch rather than two that can disagree. `control` is the
            // transport's own hit target, which already carries the cursor and
            // the hover ramp — the heart is a button now, not an indicator.
            let (icon, color) = if liked {
                (AppIcon::HeartFilled, tokens.like_active)
            } else {
                (AppIcon::Heart, tokens.text_on_dark_dim)
            };

            let heart = control("like", icon, px(17.), color).on_click(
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
        })
}

/// Controls above the progress row (design §8).
fn transport(
    play_icon: AppIcon,
    position: Duration,
    total: Option<Duration>,
    progress: f32,
    progress_bounds: &Rc<Cell<Bounds<Pixels>>>,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> gpui::Div {
    let bounds_for_click = progress_bounds.clone();

    v_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(5.))
        .child(
            h_flex()
                .items_center()
                .gap(theme::SPACE_M)
                .child(
                    control("skip-back", AppIcon::SkipBack, px(18.), tokens.text_on_dark)
                        .on_click(cx.listener(Player::previous_track)),
                )
                .child(
                    h_flex()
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
                                .size(px(16.))
                                // Pinned, not themed. The design names this
                                // `text-primary`, which is #F2F0EC in dark mode
                                // and about 1.5:1 on the yellow; §9 gives the
                                // figure it means, #1A1A1A at 11.6:1. `accent` is
                                // theme-independent, so its foreground must be.
                                .text_color(theme::Tokens::light().text_primary),
                        )
                        .on_click(cx.listener(Player::toggle_play)),
                )
                .child(
                    control(
                        "skip-forward",
                        AppIcon::SkipForward,
                        px(18.),
                        tokens.text_on_dark,
                    )
                    .on_click(cx.listener(Player::next_track)),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap(theme::SPACE_XS)
                .child(
                    div()
                        .flex_none()
                        .type_scale(theme::TEXT_MICRO)
                        .text_color(tokens.text_on_dark_dim)
                        .child(format_duration(position)),
                )
                .child(
                    div()
                        .id("progress")
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .child(filled_track(
                            progress,
                            tokens.accent,
                            // The design records this as a deliberate literal
                            // rather than a token (§1).
                            rgba(0xFFFFFF26).into(),
                            progress_bounds,
                        ))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                let fraction =
                                    fraction_at(bounds_for_click.get(), event.position.x);
                                let Some(total) = this.vm.read(cx).duration() else {
                                    return;
                                };

                                let target = total.mul_f32(fraction);
                                this.vm.update(cx, |vm, cx| vm.seek_to(target, cx));
                            }),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .type_scale(theme::TEXT_MICRO)
                        .text_color(tokens.text_on_dark_dim)
                        .child(format_duration(total.unwrap_or(Duration::ZERO))),
                ),
        )
}

/// Repeat, volume and the queue button (design §8).
fn output_cluster(
    volume: f32,
    repeat: RepeatMode,
    volume_bounds: &Rc<Cell<Bounds<Pixels>>>,
    dragging: &Rc<Cell<bool>>,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> gpui::Div {
    let repeat_color = if repeat.is_on() {
        tokens.text_on_dark
    } else {
        tokens.text_on_dark_dim
    };

    let bounds_for_down = volume_bounds.clone();
    let bounds_for_move = volume_bounds.clone();
    let dragging_on_down = dragging.clone();
    let dragging_on_move = dragging.clone();
    let dragging_on_up = dragging.clone();
    let dragging_on_track_up = dragging.clone();

    h_flex()
        .flex_none()
        .w(OUTPUT_WIDTH)
        .items_center()
        .justify_end()
        .gap(theme::SPACE_M)
        .child(
            control("repeat", AppIcon::Repeat, px(16.), repeat_color).on_click(cx.listener(
                |this, _, _, cx| {
                    this.vm.update(cx, |vm, cx| vm.cycle_repeat(cx));
                },
            )),
        )
        .child(
            svg()
                .path(AppIcon::Volume2.path())
                .size(px(16.))
                .flex_none()
                .text_color(tokens.text_on_dark_dim),
        )
        .child(
            div()
                .id("volume")
                .flex_none()
                .w(VOLUME_WIDTH)
                .cursor_pointer()
                .child(filled_track(
                    volume,
                    tokens.text_on_dark,
                    rgba(0xFFFFFF26).into(),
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
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    if !dragging_on_move.get() {
                        return;
                    }

                    let level = fraction_at(bounds_for_move.get(), event.position.x);
                    this.vm.update(cx, |vm, cx| vm.set_volume(level, cx));
                }))
                // GPUI has no pointer capture, so a drag that leaves the 72x3
                // rectangle would never end. The window-level up is what ends it.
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
                ),
        )
        .child(
            control(
                "queue",
                AppIcon::ListMusic,
                px(16.),
                tokens.text_on_dark_dim,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.vm.update(cx, |vm, cx| vm.toggle_queue(cx));
            })),
        )
}

/// The constraint on the current track, shown before the preview runs out
/// rather than when it does.
///
/// Occupies the Output cluster's slot whenever a notice exists — §9 puts the
/// notice there, and it is one slot with two mutually exclusive occupants rather
/// than a special case for one session state.
fn notice_pill(
    notice: &PlaybackNotice,
    tokens: &theme::Tokens,
    cx: &mut Context<Player>,
) -> gpui::Div {
    let resolves = notice.sign_in_resolves;

    h_flex().flex_none().w(OUTPUT_WIDTH).justify_end().child(
        h_flex()
            .id("playback-constraint")
            // `min_w_0` is what lets this shrink below the text's intrinsic
            // width, so a long message wraps inside the bar.
            .min_w_0()
            .items_center()
            .gap(theme::SPACE_XS)
            .px(theme::SPACE_S)
            .py(theme::SPACE_XS)
            .rounded(theme::RADIUS_S)
            // The design records this as a deliberate literal (§8).
            .bg(rgba(0xFFFFFF1F))
            .type_scale(theme::TEXT_MICRO)
            .text_color(tokens.text_on_dark_dim)
            .child(div().flex_1().min_w_0().child(notice.message.clone()))
            // Never a dead end: when signing in would lift the limit the
            // whole pill is the way there, not a 12 px glyph.
            .when(resolves, |this| {
                this.cursor_pointer()
                    .hover(|this| this.opacity(0.85))
                    .child(
                        svg()
                            .path(AppIcon::ArrowRight.path())
                            .size(px(12.))
                            .flex_none()
                            .text_color(tokens.text_on_dark_dim),
                    )
                    .on_click(cx.listener(Player::sign_in))
            }),
    )
}

/// Playback failed, in the slot the notice would have used.
///
/// The notice pill's geometry exactly — one slot, one treatment — but no arrow,
/// no pointer and no click: signing in does not fix a stream that would not
/// resolve, and offering it would send the user somewhere pointless.
fn fault_pill(fault: PlaybackFault, tokens: &theme::Tokens) -> gpui::Div {
    h_flex().flex_none().w(OUTPUT_WIDTH).justify_end().child(
        h_flex()
            .id("playback-fault")
            .min_w_0()
            .items_center()
            .gap(theme::SPACE_XS)
            .px(theme::SPACE_S)
            .py(theme::SPACE_XS)
            .rounded(theme::RADIUS_S)
            // The same deliberate literal the notice pill uses (§8).
            .bg(rgba(0xFFFFFF1F))
            .type_scale(theme::TEXT_MICRO)
            .text_color(tokens.text_on_dark_dim)
            .child(div().flex_1().min_w_0().child(fault.message())),
    )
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
    liked: &'a LikedTracks,
    likeable: bool,
}

/// The panel's render-local handles: the ViewModel its controls command, and
/// the windowed list's own scroll position.
struct PanelHandles<'a> {
    vm: &'a Entity<PlayerVm>,
    scroll: &'a VirtualListScrollHandle,
}

fn queue_panel(
    queue: &Rc<[ymapi::TrackSummary]>,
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
    .track_scroll(scroll);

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
fn queue_row(track: &ymapi::TrackSummary, liked: &LikedTracks, likeable: bool) -> ui::TrackRow {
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
            .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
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
