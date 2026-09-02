use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Corner, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, anchored, deferred, div, img, px, svg, white,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, ContextMenu, ContextMenuItem, TypeScaleExt as _, theme};

type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Hover group, so the row's fill reacts wherever in the row the pointer is.
const TRACK_ROW_GROUP: &str = "track-row";

/// The cover box, 40x40 (design §4.3). Public so the skeleton that stands in
/// for this row draws the same box rather than a second 40 of its own.
pub const COVER: gpui::Pixels = px(40.);
const HEART: gpui::Pixels = px(16.);
/// The play glyph on the hovered cover, 20x20 (design: `Board - TrackRow States`).
///
/// Larger than the row's other glyphs on purpose: it is drawn on artwork rather
/// than on a surface, and it is the affordance for the row's whole activation
/// rather than one control among several.
const COVER_PLAY: gpui::Pixels = px(20.);

/// The width reserved for the duration, whether or not there is a duration.
///
/// Declared for the same reason [`ROW_HEIGHT`] is. A windowed list is told each
/// item's height in advance so nothing may move it vertically; the same
/// argument says a control the user aims at may not move horizontally. Today
/// the trailing control's *x* is whatever flex has left over, and that differs
/// from row to row: the duration element exists only when there is a duration,
/// so a durationless row loses its width *and* one `SPACE_M` gap and pushes the
/// control 35-48 px right, while Inter's figures are proportional -- `1`
/// advances 833 units against `4`'s 1323 -- so even two four-glyph durations
/// disagree by ~5 px. A heart that moves under the pointer is a heart the user
/// misses.
///
/// 40 px is the widest `mm:ss` the app can draw plus headroom. `4` is Inter's
/// widest figure, so `44:44` is the worst two-digit-minute case at 34.47 px at
/// [`theme::TEXT_SMALL`]; 40 leaves ~16%, which absorbs the ~1 px gpui ceils
/// onto each shaped run and a system fallback with wider figures if the
/// embedded Inter ever fails to load.
///
/// A **minimum**, not a cap: the slot is `min_w`, so a string past 40 px --
/// which needs three-digit minutes of wide figures, `444:44` at 42.22 px --
/// renders in full and moves only its own row's control. Clipping instead would
/// draw `128:0`, a different and wrong duration, which is worse than a moved
/// control and breaks the row's own rule that what it draws is what it was
/// given.
///
/// Stated as a literal because `Pixels` arithmetic is not `const`; the test
/// `the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw` is
/// what ties it to the shipped font's own advances, and fails if either moves.
/// It equals [`COVER`] by coincidence, and no test asserts that.
pub const DURATION_SLOT: gpui::Pixels = px(40.);

/// The row's height, fixed by its own geometry rather than by its text.
///
/// The 40 px cover is the tallest thing in the row — the meta column's two
/// lines come to about 35 — so the height is the cover plus the row's vertical
/// padding. It is stated rather than left to fall out of layout because a
/// windowed list is told each item's height in advance: a row that disagreed
/// with its declared size would be squeezed or gapped and the scroll extent
/// would drift, with no panic and no warning. The title and artist lines
/// truncate for the same reason — a title long enough to wrap would make one
/// row taller than every other.
/// Stated as a literal because `Pixels` arithmetic is not `const`; the test
/// `the_declared_row_height_is_the_designed_geometry` is what ties it to
/// `COVER` and `SPACE_XS`, and fails if either moves.
pub const ROW_HEIGHT: gpui::Pixels = px(54.);

/// Which 16 px control the row draws at its trailing edge, or that it draws
/// none.
///
/// Named controls rather than a free-form `trailing(AnyElement)` slot: a
/// windowed list is told [`ROW_HEIGHT`] in advance, and a free slot would let a
/// caller put something taller than the row into it — the scroll extent would
/// then drift with no panic and no warning. Neither drawn control can, because
/// neither is taller than the 40 px cover beside it.
///
/// [`TrailingControl::Absent`] is a third answer rather than a styling of the
/// other two. A row on a surface that cannot act — an anonymous session, a set
/// that is not loaded, the player's queue panel — draws *no* control, because a
/// greyed-out or inert heart still claims an action the row will not honour.
/// Absence removes the glyph and its box: nothing is reserved where it would
/// have been, and nothing else in the row moves, since the duration slot is
/// pinned to the row's trailing edge by its own reservation rather than by
/// whatever sits to its left.
///
/// ```
/// use ui::{TrackRow, TrailingControl};
///
/// // One row type, three answers: a search-history row carries `x`,
/// // `liked(..)` is the same field seen through the default heart, and a row
/// // with nothing to offer carries no control at all.
/// let rows = vec![
///     TrackRow::new("history-0", "кино").trailing(TrailingControl::Remove),
///     TrackRow::new("track-0", "Хмурый").liked(true),
///     TrackRow::new("queue-0", "Хмурый").trailing(TrailingControl::Absent),
/// ];
///
/// assert_eq!(rows.len(), 3);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrailingControl {
    /// The design's default: an outlined `heart` in the row's dim text colour,
    /// and the filled `heart-filled` in `like-active` once the track is liked.
    Like { liked: bool },
    /// An `x`, for a row the user removes from a list rather than likes — the
    /// search-history rows (design §11).
    Remove,
    /// No control at all: the row draws nothing at its trailing edge, and
    /// leaves no gap or placeholder where a control would have been.
    Absent,
}

