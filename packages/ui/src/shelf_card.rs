use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::v_flex;

use crate::{TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The card's own width in the design's component (§4.2); the Home row passes
/// 140.
const DEFAULT_WIDTH: Pixels = px(158.);

/// One card in a shelf: a square cover over a title and an optional subtitle
/// (design §4.2).
#[derive(IntoElement)]
pub struct ShelfCard {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    width: Pixels,
    /// Flat tint standing in for the cover art.
    tint: Option<Hsla>,
    /// Whether this card stands in for content that does not exist yet. Drawn as
    /// information, never as a fault.
    provisional: bool,
    on_activate: Option<ClickHandler>,
}

impl ShelfCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            width: DEFAULT_WIDTH,
            tint: None,
            provisional: false,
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

    pub fn tint(mut self, tint: impl Into<Hsla>) -> Self {
        self.tint = Some(tint.into());
        self
    }

    pub fn provisional(mut self, provisional: bool) -> Self {
        self.provisional = provisional;
        self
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

impl RenderOnce for ShelfCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let has_activation = self.on_activate.is_some();

        v_flex()
            .id(self.id)
            .flex_none()
            .w(self.width)
            .gap(theme::SPACE_S)
            // Only a card that actually does something claims to be a button.
            // The player bar's like indicator takes the same line: no handler
            // means no cursor and no hover, so it does not present itself as a
            // control that silently does nothing.
            .when(self.on_activate.is_some(), |this| this.cursor_pointer())
            .child(
                div()
                    .w_full()
                    // A square: the design draws the cover as one, and the card's
                    // width is what decides its size.
                    .h(self.width)
                    .rounded(theme::RADIUS_L)
                    .bg(self.tint.unwrap_or(tokens.cover_placeholder))
                    // Provisional content is dimmed rather than captioned: a
                    // second text line under a subtitle that already wraps would
                    // give the six cards six different heights. The section that
                    // holds the cards carries the wording.
                    .when(self.provisional, |this| this.opacity(0.55))
                    // Hover is a flat fill change; there are no transitions.
                    .when(has_activation, |this| this.hover(|this| this.opacity(0.9))),
            )
            .child(
                v_flex()
                    // The text column is the one that yields.
                    .w_full()
                    .min_w_0()
                    .gap(px(2.))
                    .overflow_hidden()
                    .child(
                        div()
                            .type_scale(theme::TEXT_BODY_STRONG)
                            .text_color(tokens.text_primary)
                            .child(self.title),
                    )
                    .when_some(self.subtitle, |this, subtitle| {
                        this.child(
                            div()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_tertiary)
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
        assert!(!card.provisional);
        assert_eq!(card.width, DEFAULT_WIDTH);
    }

    #[test]
    fn an_absent_subtitle_draws_no_second_line() {
        let card = ShelfCard::new("c", "Плейлист дня").subtitle(None::<&str>);

        assert!(card.subtitle.is_none());
    }
}
