use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div,
    img, px,
};
use gpui_component::v_flex;

use crate::{TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The card's own width in the design's component (§4.2); the Home row passes
/// 140.
const DEFAULT_WIDTH: Pixels = px(158.);

/// The gap between the title and the subtitle. Not on the design's spacing
/// scale (`SPACE_XS` is 7), so it is this widget's own value — named here
/// because [`ShelfCard::height`] and the text column below must not disagree
/// about it.
const SUBTITLE_GAP: Pixels = px(2.);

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
    /// (`ymapi::cover_url`). `None`, empty and whitespace-only all mean "draw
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
    /// The cover square is the card's own width; under it sit [`theme::SPACE_S`],
    /// the title's line box at [`theme::TEXT_BODY_STRONG`], and — when there is a
    /// subtitle — the 2 px inter-line gap and the subtitle's line box at
    /// [`theme::TEXT_SMALL`]. Every term is a value this widget already uses, so
    /// a change to `SPACE_S` or to either type scale fails the test that ties
    /// this to that geometry rather than silently corrupting the scroll extent
    /// of a windowed grid that declared it.
    ///
    /// Only true for a card built with [`Self::single_line`]: a wrapped title
    /// adds a line box this arithmetic does not know about.
    #[must_use]
    pub fn height(width: Pixels, has_subtitle: bool) -> Pixels {
        let mut height = width + theme::SPACE_S + theme::TEXT_BODY_STRONG.leading();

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

    /// Whether this card does anything when clicked. A card with no activation
    /// draws no pointer cursor and no hover fill.
    #[must_use]
    pub fn is_activatable(&self) -> bool {
        self.on_activate.is_some()
    }
}

/// Between the cover square and the caption block.
const CAPTION_GAP: Pixels = theme::SPACE_S;

impl RenderOnce for ShelfCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let has_activation = self.on_activate.is_some();
        let single_line = self.single_line;

        v_flex()
            .id(self.id)
            .flex_none()
            .w(self.width)
            .gap(CAPTION_GAP)
            // Only a card that actually does something claims to be a button.
            // The player bar's like indicator takes the same line: no handler
            // means no cursor and no hover, so it does not present itself as a
            // control that silently does nothing.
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
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    /// square, `SPACE_S`, the title's line box, and — with a subtitle — the
    /// inter-line gap and the subtitle's line box. Written out rather than
    /// compared against a total, so a change to a token or a type scale fails
    /// here instead of silently corrupting a windowed grid's scroll extent.
    #[test]
    fn the_declared_height_is_the_geometry_the_card_lays_out() {
        let width = px(128.);

        assert_eq!(
            ShelfCard::height(width, false),
            width + theme::SPACE_S + theme::TEXT_BODY_STRONG.leading()
        );
        assert_eq!(
            ShelfCard::height(width, true),
            width
                + theme::SPACE_S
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

        // The gap the text column actually lays out.
        assert_eq!(SUBTITLE_GAP, px(2.), "the inter-line gap moved");
    }

    #[test]
    fn an_absent_subtitle_draws_no_second_line() {
        let card = ShelfCard::new("c", "Плейлист дня").subtitle(None::<&str>);

        assert!(card.subtitle.is_none());
    }

    /// The subtitled height, in the numbers the design draws rather than in the
    /// tokens it is built from. A windowed grid of mixed cards declares *this*
    /// one for every row — `height(width, true)` — so a row of uncaptioned cards
    /// and a row of captioned ones are one height and the grid's declared
    /// geometry agrees with what it paints.
    #[test]
    fn the_declared_height_is_the_square_and_both_caption_lines() {
        assert_eq!(
            ShelfCard::height(px(128.), true),
            px(128.) + px(10.) + px(13. * 1.35) + px(2.) + px(12. * 1.35)
        );
        assert_eq!(
            CAPTION_GAP,
            theme::SPACE_S,
            "the caption gap left `SPACE_S`"
        );
    }
}