/// One track: cover, title, artist, a trailing control and a duration
/// (design §4.3).
///
/// Two callbacks rather than one, because a single callback would make the
/// trailing control impossible to click without also starting the track.
#[derive(IntoElement)]
pub struct TrackRow {
    id: ElementId,
    title: SharedString,
    artist: SharedString,
    duration: Option<Duration>,
    trailing: TrailingControl,
    /// Resolved address of this track's artwork, drawn inside the cover box.
    ///
    /// An address, not a decoded image: this crate is stateless and network
    /// free, so a widget that took pixels would force its caller to ask a cache
    /// for them during `render`, which is the mutation-in-render the layering
    /// forbids. `None` is the ordinary case — a track the service gave no
    /// `cover_uri` for — and it draws as the box's fill alone.
    cover: Option<SharedString>,
    /// Designed-placeholder fill for the cover box. Not a cover.
    ///
    /// Set by content that stands in for data which does not exist, so those
    /// rows read as deliberate colour rather than as one uniform grey. A real
    /// track's artwork arrives through `cover` instead, and a row may carry
    /// both: the tint is then what shows while the image is still loading, or
    /// if it never arrives.
    tint: Option<Hsla>,
    /// Whether this row stands in for content that does not exist yet.
    provisional: bool,
    on_activate: Option<ClickHandler>,
    on_trailing_click: Option<ClickHandler>,
    /// Whether this row's context menu is open.
    ///
    /// The one piece of the row's state that the pointer cannot answer. Hover
    /// is resolved during paint, costs nothing and needs no entity; an open
    /// menu outlives the pointer -- it has to hold the row's hover form while
    /// the pointer is over the menu and therefore off the row -- so it is the
    /// caller's state, passed in.
    menu_open: bool,
    /// Opening and closing the menu, reported as one intent.
    ///
    /// `None` is a row that offers no menu at all, and such a row keeps its
    /// duration when hovered rather than swapping in an ellipsis that would
    /// open nothing. Home's placeholder rows and the search-history rows are
    /// built this way.
    on_menu: Option<ClickHandler>,
    /// The actions the menu offers, flat and already filtered to the ones this
    /// caller can perform. An action the caller left out is absent from the
    /// menu rather than drawn inert, and an empty list means the row offers no
    /// menu at all.
    menu: Vec<ContextMenuItem>,
    /// Closing the menu because the user pressed somewhere else, or pressed
    /// Escape.
    ///
    /// Separate from [`TrackRow::on_menu`]: the trigger's click is a toggle the
    /// user aimed at, and a press outside is a dismissal they did not.
    on_menu_dismiss: Option<DismissHandler>,
    /// What choosing an item does before the item's own action — close this
    /// menu. Separate from [`Self::on_menu_dismiss`] because that one stamps the
    /// row so its trigger does not reopen what the press dismissed, and a
    /// stamp left by an *item* would swallow the next press on the trigger.
    on_menu_activated: Option<DismissHandler>,
    /// The focus the open menu takes, so Escape can reach it.
    ///
    /// Escape cannot be an action bound at the shell: gpui dispatches from the
    /// focused element outwards, and a row inside a list is not on that path
    /// unless something in it holds focus. The handle is the caller's -- it has
    /// to outlive the frame to be focused on open and released on close, and
    /// this row is rebuilt every frame.
    menu_focus: Option<FocusHandle>,
}

impl TrackRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            artist: SharedString::default(),
            duration: None,
            trailing: TrailingControl::Like { liked: false },
            cover: None,
            tint: None,
            provisional: false,
            on_activate: None,
            on_trailing_click: None,
            menu_open: false,
            on_menu: None,
            menu: Vec::new(),
            on_menu_dismiss: None,
            on_menu_activated: None,
            menu_focus: None,
        }
    }

    pub fn artist(mut self, artist: impl Into<SharedString>) -> Self {
        self.artist = artist.into();
        self
    }

    /// The track's length. Rendered `m:ss`; omitted when the service gave none.
    pub fn duration(mut self, duration: Option<Duration>) -> Self {
        self.duration = duration;
        self
    }

    /// Whether the like control is filled. A thin setter over
    /// [`TrailingControl::Like`], so the row's many like-carrying call sites
    /// stay a one-word change and the two knobs cannot disagree.
    pub fn liked(mut self, liked: bool) -> Self {
        self.trailing = TrailingControl::Like { liked };
        self
    }

    /// Which control the trailing edge draws. `Like { liked: false }` unless
    /// set, which is what the design draws on every row but a history row.
    pub fn trailing(mut self, trailing: TrailingControl) -> Self {
        self.trailing = trailing;
        self
    }

    /// This track's artwork, already resolved to an address by the caller
    /// (`ymapi::cover_url`). `None`, empty and whitespace-only all mean "draw
    /// the box's fill alone": an address made of blanks addresses nothing, and
    /// filtering it here spares every call site from doing so — exactly as
    /// `Avatar::src` filters an empty portrait (`avatar.rs:64-68`).
    pub fn cover(mut self, cover: Option<impl Into<SharedString>>) -> Self {
        self.cover = cover
            .map(Into::into)
            .filter(|cover| !cover.trim().is_empty());
        self
    }

    pub fn tint(mut self, tint: impl Into<Hsla>) -> Self {
        self.tint = Some(tint.into());
        self
    }

    /// Marks the row as standing in for content that does not exist yet.
    pub fn provisional(mut self, provisional: bool) -> Self {
        self.provisional = provisional;
        self
    }

    /// Play, or whatever the caller decides activation means.
    pub fn on_activate(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_activate = Some(Rc::new(handler));
        self
    }

    /// The trailing control's click, whatever that control is: the heart
    /// toggles a like, the `x` removes the row. One callback, named for the
    /// slot rather than for either control — a removal fired through something
    /// called `on_toggle_like` is exactly the kind of lie this row's own
    /// trailing choice exists to remove.
    pub fn on_trailing_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_trailing_click = Some(Rc::new(handler));
        self
    }

    /// Offer this row a context menu, and say what activating its trigger does.
    ///
    /// Attaching the handler is what puts the ellipsis in the trailing cell:
    /// the cell swaps its duration for a trigger exactly when there is
    /// something behind the trigger, which is the same rule the trailing
    /// control already follows. A row built without this keeps its duration in
    /// every state.
    pub fn on_menu(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }

    /// Whether this row's menu is currently open, which the caller owns.
    ///
    /// Setting it draws every hover affordance unconditionally, so the row
    /// keeps its hovered form while the pointer is over the menu -- and draws
    /// the trigger in `text_primary`, so the row the menu belongs to is legible
    /// from the row itself.
    pub fn menu_open(mut self, open: bool) -> Self {
        self.menu_open = open;
        self
    }

    /// The actions the menu draws while it is open.
    pub fn menu(mut self, items: Vec<ContextMenuItem>) -> Self {
        self.menu = items;
        self
    }

    /// What a press outside the open menu, or an Escape, does.
    pub fn on_menu_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_menu_dismiss = Some(Rc::new(handler));
        self
    }

    /// What choosing an item does, before the item's own action.
    pub fn on_menu_activated(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_menu_activated = Some(Rc::new(handler));
        self
    }

    /// The focus the open menu takes, so Escape reaches it.
    pub fn menu_focus(mut self, handle: FocusHandle) -> Self {
        self.menu_focus = Some(handle);
        self
    }
}

