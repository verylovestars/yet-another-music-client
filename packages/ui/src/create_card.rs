use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, v_flex};

use crate::{AppIcon, ShelfCard, TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The `plus` glyph's size inside the square (design: Screen - Collection,
/// Section - Playlists).
const GLYPH: Pixels = px(26.);

/// The design's `Создать плейлист` card: a bordered square holding a `plus`
/// glyph, over two caption lines.
///
/// **Not a [`ShelfCard`] variant**, and deliberately. Its square is an
/// affordance rather than a cropped image, so it has a border and a fill instead
/// of artwork; its second line is a permanent instruction rather than an
/// optional subtitle; and it is always a button, where `ShelfCard`'s activation
/// is conditional on purpose. Giving `ShelfCard` an "actually I am a button"
/// mode would put a second layout inside a widget whose entire job is one.
///
/// It **does** declare the same total height as a `ShelfCard` of the same width
/// ([`ShelfCard::height`]), because the two share a windowed row and a row whose
/// height depends on its contents cannot be windowed at all.
#[derive(IntoElement)]
pub struct CreateCard {
    id: ElementId,
    title: SharedString,
    detail: Option<SharedString>,
    width: Pixels,
    on_activate: Option<ClickHandler>,
}

impl CreateCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: None,
            width: px(128.),
            on_activate: None,
        }
    }

    /// The second caption line — the instruction under the title.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    pub fn on_activate(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_activate = Some(Rc::new(handler));
        self
    }

    /// The height this card declares, which is a `ShelfCard`'s of the same
    /// width and not a number of its own.
    ///
    /// A method rather than an inline call in `render`, so the agreement between
    /// the two card kinds is checkable without a window.
    fn card_height(&self) -> Pixels {
        ShelfCard::height(self.width, true)
    }
}

impl RenderOnce for CreateCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let height = self.card_height();

        v_flex()
            .id(self.id)
            .flex_none()
            .w(self.width)
            // Stated rather than left to the content, so this cell is exactly as
            // tall as the playlist cards it shares a windowed row with — whether
            // or not a caption line wraps.
            .h(height)
            .gap(theme::SPACE_S)
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .h(self.width)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::RADIUS_L)
                    .bg(tokens.bg_sunken)
                    .border_1()
                    .border_color(tokens.border_hairline)
                    // A flat fill change, like every other hover in this package:
                    // there are no transitions.
                    .hover(|this| this.opacity(0.9))
                    .child(
                        svg()
                            .path(AppIcon::Plus.path())
                            .size(GLYPH)
                            // An `svg()` rasterises to an alpha mask tinted by
                            // the element's **own** computed text colour, which
                            // it does not inherit: without this line the glyph
                            // paints nothing at all.
                            .text_color(tokens.text_secondary),
                    ),
            )
            .child(
                v_flex()
                    // Absolute, never `w_full()`. `ShelfCard` records the whole
                    // reasoning: `w_full()` is a percentage of a cross axis, and
                    // a percentage there collapses the caption column to one
                    // glyph. There is no image in this card to trigger that, but
                    // the two cards sit side by side in one row and must not be
                    // built on different rules.
                    .w(self.width)
                    .min_w_0()
                    .gap(px(2.))
                    .overflow_hidden()
                    .child(
                        div()
                            .type_scale(theme::TEXT_BODY_STRONG)
                            .text_color(tokens.text_primary)
                            .child(self.title),
                    )
                    .children(self.detail.map(|detail| {
                        div()
                            .type_scale(theme::TEXT_SMALL)
                            .text_color(tokens.text_tertiary)
                            .child(detail)
                    })),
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
    fn a_create_card_starts_at_the_designed_width_with_no_detail_line() {
        let card = CreateCard::new("create", "Создать плейлист");

        assert_eq!(card.width, px(128.));
        assert!(card.detail.is_none());
        assert!(card.on_activate.is_none());
    }

    /// The whole reason this widget declares a height at all: it shares a
    /// windowed row with `ShelfCard`s, and the row is laid out at one height.
    #[test]
    fn a_create_card_is_exactly_as_tall_as_the_cards_beside_it() {
        for width in [px(128.), px(140.), px(158.)] {
            assert_eq!(
                CreateCard::new("create", "Создать")
                    .width(width)
                    .card_height(),
                ShelfCard::height(width, true),
                "the Create card declared a height a playlist card beside it does not"
            );
        }
    }
}
