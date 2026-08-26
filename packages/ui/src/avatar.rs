use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use gpui_component::Selectable;

use crate::theme;

/// Scale of the Plus ring relative to the portrait, from `.avatar.plus::after`.
const PLUS_RING_SCALE: f32 = 1.208;

const DEFAULT_AVATAR: &str = "images/default-avatar.webp";
const PLUS_RING: &str = "images/plus.svg";

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The account portrait.
///
/// Stateless by design: it takes what to draw and reports a click. It never
/// accepts a ViewModel — the session lives in `packages/desktop`, and this crate
/// holds widgets and design tokens only.
#[derive(IntoElement)]
pub struct Avatar {
    id: ElementId,
    src: Option<SharedString>,
    size: Pixels,
    is_plus: bool,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl Avatar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            src: None,
            size: theme::AVATAR_SIZE,
            is_plus: false,
            selected: false,
            on_click: None,
        }
    }

    /// Portrait to show. Falls back to the bundled placeholder when unset or
    /// empty, which is also the anonymous rendering.
    pub fn src(mut self, src: impl Into<SharedString>) -> Self {
        let src = src.into();
        self.src = (!src.is_empty()).then_some(src);
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Draws the Plus subscription ring around the portrait. Pass the account's
    /// real subscription state — an anonymous avatar has no ring.
    pub fn plus(mut self, is_plus: bool) -> Self {
        self.is_plus = is_plus;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

/// Lets the avatar be a popover trigger, which reports back whether the popover
/// it opens is currently showing.
impl Selectable for Avatar {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let src = self.src.unwrap_or_else(|| DEFAULT_AVATAR.into());
        let ring_size = self.size * PLUS_RING_SCALE;
        let ring_inset = px((f32::from(self.size) - f32::from(ring_size)) / 2.);

        div()
            .id(self.id)
            .relative()
            .flex_none()
            .size(self.size)
            .cursor_pointer()
            .rounded_full()
            // Consistent with the app's other interactive controls, and it keeps
            // the avatar visibly active while its menu is open.
            .opacity(if self.selected { 1. } else { 0.9 })
            .hover(|this| this.opacity(1.))
            .child(
                img(src)
                    .size_full()
                    .rounded_full()
                    .bg(tokens.cover_placeholder)
                    .object_fit(ObjectFit::Cover),
            )
            .when(self.is_plus, |this| {
                this.child(
                    div()
                        .absolute()
                        .top(ring_inset)
                        .left(ring_inset)
                        .size(ring_size)
                        .child(img(PLUS_RING).size_full().object_fit(ObjectFit::Contain)),
                )
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_source_falls_back_to_the_placeholder() {
        assert!(Avatar::new("avatar").src("").src.is_none());
        assert!(Avatar::new("avatar").src("images/me.webp").src.is_some());
    }

    #[test]
    fn the_plus_ring_is_off_unless_asked_for() {
        assert!(!Avatar::new("avatar").is_plus);
        assert!(Avatar::new("avatar").plus(true).is_plus);
        assert!(!Avatar::new("avatar").plus(false).is_plus);
    }

    #[test]
    fn selection_round_trips_for_the_popover_trigger() {
        assert!(!Avatar::new("avatar").is_selected());
        assert!(Avatar::new("avatar").selected(true).is_selected());
    }
}