/// `m:ss`, the form the design writes durations in — `1:24`, `4:11`.
///
/// Public because the player bar and the queue panel render the same form, and
/// this crate is the only one both of them and `TrackRow` can reach: the
/// framework-free `model/` layer may not depend on it, and it may not depend on
/// `model/`.
pub fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}

/// The glyph, its colour and the name its element id is built from, for one
/// trailing control — or `None` when the row draws no control at all.
///
/// `None` is what makes absence a value rather than an element that happens not
/// to be built: `render` builds the trailing child only when this answers, so a
/// row with nothing to offer has no box, no glyph and no reserved gap.
///
/// Lifted out of `render` so the choice is a value a test can read: the liked
/// and the unliked state have to differ in *both* the glyph and the colour, and
/// nothing about an element tree built inside `render` says so out loud.
///
/// Both controls are one 16 px glyph, and each sets its own colour: `svg()`
/// rasterises to an alpha mask tinted by the element's own computed text colour
/// and inherits none, so a glyph that names no colour paints nothing at all.
///
/// One `liked` flag chooses the glyph and the colour together, rather than two
/// branches that could disagree. The filled heart is `heart`'s own outer
/// contour with the inner cut dropped (`tools/icons/extract.py`), so the two
/// states are one silhouette and the toggle does not move under the pointer.
///
/// The third colour is what the glyph becomes while the row is hovered or its
/// menu is open, or `None` for a control that does not react. Only the dim
/// controls brighten: `like_active` is already the strongest form the heart
/// has, and a liked heart that changed under the pointer would make "liked"
/// ambiguous -- the user would have to move the mouse away to read the state.
fn trailing_glyph(
    trailing: TrailingControl,
    tokens: &theme::Tokens,
) -> Option<(AppIcon, Hsla, Option<Hsla>, &'static str)> {
    match trailing {
        TrailingControl::Like { liked: true } => {
            Some((AppIcon::HeartFilled, tokens.like_active, None, "like"))
        }
        TrailingControl::Like { liked: false } => Some((
            AppIcon::Heart,
            tokens.text_tertiary,
            Some(tokens.text_secondary),
            "like",
        )),
        TrailingControl::Remove => Some((
            AppIcon::X,
            tokens.text_tertiary,
            Some(tokens.text_secondary),
            "remove",
        )),
        TrailingControl::Absent => None,
    }
}

