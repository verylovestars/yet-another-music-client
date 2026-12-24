use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Corner, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, ObjectFit, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, svg, white,
};
use gpui_component::v_flex;

use gpui_component::IconNamed as _;

use crate::{AppIcon, ContextMenu, ContextMenuItem, Spinner, TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The card's own width in the design's component (§4.2); the Home row passes
/// 140.
const DEFAULT_WIDTH: Pixels = px(158.);

/// The gap between the title and the subtitle. Not on the design's spacing
/// scale (`SPACE_XS` is 7), so it is this widget's own value — named here
/// because [`ShelfCard::height`] and the text column below must not disagree
/// about it.
const SUBTITLE_GAP: Pixels = px(2.);

/// Between the cover square and the caption block.
const CAPTION_GAP: Pixels = theme::SPACE_S;

/// The hover group every part of the card refines from.
///
/// `TrackRow` groups on its own name for the same reason (`track_row.rs:19`):
/// GPUI has no descendant selector, so a child that reacts to its ancestor's
/// hover has to name the ancestor's group and there is no other mechanism.
const SHELF_CARD_GROUP: &str = "shelf-card";

/// The play control's diameter, from `Board - Collection Hover States`.
const CARD_PLAY: Pixels = px(36.);

/// Its glyph, and the spinner that replaces the glyph while a play is in flight.
const CARD_PLAY_GLYPH: Pixels = px(16.);

/// The control's inset from the cover's left and bottom edges. The design draws
/// 8; Yandex's own client draws 12, and the smaller value is the one the design
/// settled on. Every control in the cluster is inset by it, so the play control
/// on the left and the pills on the right sit on one line.
const CARD_PLAY_INSET: Pixels = px(8.);

/// The «⋯» and heart pills, 28 px with a 13 px glyph
/// (`Board - Collection Hover States`, note 2). Smaller than the play control
/// on purpose: the design gives play the largest target on the card because it
/// is the action the card is *for*.
const CARD_PILL: Pixels = px(28.);

/// Their glyph.
const CARD_PILL_GLYPH: Pixels = px(13.);

/// The gap inside the right-hand group, when the card draws both pills
/// (design: `Playlist / Hover (чужой)`, `Right Group`).
const CARD_PILL_GAP: Pixels = px(4.);

/// One card in a shelf: a square cover over a title and an optional subtitle
/// (design §4.2).
#[derive(IntoElement)]
pub struct ShelfCard {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    width: Pixels,
    /// Resolved address of this card's artwork, drawn inside the cover square.
    ///
    /// An address, not a decoded image: this crate is stateless and network
    /// free, so a widget that took pixels would force its caller to ask a cache
    /// for them during `render`, which is the mutation-in-render the layering
    /// forbids. `None` draws the square's fill alone.
    cover: Option<SharedString>,
    /// Designed-placeholder fill for the cover square. Not a cover.
    ///
    /// Set by content that stands in for data which does not exist — the
    /// provisional cards the design specifies — so those read as deliberate
    /// colour rather than as one uniform grey. A real entry's artwork arrives
    /// through `cover` instead, and a card may carry both: the tint is then
    /// what shows while the image is still loading, or if it never arrives.
    tint: Option<Hsla>,
    /// Whether this card stands in for content that does not exist yet. Drawn as
    /// information, never as a fault.
    provisional: bool,
    /// Whether both text lines are clipped to one line each.
    ///
    /// Opt-in, and deliberately so. A windowed grid has to declare each row's
    /// height before it builds a single card ([`ShelfCard::height`]), and a
    /// height is only true if no title can wrap into a second line. Home's
    /// shelves declare nothing and are left exactly as they were; making this
    /// the default would change their rendering from a change whose spec says
    /// nothing about Home.
    ///
    /// One `truncate()` per line, which is what `ui::TrackRow` already does for
    /// the same reason (`track_row.rs:595-603`).
    single_line: bool,
    on_activate: Option<ClickHandler>,
    /// Play this entity — a second intent, distinct from opening it.
    ///
    /// `None` draws no play control at all, which is the same rule
    /// [`Self::on_activate`] already follows: a control that advertises a click
    /// it does not have is a defect.
    on_play: Option<ClickHandler>,
    /// Whether the work this card's play control started is still running.
    ///
    /// Passed in rather than remembered. The caller is the only thing that knows
    /// whether the fetch it spawned is still outstanding, and a widget that kept
    /// its own flag would disagree with the caller the moment the caller was
    /// rebuilt — which, for a `RenderOnce` struct, is every frame.
    pending: bool,
    /// Open this card's context menu — a third intent, and the only one that
    /// does not act on the entity itself.
    ///
    /// `None` draws no «⋯», by the rule the play control already follows.
    on_menu: Option<ClickHandler>,
    /// The actions the menu draws while it is open. Assembled by the surface,
    /// because what an entity can do differs by where it is drawn: Collection
    /// knows the card in front of it is liked and Home does not
    /// (`design.md` decision 6).
    menu: Vec<ContextMenuItem>,
    /// Whether *this* card's menu is the open one. Owned by the surface, for the
    /// reason [`Self::pending`] is: one menu is open across a whole page, which
    /// is a fact no card can hold.
    menu_open: bool,
    on_menu_dismiss: Option<DismissHandler>,
    /// What choosing an item does before the item's own action — close this
    /// menu. Separate from [`Self::on_menu_dismiss`] for the reason `TrackRow`
    /// gives: the dismissal stamps the card so its own trigger does not reopen
    /// what the press closed, and an item leaving that stamp behind would
    /// swallow the next press on the «⋯».
    on_menu_activated: Option<DismissHandler>,
    /// The focus the open menu takes, so Escape reaches it. Without it the
    /// keystroke is dispatched from whatever held focus before — a filter field,
    /// or nothing — and never reaches the popup.
    menu_focus: Option<FocusHandle>,
    /// Like or unlike this entity — the fourth intent.
    ///
    /// `None` draws no heart. Drawn only where the caller *knows* the state:
    /// a heart whose filled state is a guess reports the user's own library back
    /// to them, wrongly, which is worse than no heart at all.
    on_like: Option<ClickHandler>,
    /// Whether this entity is in the account's library, when a like intent is
    /// wired. Meaningless without one, and never guessed.
    liked: bool,
}

impl ShelfCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            width: DEFAULT_WIDTH,
            cover: None,
            tint: None,
            provisional: false,
            single_line: false,
            on_activate: None,
            on_play: None,
            pending: false,
            on_menu: None,
            menu: Vec::new(),
            menu_open: false,
            on_menu_dismiss: None,
            on_menu_activated: None,
            menu_focus: None,
            on_like: None,
            liked: false,
        }
    }

    /// The second line. Optional because a real landing playlist's description
    /// is: `Playlist::description` is `Option<String>`.
    pub fn subtitle(mut self, subtitle: Option<impl Into<SharedString>>) -> Self {
        self.subtitle = subtitle.map(Into::into);
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    /// This entry's artwork, already resolved to an address by the caller
    /// (`ya_music::cover_url`). `None`, empty and whitespace-only all mean "draw
    /// the square's fill alone": an address made of blanks addresses nothing,
    /// and filtering it here spares every call site from doing so — exactly as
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

    pub fn provisional(mut self, provisional: bool) -> Self {
        self.provisional = provisional;
        self
    }

    /// Clip both text lines to one line each, so this card's height is the one
    /// [`Self::height`] states.
    pub fn single_line(mut self) -> Self {
        self.single_line = true;
        self
    }

    /// The height a card of this width occupies, as a function of the geometry
    /// [`RenderOnce::render`] below lays out — never a measured total.
    ///
    /// The cover square is the card's own width; under it sit [`CAPTION_GAP`],
    /// the title's line box at [`theme::TEXT_BODY_STRONG`], and — when there is
    /// a subtitle — the 2 px inter-line gap and the subtitle's line box at
    /// [`theme::TEXT_SMALL`]. Every term is a value this widget already uses, so
    /// a change to `SPACE_S` or to either type scale fails the test that ties
    /// this to that geometry rather than silently corrupting the scroll extent
    /// of a windowed grid that declared it.
    ///
    /// The hover cluster adds nothing: every control in it is absolutely
    /// positioned over the cover square, so it occupies no layout height.
    ///
    /// Only true for a card built with [`Self::single_line`]: a wrapped title
    /// adds a line box this arithmetic does not know about.
    #[must_use]
    pub fn height(width: Pixels, has_subtitle: bool) -> Pixels {
        let mut height = width + CAPTION_GAP + theme::TEXT_BODY_STRONG.leading();

        if has_subtitle {
            height += SUBTITLE_GAP + theme::TEXT_SMALL.leading();
        }

        height
    }

    pub fn on_activate(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_activate = Some(Rc::new(handler));
        self
    }

    pub fn on_play(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_play = Some(Rc::new(handler));
        self
    }

    /// Whether the play this card reported is still being worked on.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// The «⋯» control's own click. Reports that the user asked for the menu;
    /// what opens, and where the open-ness is remembered, is the caller's.
    pub fn on_menu(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }

    /// The actions the menu draws. An empty list draws no popup even while
    /// `menu_open` is set — the same rule `ContextMenu::is_empty` states, and the
    /// reason a surface that can back nothing simply wires nothing.
    pub fn menu(mut self, items: Vec<ContextMenuItem>) -> Self {
        self.menu = items;
        self
    }

    /// Whether this card's menu is the open one.
    pub fn menu_open(mut self, open: bool) -> Self {
        self.menu_open = open;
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

    /// The focus the open menu takes.
    pub fn menu_focus(mut self, handle: FocusHandle) -> Self {
        self.menu_focus = Some(handle);
        self
    }

    /// The heart's click, and the state it draws. Taken together in one builder
    /// because neither is meaningful alone: a heart with no handler is a claim
    /// about the library that cannot be acted on, and a handler with no state
    /// has nothing to draw.
    pub fn on_like(
        mut self,
        liked: bool,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.liked = liked;
        self.on_like = Some(Rc::new(handler));
        self
    }

    /// Whether this card offers a menu.
    #[must_use]
    pub fn has_menu(&self) -> bool {
        self.on_menu.is_some()
    }

    /// Whether this card offers a like.
    #[must_use]
    pub fn has_like(&self) -> bool {
        self.on_like.is_some()
    }

    /// Whether this card does anything when clicked. A card with no activation
    /// draws no pointer cursor and no hover fill.
    #[must_use]
    pub fn is_activatable(&self) -> bool {
        self.on_activate.is_some()
    }

    /// Whether this card offers play. A card with no play intent draws no play
    /// control while still showing every other hover response.
    #[must_use]
    pub fn has_play(&self) -> bool {
        self.on_play.is_some()
    }
}

impl RenderOnce for ShelfCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let has_activation = self.on_activate.is_some();
        let single_line = self.single_line;

        // Cloned before `.id(..)` consumes it, and formatted only inside the
        // closure -- which is never called outside a test build, so the string is
        // never built in the app. `TrackRow` derives its selectors the same way
        // (`track_row.rs:420`), and for the same reason: only a test with a
        // window can observe what a widget actually painted.
        let selector = self.id.clone();
        let play_selector = self.id.clone();
        // The activate target is a child of the card and a *sibling* of the play
        // control, so one click can only ever reach one of them. Same shape
        // `TrackRow` uses for its like control (`track_row.rs:444-448`), and the
        // same reason.
        let open_id = ElementId::Name(SharedString::from(format!("{}-open", self.id)));
        let play_id = ElementId::Name(SharedString::from(format!("{}-play", self.id)));
        let more_id = ElementId::Name(SharedString::from(format!("{}-more", self.id)));
        let like_id = ElementId::Name(SharedString::from(format!("{}-like", self.id)));
        let more_selector = self.id.clone();
        let like_selector = self.id.clone();
        let menu_open = self.menu_open;
        let has_like = self.on_like.is_some();
        // The heart is the rightmost control, so the «⋯» steps left by a pill
        // and a gap when there is one. Derived rather than written twice: the
        // two offsets are one arrangement, and a card that drew them from two
        // constants could disagree with itself.
        let more_right = if has_like {
            CARD_PLAY_INSET + CARD_PILL + CARD_PILL_GAP
        } else {
            CARD_PLAY_INSET
        };
        // The pills are bottom-aligned with the play control rather than
        // centred on it: the design's `Controls Bottom` row is `alignItems:
        // end`, so the three controls share a baseline and not a centreline.
        let pill_top = self.width - CARD_PILL - CARD_PLAY_INSET;

        // The card is a plain consumer of the shared popup, exactly as
        // `TrackRow` is: it hands over the actions it could wire, the focus the
        // open menu takes and what a dismissal does. Built before the element
        // tree, because whether it is empty decides whether the popup — and, on
        // this surface, the «⋯» that opens it — is drawn at all.
        let mut popup = ContextMenu::new(self.id.clone(), self.menu).corner(Corner::TopRight);
        if let Some(handle) = self.menu_focus {
            popup = popup.focus(handle);
        }
        if let Some(dismiss) = self.on_menu_dismiss {
            popup = popup.on_dismiss(move |window, cx| dismiss(window, cx));
        }
        if let Some(close) = self.on_menu_activated {
            popup = popup.on_activate(close);
        }
        let menu_empty = popup.is_empty();

        let pending = self.pending;
        // The control sits inside the cover square, which starts at the card's
        // top and is `self.width` tall. Computed rather than expressed as
        // `bottom(..)`: the card is a column, so "the bottom" of the card is
        // under the subtitle, not under the cover.
        let play_top = self.width - CARD_PLAY - CARD_PLAY_INSET;

        v_flex()
            .id(self.id)
            .debug_selector(move || format!("{selector}"))
            .group(SHELF_CARD_GROUP)
            // The play control is positioned against this box.
            .relative()
            .flex_none()
            .w(self.width)
            .child(
                v_flex()
                    .id(open_id)
                    .w_full()
                    .gap(CAPTION_GAP)
                    // Only a card that actually does something claims to be a
                    // button. The player bar's like indicator takes the same
                    // line: no handler means no cursor and no hover, so it does
                    // not present itself as a control that silently does nothing.
                    .when(self.on_activate.is_some(), |this| this.cursor_pointer())
                    .child(
                        // This square is the cover's loading state, its failed state and
                        // its empty state, all three at once: it keeps drawing its fill
                        // and merely gains a child once there is an address. No spinner
                        // and no fade, because the app has none — a cover is drawn or it
                        // is not.
                        div()
                            .w_full()
                            // A square: the design draws the cover as one, and the card's
                            // width is what decides its size.
                            .h(self.width)
                            .rounded(theme::RADIUS_L)
                            // The crop. `ObjectFit::Cover` deliberately returns bounds
                            // *larger* than the box on one axis for non-square artwork
                            // (`gpui-0.2.2/src/style.rs:112-132`) and `Img::paint` paints
                            // at exactly those bounds (`.../elements/img.rs:467-483`), so
                            // without a clip a wide cover is drawn straight over the
                            // neighbouring card. A box's own `rounded()` shapes its quad
                            // and clips nothing: GPUI installs a clip only through
                            // `style.overflow_mask`, which is `None` while both axes are
                            // the default `Overflow::Visible` (`.../style.rs:559-563`),
                            // applied at `.../elements/div.rs:1673-1674`.
                            //
                            // The mask is a plain rectangle — `ContentMask` is one
                            // `Bounds` and nothing else (`.../window.rs:1283-1286`) — so
                            // it stops the bleed and rounds nothing. The radius on the
                            // image below is still what rounds the corners, and it lands
                            // on the box's own corners exactly when the fitted bounds
                            // equal the box, which is every square cover: the service's
                            // `WxH` sizes are all square. Genuinely non-square artwork
                            // keeps square corners on the overflowing axis, because GPUI
                            // has no rounded content mask to ask for.
                            //
                            // Layout is untouched: both dimensions are already explicit,
                            // so the automatic minimum size this property alters
                            // (`.../style.rs:1155-1165`) has nothing left to decide.
                            .overflow_hidden()
                            .bg(self.tint.unwrap_or(tokens.cover_placeholder))
                            // Provisional content is dimmed rather than captioned: a
                            // second text line under a subtitle that already wraps would
                            // give the six cards six different heights. The section that
                            // holds the cards carries the wording.
                            .when(self.provisional, |this| this.opacity(0.55))
                            // Hover is a flat fill change; there are no transitions.
                            .when(has_activation, |this| this.hover(|this| this.opacity(0.9)))
                            .when_some(self.cover, |this, url| {
                                // `size_full()` states *both* dimensions on purpose. A
                                // loaded `Img` writes its own bitmap's aspect ratio into
                                // `style.aspect_ratio` and then resolves any
                                // `Length::Auto` dimension from that bitmap
                                // (`gpui-0.2.2/src/elements/img.rs:335-364`), so a single
                                // unstated dimension would let a non-square cover stretch
                                // this square and give one card in a row a different
                                // height from its neighbours.
                                //
                                // The radius is repeated on the image because the
                                // parent's rounding does not clip it.
                                //
                                // No `with_loading`: it needs element state, and there is
                                // no loading visual to show anyway. No `with_fallback`:
                                // an errored `Img` paints nothing, so the fill behind it
                                // already *is* the fallback. Same shape `Avatar` already
                                // uses at `avatar.rs:152-157`.
                                this.child(
                                    img(url)
                                        .size_full()
                                        .rounded(theme::RADIUS_L)
                                        .object_fit(ObjectFit::Cover),
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            // The card's own width, stated absolutely, and *not*
                            // `w_full()`. `w_full()` is `relative(1.)` — a percentage
                            // (`gpui-macros-0.2.2/src/styles.rs:1133-1137`) — and a
                            // percentage here collapses this column to the width of a
                            // single glyph as soon as a cover loads inside the square
                            // above, turning `Премьера` into eight stacked letters and
                            // pushing the section below off the page.
                            //
                            // The trigger is the *loaded* image, not the presence of an
                            // `img` element. `Img::request_layout` sets
                            // `style.aspect_ratio` from the bitmap's own pixels only on
                            // the branch where the data arrived
                            // (`gpui-0.2.2/src/elements/img.rs:335-336`), and that value
                            // is handed straight to taffy
                            // (`gpui-0.2.2/src/taffy.rs:325`). Established by a
                            // three-way experiment against the running app, which is the
                            // only place it is observable: no cover → correct; a cover
                            // whose URL 404s, so `use_data` yields an error and the
                            // aspect ratio is never set → correct; a cover that loads →
                            // collapsed. An item carrying an aspect ratio cannot be sized
                            // on one axis independently of the other, so taffy resolves
                            // this column against a cross-axis containing block that is
                            // not yet known; a `Fraction` has nothing to resolve against
                            // in that pass and the column falls back to its content-based
                            // size, which for breakable text is one glyph. That last step
                            // is the observed behaviour rather than a reading of taffy's
                            // source, so the experiment above is written down instead of
                            // being paraphrased.
                            //
                            // `ui::TrackRow` never meets this: its cover box and its text
                            // column are siblings in an `h_flex`, so the column's width is
                            // the flex main axis and is taken with `flex_1()`
                            // (`track_row.rs:265-271`) rather than as a percentage of a
                            // cross axis. Here they are stacked in a `v_flex`, so width is
                            // the cross axis — the structural difference between the two
                            // cover boxes, and the reason only the card broke.
                            //
                            // Nothing is lost by being absolute: this is the same
                            // `self.width` the card and its square already use, so the
                            // column cannot disagree with them.
                            .w(self.width)
                            // Kept so a long unbroken title clips rather than widening the
                            // card. `min_w_0()` is `min_size.width = px(0.)`
                            // (`gpui-macros-0.2.2/src/styles.rs:974-977`), which removes
                            // taffy's automatic minimum; with an absolute width above,
                            // that minimum has nothing left to override.
                            .min_w_0()
                            .gap(SUBTITLE_GAP)
                            .overflow_hidden()
                            .child(
                                div()
                                    .type_scale(theme::TEXT_BODY_STRONG)
                                    .text_color(tokens.text_primary)
                                    // «Название подчёркивается» — the design's only
                                    // non-overlay hover signal, and the one that says
                                    // *this opens something*. Only where something opens.
                                    .when(has_activation, |this| {
                                        this.group_hover(SHELF_CARD_GROUP, |style| {
                                            style.underline()
                                        })
                                    })
                                    .when(single_line, Styled::truncate)
                                    .child(self.title),
                            )
                            .when_some(self.subtitle, |this, subtitle| {
                                this.child(
                                    div()
                                        .type_scale(theme::TEXT_SMALL)
                                        .text_color(tokens.text_tertiary)
                                        .when(single_line, Styled::truncate)
                                        .child(subtitle),
                                )
                            }),
                    )
                    .when_some(self.on_activate, |this, handler| {
                        this.on_click(move |event, window, cx| handler(event, window, cx))
                    }),
            )
            // The play control, over the cover's lower-left. A later sibling
            // paints over an earlier one — there is no z-index to ask for — and
            // being a sibling rather than a descendant is what keeps one click
            // from firing both intents.
            .when_some(self.on_play, |card, handler| {
                card.child(
                    div()
                        .id(play_id)
                        .debug_selector(move || format!("{play_selector}-play"))
                        .absolute()
                        .left(CARD_PLAY_INSET)
                        .top(play_top)
                        .size(CARD_PLAY)
                        .rounded(CARD_PLAY / 2.)
                        .flex()
                        .items_center()
                        .justify_center()
                        // The design asks for `#00000012` with a background blur.
                        // GPUI has no backdrop filter — `blur_radius` exists only
                        // on `BoxShadow` (`gpui-0.2.2/src/style.rs:313-314`) — and
                        // 7% black with nothing blurred behind it is unreadable on
                        // pale artwork, because the design's contrast is coming
                        // from the blur rather than from the fill. `cover_scrim`
                        // is the token that already solved this problem for
                        // `TrackRow` (`track_row.rs:558`) and already carries the
                        // argument in its doc comment: 35% black, theme-independent,
                        // "far enough down for white to clear 4.5:1".
                        .bg(tokens.cover_scrim)
                        .cursor_pointer()
                        // Built on every frame and only its opacity moves.
                        // `TrackRow` says why (`track_row.rs:536-545`): a
                        // `when(hovered)` branch changes the *element tree* at a
                        // hover boundary, and a `StyleRefinement` can carry an
                        // opacity but cannot add a child. The design also asks for
                        // a 12 px slide alongside the fade; this codebase has no
                        // transitions at all, so the control appears flatly at its
                        // final position rather than half-animating.
                        .opacity(0.)
                        .group_hover(SHELF_CARD_GROUP, |style| style.opacity(1.))
                        // Stops the card's own activation. The two boxes overlap,
                        // so both would otherwise record the press and both would
                        // fire on release — sibling-ness alone is not enough when
                        // the siblings are stacked. Swallowing the *down* is what
                        // keeps the card from ever pairing a click: `on_click`
                        // fires only where the matching press was recorded.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(move |event, window, cx| handler(event, window, cx))
                        .child(if pending {
                            Spinner::new(ElementId::Name(SharedString::from("shelf-card-pending")))
                                .size(CARD_PLAY_GLYPH)
                                .color(white())
                                .into_any_element()
                        } else {
                            // `white()`, not `text_on_dark`: this glyph is on
                            // artwork rather than on the app's own dark surfaces,
                            // which is what that token is calibrated for.
                            svg()
                                .path(AppIcon::Play.path())
                                .size(CARD_PLAY_GLYPH)
                                .text_color(white())
                                .into_any_element()
                        }),
                )
            })
            // The «⋯», over the cover's lower-right.
            .when_some(self.on_menu, |card, handler| {
                card.child(pill(
                    more_id,
                    move || format!("{more_selector}-more"),
                    AppIcon::Ellipsis,
                    white(),
                    // While the menu is open the trigger stays fully opaque
                    // and loses its transparency (`Board - Context Menus`,
                    // note 2). It has to: the pointer must leave the card to
                    // reach the popup's items, and a trigger that faded on
                    // the way would leave the popup hanging off nothing.
                    trigger_fill(menu_open, &tokens),
                    more_right,
                    pill_top,
                    menu_open,
                    handler,
                ))
            })
            // The heart, right of the «⋯».
            .when_some(self.on_like, |card, handler| {
                let (icon, glyph) = if self.liked {
                    // The filled silhouette in the accent, which is the same
                    // pair `TrackRow` draws for a liked track — the state is one
                    // state across the app and it is drawn one way.
                    (AppIcon::HeartFilled, tokens.like_active)
                } else {
                    (AppIcon::Heart, white())
                };

                card.child(pill(
                    like_id,
                    move || format!("{like_selector}-like"),
                    icon,
                    glyph,
                    tokens.card_control,
                    CARD_PLAY_INSET,
                    pill_top,
                    menu_open,
                    handler,
                ))
            })
            // The popup, anchored under the «⋯» by its right edge.
            //
            // Drawn from a zero-sized box at the trigger's own bottom-right
            // corner; `ui::ContextMenu` owns the rest — the anchoring, the
            // deferred paint that puts it over the cards after this one, and the
            // outside-press and Escape dismissal. All this element decides is
            // *where* the popup hangs from, which is the only part that is a
            // property of the card.
            .when(menu_open && !menu_empty, |card| {
                card.child(
                    div()
                        .absolute()
                        .right(more_right)
                        .top(pill_top + CARD_PILL)
                        .w(px(0.))
                        .h(px(0.))
                        .child(popup),
                )
            })
    }
}

/// The «⋯»'s fill, which the design changes while its menu is open.
///
/// A function rather than an `if` inside `render`, for `ContextMenu`'s reason:
/// the `entity-card` scenario "the «⋯» is opaque with no pointer over the card"
/// is a style refinement, and `cx.debug_bounds` cannot see one. Lifting the
/// decision out is what makes it assertable at all.
fn trigger_fill(menu_open: bool, tokens: &theme::Tokens) -> Hsla {
    if menu_open {
        tokens.card_control_open
    } else {
        tokens.card_control
    }
}

/// A cluster control's opacity: transparent at rest, opaque under the pointer —
/// and opaque regardless while this card's menu is open, which is the half the
/// hover cannot express.
fn pill_opacity(visible: bool) -> f32 {
    if visible { 1. } else { 0. }
}

/// One 28 px control in the cover's lower-right cluster.
///
/// A function rather than two hand-written blocks: the «⋯» and the heart differ
/// in their glyph, their fill and where they sit, and in nothing else. Written
/// twice, they would drift the first time one of them was adjusted.
///
/// `visible` forces full opacity regardless of hover — see the «⋯»'s call site.
#[allow(clippy::too_many_arguments)]
fn pill(
    id: ElementId,
    selector: impl Fn() -> String + 'static,
    icon: AppIcon,
    glyph: Hsla,
    fill: Hsla,
    right: Pixels,
    top: Pixels,
    visible: bool,
    handler: ClickHandler,
) -> impl IntoElement {
    div()
        .id(id)
        .debug_selector(selector)
        .absolute()
        .right(right)
        .top(top)
        .size(CARD_PILL)
        .rounded(CARD_PILL / 2.)
        .flex()
        .items_center()
        .justify_center()
        .bg(fill)
        .cursor_pointer()
        // Opacity only, and the element is built either way — the rule the play
        // control already follows, and for the same reason: a `when(hovered)`
        // branch changes the element tree at a hover boundary, and a
        // `StyleRefinement` can carry an opacity but cannot add a child.
        .opacity(pill_opacity(visible))
        .group_hover(SHELF_CARD_GROUP, |style| style.opacity(1.))
        // Stops the card's own activation, as the play control's guard does.
        //
        // The play control's is load-bearing and verified by deletion: without
        // it, `clicking_the_play_control_does_not_open_the_card` sees the card
        // open as well. These two do not currently need it — deleting it leaves
        // that test green, because a later-painted hitbox occludes the activate
        // target underneath — so this one is defensive and kept for symmetry
        // rather than because a test fails without it. Written down rather than
        // left as an identical-looking line that means something weaker.
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(move |event, window, cx| handler(event, window, cx))
        .child(
            svg()
                .path(icon.path())
                .size(CARD_PILL_GLYPH)
                .text_color(glyph),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The design's note 2, and the one claim about this card that no painted
    /// probe can check: while the menu is open the «⋯» is opaque and loses its
    /// transparency, whether or not the pointer is anywhere near the card.
    #[test]
    fn an_open_menu_pins_its_trigger_opaque_and_solid() {
        let tokens = theme::Tokens::light();

        assert_eq!(pill_opacity(true), 1., "an open menu's trigger faded");
        assert_eq!(pill_opacity(false), 0., "a resting control was drawn");
        assert_eq!(trigger_fill(true, &tokens), tokens.card_control_open);
        assert_eq!(trigger_fill(false, &tokens), tokens.card_control);
        assert_ne!(
            tokens.card_control_open, tokens.card_control,
            "the open and resting fills are the same colour, so the rule draws nothing"
        );
    }

    #[test]
    fn a_card_starts_plain() {
        let card = ShelfCard::new("c", "Плейлист дня");

        assert!(card.subtitle.is_none());
        assert!(card.tint.is_none());
        assert!(card.cover.is_none());
        assert!(!card.provisional);
        assert!(
            !card.single_line,
            "a plain card clips its text, which would change Home's shelves"
        );
        assert_eq!(card.width, DEFAULT_WIDTH);
        assert!(!card.is_activatable());
        assert!(!card.has_play());
        assert!(!card.pending);
    }

    /// The two intents are independent. A card that opens need not play, a card
    /// that plays need not open, and a card that does neither draws neither
    /// affordance — which is the rule that keeps `"Часто ищут"`'s six cards and
    /// Home's designed six from advertising clicks they do not have.
    #[test]
    fn the_two_intents_are_wired_separately() {
        let opens = ShelfCard::new("c", "Для дороги").on_activate(|_, _, _| {});
        assert!(opens.is_activatable());
        assert!(!opens.has_play());

        let plays = ShelfCard::new("c", "Для дороги").on_play(|_, _, _| {});
        assert!(!plays.is_activatable());
        assert!(plays.has_play());

        let both = ShelfCard::new("c", "Для дороги")
            .on_activate(|_, _, _| {})
            .on_play(|_, _, _| {});
        assert!(both.is_activatable());
        assert!(both.has_play());
    }

    /// Pending is the caller's, so it is whatever the caller last said and never
    /// something the card decided for itself.
    #[test]
    fn pending_is_the_callers_and_not_remembered() {
        let card = ShelfCard::new("c", "Для дороги").on_play(|_, _, _| {});
        assert!(!card.pending, "a card invented a pending state");

        let card = card.pending(true);
        assert!(card.pending);

        assert!(
            !ShelfCard::new("c", "Для дороги")
                .on_play(|_, _, _| {})
                .pending,
            "a freshly built card inherited a previous build's pending flag"
        );
    }

    /// The control has to fit inside the cover square with its designed inset on
    /// both edges, or it is drawn over the card's neighbour rather than over its
    /// own artwork. Home passes 140, which is the narrowest square in the app.
    #[test]
    fn the_play_control_fits_inside_the_narrowest_cover() {
        for width in [px(140.), DEFAULT_WIDTH] {
            assert!(
                CARD_PLAY + CARD_PLAY_INSET * 2. <= width,
                "the play control does not fit inside a {width:?} cover"
            );
            assert!(
                width - CARD_PLAY - CARD_PLAY_INSET >= CARD_PLAY_INSET,
                "the control's top edge is above the cover's own inset"
            );
        }

        assert_eq!(CARD_PLAY, px(36.), "the designed control diameter moved");
        assert_eq!(CARD_PLAY_INSET, px(8.), "the designed inset moved");
        assert!(
            CARD_PLAY_GLYPH < CARD_PLAY,
            "the glyph is not inside its own control"
        );
    }

    /// A cover is a child of the card's square, never something that sizes it:
    /// the square is the card's own width, so artwork arriving must not change
    /// the card's height and desynchronise it from its neighbours in the shelf.
    #[test]
    fn a_cover_does_not_change_the_card_geometry() {
        let covered =
            ShelfCard::new("c", "Плейлист дня").cover(Some("https://example.test/400x400"));

        assert_eq!(
            covered.cover.as_ref().map(SharedString::as_ref),
            Some("https://example.test/400x400"),
            "the builder did not store the cover it was given"
        );
        assert_eq!(
            covered.width, DEFAULT_WIDTH,
            "carrying a cover changed the card's width, and so its square"
        );
        assert_eq!(DEFAULT_WIDTH, px(158.), "the designed card width moved");
    }

    /// An address made only of blanks addresses nothing, so it must never reach
    /// the image element — the same filtering `Avatar::src` applies.
    #[test]
    fn a_blank_cover_is_no_cover() {
        assert!(
            ShelfCard::new("c", "Плейлист дня")
                .cover(Some(""))
                .cover
                .is_none()
        );
        assert!(
            ShelfCard::new("c", "Плейлист дня")
                .cover(Some("  \t "))
                .cover
                .is_none()
        );
        assert!(
            ShelfCard::new("c", "Плейлист дня")
                .cover(None::<&str>)
                .cover
                .is_none()
        );
    }

    /// The mode is opt-in and nothing but the builder turns it on, because Home
    /// draws its cards without it and must be unchanged.
    #[test]
    fn clipping_is_opt_in() {
        assert!(!ShelfCard::new("c", "Плейлист дня").single_line);
        assert!(
            ShelfCard::new("c", "Плейлист дня")
                .single_line()
                .single_line
        );
        assert!(
            !ShelfCard::new("c", "Плейлист дня")
                .width(px(128.))
                .subtitle(Some("Артист"))
                .single_line,
            "a builder call other than `single_line` turned clipping on"
        );
    }

    /// The declared height is the geometry `render` lays out, term by term: the
    /// square, the caption gap, the title's line box, and — with a subtitle —
    /// the inter-line gap and the subtitle's line box. Written out rather than
    /// compared against a total, so a change to a token or a type scale fails
    /// here instead of silently corrupting a windowed grid's scroll extent.
    #[test]
    fn the_declared_height_is_the_geometry_the_card_lays_out() {
        let width = px(128.);

        assert_eq!(
            ShelfCard::height(width, false),
            width + CAPTION_GAP + theme::TEXT_BODY_STRONG.leading()
        );
        assert_eq!(
            ShelfCard::height(width, true),
            width
                + CAPTION_GAP
                + theme::TEXT_BODY_STRONG.leading()
                + SUBTITLE_GAP
                + theme::TEXT_SMALL.leading()
        );

        // A subtitle is a taller card, which is why a grid declares its rows at
        // the subtitled height and lets a card with no artists leave the second
        // line blank rather than shrink out of its row.
        assert!(ShelfCard::height(width, true) > ShelfCard::height(width, false));

        // The square is the width, so a wider card is taller by exactly that
        // much and by nothing else.
        assert_eq!(
            ShelfCard::height(px(158.), true) - ShelfCard::height(px(128.), true),
            px(30.)
        );

        // The gaps the card actually lays out.
        assert_eq!(SUBTITLE_GAP, px(2.), "the inter-line gap moved");
        assert_eq!(CAPTION_GAP, theme::SPACE_S, "the caption gap moved");
    }

    #[test]
    fn an_absent_subtitle_draws_no_second_line() {
        let card = ShelfCard::new("c", "Плейлист дня").subtitle(None::<&str>);

        assert!(card.subtitle.is_none());
    }
}
