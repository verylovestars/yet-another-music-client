use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, RenderOnce,
    SharedString, Styled, StyledImage, Window, div, img, px,
};
use gpui_component::v_flex;

use crate::{TypeScaleExt as _, theme};

/// The card's own width, from `Artist Card` on `WkRkf`.
const DEFAULT_WIDTH: Pixels = px(142.);

/// The round cover's diameter, which is **not** the card's width: the design
/// centres an 88 px circle in a 142 px card, so the name has room to sit wider
/// than the portrait it names.
const DEFAULT_COVER: Pixels = px(88.);

/// One artist in a shelf or a grid: a round cover over a name.
///
/// Lives here rather than in the view that first draws it because two changes
/// draw it — the Collection Overview's `Любимые исполнители` row and the
/// `Артисты` tab's grid — and this package needs nothing from the feature crate
/// to draw one: it takes a *resolved* cover address, exactly as [`ShelfCard`]
/// does, so the widget stays stateless and network-free.
///
/// [`ShelfCard`]: crate::ShelfCard
#[derive(IntoElement)]
pub struct ArtistCard {
    id: ElementId,
    name: SharedString,
    width: Pixels,
    cover_size: Pixels,
    /// Resolved address of this artist's portrait. `None` draws the circle's
    /// fill alone — which is also its loading and its failed state.
    cover: Option<SharedString>,
}

impl ArtistCard {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            width: DEFAULT_WIDTH,
            cover_size: DEFAULT_COVER,
            cover: None,
        }
    }

    /// This artist's portrait, already resolved to an address by the caller
    /// (`ymapi::cover_url`). `None`, empty and whitespace-only all mean "draw
    /// the circle's fill alone": an address made of blanks addresses nothing,
    /// and filtering it here spares every call site from doing so — exactly the
    /// filtering `ShelfCard::cover` applies.
    pub fn cover(mut self, cover: Option<impl Into<SharedString>>) -> Self {
        self.cover = cover
            .map(Into::into)
            .filter(|cover| !cover.trim().is_empty());
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    /// The circle's diameter, for a grid that draws the same card larger.
    pub fn cover_size(mut self, cover_size: Pixels) -> Self {
        self.cover_size = cover_size;
        self
    }
}

// There is deliberately **no** `on_activate` builder, and so no `cursor_pointer`
// and no hover: there is no artist screen for a card to open. `ShelfCard`'s rule
// is the one being followed — "Only a card that actually does something claims
// to be a button" — and offering the handler before the destination exists would
// invite it to be wired to nothing. When `artist-screen` lands, adding the
// builder is a two-line change to this file.

impl RenderOnce for ArtistCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        v_flex()
            .id(self.id)
            .flex_none()
            .w(self.width)
            .gap(theme::SPACE_S)
            .items_center()
            .child(
                div()
                    .flex_none()
                    .w(self.cover_size)
                    .h(self.cover_size)
                    .rounded_full()
                    // The clip. A box's own `rounded()` shapes its quad and
                    // clips nothing: GPUI installs a clip only through
                    // `style.overflow_mask`, which is `None` while both axes are
                    // the default `Overflow::Visible` (`gpui-0.2.2/src/style.rs:559-563`).
                    // The mask is a plain rectangle (`.../window.rs:1283-1286`),
                    // so this stops a wide portrait bleeding over the
                    // neighbouring card and the radius on the image below is
                    // what actually rounds it. `ObjectFit::Cover` on a square box
                    // makes the fitted bounds equal the box for the service's
                    // square `WxH` artwork, so the circle closes; genuinely
                    // non-square artwork keeps square corners on the overflowing
                    // axis, because GPUI has no rounded content mask to ask for.
                    // Identical to `ShelfCard`'s accepted limit (`design.md`
                    // decision 8).
                    .overflow_hidden()
                    .bg(tokens.cover_placeholder)
                    .when_some(self.cover, |this, url| {
                        this.child(
                            img(url)
                                .size_full()
                                .rounded_full()
                                .object_fit(ObjectFit::Cover),
                        )
                    }),
            )
            .child(
                div()
                    // The card's own width, stated absolutely, and *not*
                    // `w_full()`. `w_full()` is `relative(1.)`, and a loaded
                    // `Img` writes its bitmap's aspect ratio into
                    // `style.aspect_ratio` (`gpui-0.2.2/src/elements/img.rs:335-336`),
                    // after which a percentage cross-axis width collapses this
                    // column to a single glyph — an artist name stacked one
                    // letter per line. `ShelfCard` records the three-way
                    // experiment that established this (`shelf_card.rs:220-260`);
                    // `design.md` decision 8 carries it here.
                    .w(self.width)
                    .min_w_0()
                    .overflow_hidden()
                    .text_center()
                    // 12/500: `TEXT_SMALL`'s size at `TEXT_BODY_STRONG`'s
                    // weight. The scale gains nothing for it (`design.md`
                    // decision 9).
                    .type_scale(theme::TEXT_SMALL)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(tokens.text_primary)
                    .child(self.name),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_starts_at_the_designed_width_with_no_cover() {
        let card = ArtistCard::new("a", "Три дня дождя");

        assert!(card.cover.is_none());
        assert_eq!(card.width, DEFAULT_WIDTH);
        assert_eq!(DEFAULT_WIDTH, px(142.), "the designed card width moved");
        assert_eq!(
            card.cover_size,
            px(88.),
            "the circle is 88 in a 142 card, not the card's own width"
        );
    }

    /// An address made only of blanks addresses nothing, so it must never reach
    /// the image element — the same filtering `ShelfCard::cover` applies.
    #[test]
    fn a_blank_cover_is_no_cover() {
        assert!(
            ArtistCard::new("a", "Три дня дождя")
                .cover(Some(""))
                .cover
                .is_none()
        );
        assert!(
            ArtistCard::new("a", "Три дня дождя")
                .cover(Some("  \t "))
                .cover
                .is_none()
        );
        assert!(
            ArtistCard::new("a", "Три дня дождя")
                .cover(None::<&str>)
                .cover
                .is_none()
        );
    }

    #[test]
    fn a_cover_does_not_change_the_card_geometry() {
        let covered =
            ArtistCard::new("a", "Три дня дождя").cover(Some("https://example.test/200x200"));

        assert_eq!(
            covered.cover.as_ref().map(SharedString::as_ref),
            Some("https://example.test/200x200")
        );
        assert_eq!(covered.width, DEFAULT_WIDTH);
    }

    /// The card is not a button, and the checkable form of that is the absence
    /// of a handler field: with no field there is no builder to call, and the
    /// render has no `cursor_pointer` to draw. If a handler is ever added, this
    /// test stops compiling, which is the point at which the decision is being
    /// revisited on purpose.
    #[test]
    fn the_card_carries_no_click_handler() {
        let card = ArtistCard::new("a", "Три дня дождя");
        let ArtistCard {
            id: _,
            name: _,
            width: _,
            cover_size: _,
            cover: _,
        } = card;
    }
}