impl RenderOnce for TrackRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        // `None` is the absent control, and it is answered here so the whole
        // trailing child — box, glyph, id and test selector — is built or not
        // built as one decision.
        let trailing = trailing_glyph(self.trailing, &tokens).map(
            |(glyph, glyph_color, hovered_color, control)| {
                (
                    glyph,
                    glyph_color,
                    hovered_color,
                    ElementId::Name(format!("{}-{control}", self.id).into()),
                )
            },
        );
        let activate_id = ElementId::Name(format!("{}-activate", self.id).into());
        let menu_id = ElementId::Name(format!("{}-menu", self.id).into());
        // Read before `self.on_activate` is moved into the activate target
        // below. The cover's play affordance advertises *that* callback, so a
        // row which has none draws none: an overlay promising a play that does
        // not happen is the same defect as an ellipsis opening nothing.
        let activatable = self.on_activate.is_some();
        let menu_open = self.menu_open;
        let on_menu = self.on_menu;
        let menu = self.menu;
        let on_menu_dismiss = self.on_menu_dismiss;
        let on_menu_activated = self.on_menu_activated;
        let menu_focus = self.menu_focus;
        // Derived from the row's own id so two rows in one window do not collide.
        // Cloned rather than formatted here because the closure below is never
        // called outside a test build, so the string is never built in the app.
        let selector_id = self.id.clone();
        // Same purpose as the trailing control's selector: absence is a claim
        // this widget makes -- a row with no menu paints no trigger at all --
        // and only a test with a window can observe a box that is not there.
        let trigger_selector = self.id.clone();
        let popup_selector = self.id.clone();
        let on_trailing_click = self.on_trailing_click;

        h_flex()
            .id(self.id)
            .group(TRACK_ROW_GROUP)
            .w_full()
            // Declared, not derived: a windowed list is told this height in
            // advance. The value is what the row already measured, so nothing
            // moves.
            .h(ROW_HEIGHT)
            .flex_none()
            .items_center()
            .gap(theme::SPACE_M)
            .px(theme::SPACE_S)
            .py(theme::SPACE_XS)
            .rounded(theme::RADIUS_M)
            .bg(tokens.transparent)
            .hover(|this| this.bg(tokens.hover_overlay))
            .child(
                // The activate target is the cover and the text, not the whole
                // row: nesting the like control inside a clickable row would fire
                // both handlers on one click, and occluding the heart would drop
                // the row's hover fill whenever the pointer crossed it.
                h_flex()
                    .id(activate_id)
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(theme::SPACE_M)
                    .when_some(self.on_activate, |this, handler| {
                        this.cursor_pointer()
                            .on_click(move |event, window, cx| handler(event, window, cx))
                    })
                    .child(
                        // This box is the cover's loading state, its failed
                        // state and its empty state, all three at once: it keeps
                        // drawing its fill and merely gains a child once there is
                        // an address. No spinner and no fade, because the app has
                        // none — a cover is drawn or it is not.
                        div()
                            .flex_none()
                            .size(COVER)
                            .rounded(theme::RADIUS_S)
                            // The crop. `ObjectFit::Cover` deliberately returns
                            // bounds *larger* than the box on one axis for
                            // non-square artwork (`gpui-0.2.2/src/style.rs:112-132`)
                            // and `Img::paint` paints at exactly those bounds
                            // (`.../elements/img.rs:467-483`), so without a clip
                            // a tall cover is drawn straight over the title beside
                            // it. A box's own `rounded()` shapes its quad and
                            // clips nothing: GPUI installs a clip only through
                            // `style.overflow_mask`, which is `None` while both
                            // axes are the default `Overflow::Visible`
                            // (`.../style.rs:559-563`), applied at
                            // `.../elements/div.rs:1673-1674`.
                            //
                            // The mask is a plain rectangle — `ContentMask` is one
                            // `Bounds` and nothing else (`.../window.rs:1283-1286`)
                            // — so it stops the bleed and rounds nothing. The
                            // radius on the image below is still what rounds the
                            // corners, and it lands on the box's own corners
                            // exactly when the fitted bounds equal the box, which
                            // is every square cover: the service's `WxH` sizes are
                            // all square. Genuinely non-square artwork keeps square
                            // corners on the overflowing axis, because GPUI has no
                            // rounded content mask to ask for.
                            //
                            // Layout is untouched: `flex_none` with an explicit
                            // `size(COVER)` leaves nothing for the automatic
                            // minimum size this property alters
                            // (`.../style.rs:1155-1165`), so `ROW_HEIGHT` cannot move.
                            .overflow_hidden()
                            .bg(self.tint.unwrap_or(tokens.cover_placeholder))
                            // Provisional content is dimmed rather than captioned;
                            // the section that holds the rows carries the wording.
                            .when(self.provisional, |this| this.opacity(0.55))
                            .when_some(self.cover, |this, url| {
                                // `size_full()` states *both* dimensions on
                                // purpose. A loaded `Img` writes its own bitmap's
                                // aspect ratio into `style.aspect_ratio` and then
                                // resolves any `Length::Auto` dimension from that
                                // bitmap (`gpui-0.2.2/src/elements/img.rs:335-364`),
                                // so a single unstated dimension would let the
                                // artwork resize this box — and a row that
                                // disagreed with `ROW_HEIGHT` corrupts a windowed
                                // list's scroll extent with no panic and no
                                // warning.
                                //
                                // The radius is repeated on the image because the
                                // parent's rounding does not clip it.
                                //
                                // No `with_loading`: it needs element state, and
                                // there is no loading visual to show anyway. No
                                // `with_fallback`: an errored `Img` paints
                                // nothing, so the fill behind it already *is* the
                                // fallback. Same shape `Avatar` already uses at
                                // `avatar.rs:152-157`.
                                this.child(
                                    img(url)
                                        .size_full()
                                        .rounded(theme::RADIUS_S)
                                        .object_fit(ObjectFit::Cover),
                                )
                            })
                            // The hover play affordance, drawn *after* the
                            // artwork so it lands on top of it -- paint order
                            // is tree order and there is no z-index to say so
                            // otherwise.
                            //
                            // Present in every state and merely transparent at
                            // rest, rather than built on hover: hover is
                            // resolved during paint, so an element that
                            // appeared would need the row's hovered-ness to be
                            // entity state, and every pointer crossing of a row
                            // boundary would repaint a windowed list of
                            // thousands. A style refinement cannot add a child,
                            // but it can carry an `opacity`
                            // (`gpui-0.2.2/src/style.rs:260`), so the child is
                            // always built and only its opacity moves.
                            //
                            // It sits inside the activate target and over the
                            // cover, so the click it receives is the row's own
                            // activation -- there is no second callback for it,
                            // because it is an affordance and not a control.
                            .when(activatable, |this| {
                                this.relative().child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(tokens.cover_scrim)
                                        // `white()`, not `text_on_dark`: the
                                        // design draws #FFFFFF here, and this
                                        // glyph is on artwork rather than on
                                        // the app's own dark surfaces, which is
                                        // what that token is calibrated for.
                                        .child(
                                            svg()
                                                .path(AppIcon::Play.path())
                                                .size(COVER_PLAY)
                                                .text_color(white()),
                                        )
                                        .when(!menu_open, |this| {
                                            this.opacity(0.).group_hover(TRACK_ROW_GROUP, |style| {
                                                style.opacity(1.)
                                            })
                                        }),
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            // The meta column is the one that yields, so a long
                            // title shrinks instead of pushing the duration out.
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w_full()
                                    // One line, ellipsised. Wrapping would make
                                    // this row taller than its neighbours, which
                                    // a windowed list cannot represent — and the
                                    // column already clipped a wrapped second
                                    // line mid-glyph, so this replaces an
                                    // accidental clip with an intentional one.
                                    .truncate()
                                    .type_scale(theme::TEXT_BODY_MEDIUM)
                                    .text_color(tokens.text_primary)
                                    .child(self.title),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_tertiary)
                                    .child(self.artist),
                            ),
                    ),
            )
            // Built only when there *is* a control. An absent control leaves no
            // box and no gap behind it, which is what "removed, not disabled"
            // means in the layout rather than only in the paint — and the
            // duration slot beside it does not move, because it is pinned to
            // the row's trailing edge by its own reservation.
            .when_some(
                trailing,
                |row, (glyph, glyph_color, hovered_color, control_id)| {
                    row.child(
                        h_flex()
                            .id(control_id)
                            .flex_none()
                            // Test-only handle on this element's painted bounds. A no-op
                            // outside `cfg(any(test, feature = "test-support"))`
                            // (`gpui-0.2.2/src/elements/div.rs:704-721`), and `packages/ui`
                            // never enables the feature, so the app compiles the empty
                            // branch. It is here because the guarantee this row now makes
                            // is about a painted *x*, and only a test with a window can
                            // read one — `cargo test -p ui` has no window at all. It is
                            // also how *absence* is checkable: an absent control paints
                            // no bounds for this selector to find.
                            .debug_selector(move || format!("{selector_id}-trailing"))
                            .child(
                                svg()
                                    .path(glyph.path())
                                    .size(HEART)
                                    // The dim controls brighten with the row; the
                                    // liked heart does not, and answers `None`
                                    // above. Written as a colour on the resting
                                    // element and a refinement over it, rather than
                                    // two branches, so a control that does not
                                    // react simply has no refinement.
                                    .text_color(match (hovered_color, menu_open) {
                                        (Some(hovered), true) => hovered,
                                        _ => glyph_color,
                                    })
                                    .when_some(
                                        hovered_color.filter(|_| !menu_open),
                                        |this, hovered| {
                                            this.group_hover(TRACK_ROW_GROUP, move |style| {
                                                style.text_color(hovered)
                                            })
                                        },
                                    ),
                            )
                            // The cursor and the hover response live here, beside the
                            // click, rather than on the chain above: a control that
                            // advertises a click it does not have is a defect, and the
                            // row is rendered without this callback on every surface
                            // that has nothing for the control to do.
                            .when_some(on_trailing_click, |this, handler| {
                                this.cursor_pointer()
                                    .rounded(theme::RADIUS_S)
                                    .hover(|this| this.bg(tokens.hover_overlay))
                                    .on_click(move |event, window, cx| handler(event, window, cx))
                            }),
                    )
                },
            )
            .child(
                // The reservation, and the whole point of it: this box is drawn
                // whether or not there is a duration, so the control beside it
                // starts at the same *x* on every row of a list. Only its
                // *contents* are conditional — a durationless row draws an empty
                // box of declared width rather than no box, which is what stops
                // the control sliding right by the duration's width plus one
                // `SPACE_M`.
                //
                // `min_w`, not `w`: past the reservation the slot grows rather
                // than clipping. A clipped duration would read as a different,
                // wrong duration (`128:0`), and only that row's own control
                // moves.
                //
                // `justify_end()` is what right-aligns the string, and
                // `Styled::text_right()` is deliberately not used. It exists
                // (`gpui-0.2.2/src/styled.rs:117-119`) but is inert for this
                // shape: the paint path aligns within the *text element's own*
                // bounds (`.../src/elements/text.rs:459-476`,
                // `.../src/text_system/line.rs:569-590` computing
                // `origin.x + align_width - line_width`), and a measured leaf's
                // bounds equal its glyph run (`.../src/elements/text.rs:346-430`),
                // so `align_width - line_width` is zero. Flex `justify-content`
                // is a box-level decision Taffy makes instead, and it does not
                // depend on how text alignment resolves.
                h_flex()
                    .flex_none()
                    .min_w(DURATION_SLOT)
                    .justify_end()
                    .items_center()
                    // Positioning ground for the trigger below, which is drawn
                    // *over* the duration rather than beside it: the design
                    // swaps one for the other in one cell, and two cells would
                    // move the like control by the width of whichever is not
                    // showing.
                    .relative()
                    .when_some(self.duration, |this, duration| {
                        this.child(
                            div()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_tertiary)
                                .child(format_duration(duration))
                                // Fades out from under the trigger, and only
                                // when there is a trigger to replace it. A row
                                // with no menu keeps its duration in every
                                // state.
                                .when(on_menu.is_some(), |this| {
                                    if menu_open {
                                        this.opacity(0.)
                                    } else {
                                        this.group_hover(TRACK_ROW_GROUP, |style| style.opacity(0.))
                                    }
                                }),
                        )
                    })
                    .when_some(on_menu, |this, handler| {
                        this.child(
                            div()
                                .id(menu_id)
                                // `inset_0` on an absolute child of the
                                // `relative()` cell fills it exactly, so the
                                // trigger's own alignment -- and not a guess at
                                // the duration's width -- is what puts it where
                                // the duration was.
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_end()
                                .cursor_pointer()
                                .debug_selector(move || format!("{trigger_selector}-trigger"))
                                .child(svg().path(AppIcon::Ellipsis.path()).size(HEART).text_color(
                                    if menu_open {
                                        tokens.text_primary
                                    } else {
                                        tokens.text_secondary
                                    },
                                ))
                                .when(!menu_open, |this| {
                                    this.opacity(0.)
                                        .group_hover(TRACK_ROW_GROUP, |style| style.opacity(1.))
                                })
                                .on_click(move |event, window, cx| handler(event, window, cx)),
                        )
                    })
                    // The popup, drawn from inside the cell the trigger is in.
                    //
                    // `anchored()` with no explicit position anchors at the
                    // element's own rendered location, and this one is placed
                    // at the cell's bottom-right corner, so the popup's
                    // top-right lands exactly on the trigger's right edge just
                    // below the row -- with no measured bounds to record and
                    // nothing to go stale when the list scrolls.
                    //
                    // `deferred` is what makes drawing it here legal at all.
                    // Paint order is tree order with no z-index, so a popup
                    // painted in place would go under every row after this one;
                    // and `v_virtual_list` clips its items, so it would also be
                    // cut off at the viewport edge. A deferred child is
                    // prepainted and painted at the top level, after every
                    // ancestor and outside their content masks
                    // (`gpui-0.2.2/src/window.rs:2157-2190`), which answers
                    // both at once.
                    //
                    // `snap_to_window_with_margin` is what keeps a menu opened
                    // on the last visible row fully on screen, rather than the
                    // view computing flip-up geometry itself.
                    .when(menu_open && !menu.is_empty(), |this| {
                        this.child(
                            div()
                                .absolute()
                                .right_0()
                                .bottom_0()
                                .w(px(0.))
                                .h(px(0.))
                                .child(
                                    deferred(
                                        anchored()
                                            .anchor(Corner::TopRight)
                                            .snap_to_window_with_margin(theme::SPACE_S)
                                            .child(
                                                div()
                                                    .when_some(menu_focus, |this, handle| {
                                                        this.track_focus(&handle)
                                                    })
                                                    .when_some(on_menu_dismiss, |this, dismiss| {
                                                        let on_escape = Rc::clone(&dismiss);
                                                        this.on_mouse_down_out(
                                                            move |_, window, cx| {
                                                                dismiss(window, cx)
                                                            },
                                                        )
                                                        .on_key_down(move |event, window, cx| {
                                                            if event.keystroke.key == "escape" {
                                                                on_escape(window, cx);
                                                            }
                                                        })
                                                    })
                                                    .debug_selector(move || {
                                                        format!("{popup_selector}-popup")
                                                    })
                                                    .child(ContextMenu::new(menu).when_some(
                                                        on_menu_activated,
                                                        |this, close| this.on_activate(close),
                                                    )),
                                            ),
                                    )
                                    .with_priority(1),
                                ),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource as _;

    use super::*;
    use crate::Assets;

    #[test]
    fn durations_render_as_minutes_and_padded_seconds() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(9)), "0:09");
        assert_eq!(format_duration(Duration::from_secs(84)), "1:24");
        assert_eq!(format_duration(Duration::from_secs(251)), "4:11");
        assert_eq!(format_duration(Duration::from_secs(600)), "10:00");
    }

    /// The declared height must equal the geometry the design specifies, so that
    /// a future change to the cover size or the row padding fails here rather
    /// than silently corrupting a windowed list's scroll extent.
    #[test]
    fn the_declared_row_height_is_the_designed_geometry() {
        // Design §4.3: a 40 px cover with padding [7,10]. The cover is the
        // tallest child, so the row is the cover plus 7 above and 7 below.
        assert_eq!(COVER, px(40.), "the design's cover size changed");
        assert_eq!(
            theme::SPACE_XS,
            px(7.),
            "the row's vertical padding changed"
        );
        assert_eq!(
            ROW_HEIGHT,
            COVER + theme::SPACE_XS + theme::SPACE_XS,
            "the declared height no longer matches the row's own geometry"
        );
        // Stated as a literal too: this is the number a windowed list is given
        // in advance, so it is worth failing on the value and not only on the
        // sum that produces it.
        assert_eq!(ROW_HEIGHT, px(54.), "the declared row height moved");

        // And no choice of trailing control may move it. Both are one 16 px
        // glyph, well inside the cover that sets the height — which is the
        // whole reason the slot is two named controls rather than a free-form
        // element a caller could make taller than the row.
        assert_eq!(HEART, px(16.), "the trailing glyph size changed");
        for trailing in [
            TrailingControl::Like { liked: false },
            TrailingControl::Like { liked: true },
            TrailingControl::Remove,
            TrailingControl::Absent,
        ] {
            let row = TrackRow::new("t", "Хмурый").trailing(trailing);

            assert_eq!(row.trailing, trailing, "the builder dropped the control");
            assert!(
                HEART < COVER,
                "the {trailing:?} control ({HEART:?}) is now taller than the \
                 cover ({COVER:?}), so ROW_HEIGHT no longer describes the row"
            );
        }
    }

    /// The reserved duration slot must be at least as wide as the widest
    /// duration the shipped font can draw, or the trailing control it exists to
    /// pin would be pushed by an ordinary track and the reservation would be a
    /// decoration rather than a guarantee.
    ///
    /// The bound is computed from `Inter-Regular.ttf` itself rather than from a
    /// copied-out number, so the constant cannot drift from the file: replacing
    /// the bundled font with one whose figures are wider fails here. That
    /// matters more than usual, because an earlier draft of this widget's design
    /// asserted a hand-measured advance that turned out to be wrong for every
    /// glyph, and a test built on the same copied number would have agreed with
    /// it.
    ///
    /// `4` is Inter's widest figure, so `44:44` is the worst case in the
    /// two-digit-minute range every track in a music catalogue falls into.
    #[test]
    fn the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw() {
        let bytes = Assets
            .load("fonts/Inter-Regular.ttf")
            .expect("the bundled font is readable")
            .expect("fonts/Inter-Regular.ttf is embedded");
        let face = ttf_parser::Face::parse(&bytes, 0).expect("the bundled font parses");

        let advance = |ch: char| {
            let glyph = face
                .glyph_index(ch)
                .unwrap_or_else(|| panic!("the bundled font has no glyph for {ch:?}"));
            f32::from(
                face.glyph_hor_advance(glyph)
                    .unwrap_or_else(|| panic!("{ch:?} has no horizontal advance")),
            )
        };

        // Font units, so the ratio to `unitsPerEm` is what scales to a size.
        let widest_digit = ('0'..='9').map(advance).fold(0., f32::max);
        let em = f32::from(face.units_per_em());
        // The widest `mm:ss`: four of the widest figure either side of a colon.
        let widest_duration = theme::TEXT_SMALL.size * ((4. * widest_digit + advance(':')) / em);

        assert!(
            DURATION_SLOT >= widest_duration,
            "the widest mm:ss the bundled font draws ({widest_duration:?}) no longer fits \
             DURATION_SLOT ({DURATION_SLOT:?}), so an ordinary track moves the trailing control"
        );
        // Stated as a literal too: this is the number the layout is given, so it
        // is worth failing on the value and not only on the bound that admits it.
        assert_eq!(DURATION_SLOT, px(40.), "the declared duration slot moved");
    }

    /// `format_duration` must keep every ordinary track inside two-digit
    /// minutes, so that a change widening every string in the app fails here,
    /// next to the constant it would invalidate.
    ///
    /// What this does **not** mean: it is not the geometric boundary. The slot
    /// holds 40 px of shaped text, not a glyph count, and Inter's figures are
    /// proportional — `128:04` is six glyphs and still fits at 38.40 px, while
    /// `444:44` at the same count does not at 42.22 px. So this test bounds the
    /// *string* and
    /// `the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw`
    /// bounds the *width*; neither substitutes for the other.
    #[test]
    fn format_duration_stays_within_two_digit_minutes_for_any_track_length() {
        // Every length a music catalogue actually holds, up to `99:59`.
        for secs in [0, 9, 84, 251, 599, 5999] {
            let rendered = format_duration(Duration::from_secs(secs));

            assert!(
                rendered.chars().count() <= 5,
                "format_duration({secs}) rendered {rendered:?}, wider than the \
                 two-digit-minute form DURATION_SLOT is sized for"
            );
        }

        // Past an hour and forty minutes the string grows a glyph. That is
        // stated rather than prevented: the slot still holds both of these.
        for secs in [6000, 7684] {
            let rendered = format_duration(Duration::from_secs(secs));

            assert_eq!(
                rendered.chars().count(),
                6,
                "format_duration({secs}) rendered {rendered:?}, not the expected \
                 three-digit-minute form"
            );
        }
    }

    /// The meta column's two lines must stay shorter than the cover, or the
    /// cover would stop being what sets the row's height and `ROW_HEIGHT` would
    /// be wrong.
    #[test]
    fn the_cover_is_the_tallest_thing_in_the_row() {
        let title = theme::TEXT_BODY_MEDIUM.size * theme::TEXT_BODY_MEDIUM.line_height;
        let artist = theme::TEXT_SMALL.size * theme::TEXT_SMALL.line_height;
        // Plus the meta column's own 1 px gap.
        let meta = title + artist + px(1.);

        assert!(
            meta < COVER,
            "the meta column ({meta:?}) is now taller than the cover ({COVER:?}), \
             so ROW_HEIGHT no longer describes the row"
        );
    }

    #[test]
    fn a_row_starts_unliked_untinted_and_real() {
        let row = TrackRow::new("t", "Хмурый");

        assert_eq!(row.trailing, TrailingControl::Like { liked: false });
        assert!(row.tint.is_none());
        assert!(row.cover.is_none());
        assert!(row.duration.is_none());
        assert!(!row.provisional);
        assert!(
            row.on_menu.is_none(),
            "a row offered a menu it was not given"
        );
        assert!(!row.menu_open);
    }

    /// The trailing cell swaps its duration for the trigger, so the trigger has
    /// to be offered exactly when there is something behind it. A row built
    /// without `on_menu` keeps its duration in every state; the alternative is
    /// an ellipsis that opens nothing, which is the defect the playlist hero's
    /// own `More` was left unbuilt to avoid.
    #[test]
    fn the_menu_trigger_is_offered_only_where_a_menu_was_wired() {
        let bare = TrackRow::new("t", "Хмурый");
        assert!(bare.on_menu.is_none());

        let wired = TrackRow::new("t", "Хмурый").on_menu(|_, _, _| {});
        assert!(wired.on_menu.is_some());
        // Wiring the menu does not open it: the open state is the caller's, and
        // a row that opened its own menu on construction would open one per
        // frame in a windowed list.
        assert!(!wired.menu_open);
        assert!(TrackRow::new("t", "Хмурый").menu_open(true).menu_open);
    }

    /// The play affordance advertises the row's *activation*, so it may not be
    /// drawn on a row that has none. Home's placeholder rows are the case: they
    /// activate, but the provisional shelf rows around them are the pattern
    /// this rule exists for, and a scrim promising a play that never happens is
    /// the same defect as a trigger that opens nothing.
    #[test]
    fn the_cover_affordance_follows_the_activate_callback() {
        assert!(TrackRow::new("t", "Хмурый").on_activate.is_none());
        assert!(
            TrackRow::new("t", "Хмурый")
                .on_activate(|_, _, _| {})
                .on_activate
                .is_some()
        );
    }

    /// The two like states must differ in the glyph *and* in the colour. A
    /// branch that collapsed to one glyph would leave the state readable only
    /// as a tint, which is what this row used to do and what the like control
    /// exists to fix; a branch that collapsed to one colour would draw a filled
    /// heart in the resting grey. Neither failure is visible in a passing build
    /// any other way.
    #[test]
    fn the_two_like_states_differ_in_both_glyph_and_colour() {
        let tokens = theme::Tokens::light();

        let (liked_glyph, liked_colour, liked_hovered, liked_control) =
            trailing_glyph(TrailingControl::Like { liked: true }, &tokens)
                .expect("the liked control draws a glyph");
        let (unliked_glyph, unliked_colour, unliked_hovered, unliked_control) =
            trailing_glyph(TrailingControl::Like { liked: false }, &tokens)
                .expect("the unliked control draws a glyph");

        assert_eq!(liked_glyph, AppIcon::HeartFilled);
        assert_eq!(unliked_glyph, AppIcon::Heart);
        assert_ne!(
            liked_glyph, unliked_glyph,
            "both like states draw the same glyph"
        );

        assert_eq!(liked_colour, tokens.like_active);
        assert_eq!(unliked_colour, tokens.text_tertiary);
        assert_ne!(
            liked_colour, unliked_colour,
            "both like states draw the same colour"
        );

        // The liked colour is its own token, not the accent the row used to
        // borrow: the accent already means transport and active elsewhere.
        assert_ne!(
            liked_colour, tokens.accent,
            "the liked heart is painted in the accent again"
        );

        // And both are still the same control, so the id the click and the test
        // selector are built from does not depend on the state.
        assert_eq!(liked_control, "like");
        assert_eq!(unliked_control, "like");

        // Only the dim state brightens with the row. The liked heart is already
        // at full strength, and a liked heart that changed under the pointer
        // would leave "liked" readable only by moving the mouse away.
        assert_eq!(unliked_hovered, Some(tokens.text_secondary));
        assert_eq!(
            liked_hovered, None,
            "the liked heart was given a hover colour"
        );
    }

    /// The remove control is the same 16 px slot doing the same job, so it
    /// takes the same brightening. Written out because the two controls are
    /// separate match arms and nothing else would notice one of them being
    /// left behind.
    #[test]
    fn the_remove_control_brightens_with_the_row_too() {
        let tokens = theme::Tokens::light();
        let (glyph, resting, hovered, control) =
            trailing_glyph(TrailingControl::Remove, &tokens).expect("remove draws a glyph");

        assert_eq!(glyph, AppIcon::X);
        assert_eq!(resting, tokens.text_tertiary);
        assert_eq!(hovered, Some(tokens.text_secondary));
        assert_eq!(control, "remove");
    }

    /// The dark palette has to make the same two choices, because the glyph is
    /// chosen from the flag and the colour from the palette, and only one of
    /// those two is appearance-dependent.
    #[test]
    fn the_like_states_stay_distinct_in_the_dark_palette() {
        let tokens = theme::Tokens::dark();

        let (liked_glyph, liked_colour, _, _) =
            trailing_glyph(TrailingControl::Like { liked: true }, &tokens)
                .expect("the liked control draws a glyph");
        let (unliked_glyph, unliked_colour, _, _) =
            trailing_glyph(TrailingControl::Like { liked: false }, &tokens)
                .expect("the unliked control draws a glyph");

        assert_ne!(liked_glyph, unliked_glyph);
        assert_ne!(liked_colour, unliked_colour);
        assert_eq!(
            liked_colour,
            theme::Tokens::light().like_active,
            "the liked colour is theme-independent"
        );
    }

    /// The absent control must resolve to no glyph at all, in either palette.
    ///
    /// This is the value the render path branches on, so it is what says
    /// "removed" rather than "drawn in a dimmer colour": there is no glyph and
    /// no colour to draw one in, so no styling of `Absent` can bring a heart
    /// back. A branch that answered with a transparent glyph would still build
    /// the box, still claim the row's trailing edge and still be findable by
    /// the test selector, which is exactly the inert control this variant
    /// exists to remove.
    #[test]
    fn the_absent_control_resolves_to_no_glyph() {
        for tokens in [theme::Tokens::light(), theme::Tokens::dark()] {
            assert!(
                trailing_glyph(TrailingControl::Absent, &tokens).is_none(),
                "the absent control still resolved to a glyph"
            );
        }

        // And it is a control the builder really carries, so a caller asking
        // for absence gets it rather than falling back to the default heart.
        assert_eq!(
            TrackRow::new("t", "Хмурый")
                .trailing(TrailingControl::Absent)
                .trailing,
            TrailingControl::Absent
        );
    }

    /// `liked(..)` must stay a view of the same field the trailing control
    /// lives in, or a row could carry a like flag the control never reads.
    #[test]
    fn liked_is_a_thin_setter_over_the_like_control() {
        assert_eq!(
            TrackRow::new("t", "Хмурый").liked(true).trailing,
            TrailingControl::Like { liked: true }
        );
        assert_eq!(
            TrackRow::new("t", "Хмурый")
                .trailing(TrailingControl::Remove)
                .liked(false)
                .trailing,
            TrailingControl::Like { liked: false },
            "liked(..) must replace the control, not sit beside it"
        );
    }

    /// A cover is a child of the row's fixed box, never something that sizes it:
    /// the row's height is declared in advance to a windowed list, so artwork
    /// arriving must not move it.
    #[test]
    fn a_cover_does_not_change_the_declared_row_height() {
        let covered = TrackRow::new("t", "Хмурый").cover(Some("https://example.test/100x100"));

        assert_eq!(
            covered.cover.as_ref().map(SharedString::as_ref),
            Some("https://example.test/100x100"),
            "the builder did not store the cover it was given"
        );
        assert_eq!(ROW_HEIGHT, px(54.), "the declared row height moved");
        assert_eq!(
            ROW_HEIGHT,
            COVER + theme::SPACE_XS + theme::SPACE_XS,
            "a row carrying a cover no longer matches the designed geometry"
        );
    }

    /// An address made only of blanks addresses nothing, so it must never reach
    /// the image element — the same filtering `Avatar::src` applies.
    #[test]
    fn a_blank_cover_is_no_cover() {
        assert!(TrackRow::new("t", "Хмурый").cover(Some("")).cover.is_none());
        assert!(
            TrackRow::new("t", "Хмурый")
                .cover(Some("   "))
                .cover
                .is_none()
        );
        assert!(
            TrackRow::new("t", "Хмурый")
                .cover(None::<&str>)
                .cover
                .is_none()
        );
    }
}
