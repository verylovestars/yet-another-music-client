use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, IntoElement, ObjectFit, ParentElement, Pixels, RenderOnce, SharedString, Styled,
    StyledImage, Window, div, img, px, rgb,
};

use crate::theme;

/// Scale of the Plus ring relative to the portrait, from `.avatar.plus::after`.
const PLUS_RING_SCALE: f32 = 1.208;

const DEFAULT_AVATAR: &str = "images/default-avatar.webp";
const PLUS_RING: &str = "images/plus.svg";

#[derive(IntoElement)]
pub struct Avatar {
    src: Option<SharedString>,
    size: Pixels,
    is_plus: bool,
}

impl Avatar {
    pub fn new() -> Self {
        Self {
            src: None,
            size: theme::AVATAR_SIZE,
            is_plus: false,
        }
    }

    /// Portrait to show. Falls back to the bundled placeholder when unset or empty.
    pub fn src(mut self, src: impl Into<SharedString>) -> Self {
        let src = src.into();
        self.src = (!src.is_empty()).then_some(src);
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Draws the Plus subscription ring around the portrait.
    pub fn plus(mut self, is_plus: bool) -> Self {
        self.is_plus = is_plus;
        self
    }
}

impl Default for Avatar {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let src = self.src.unwrap_or_else(|| DEFAULT_AVATAR.into());
        let ring_size = self.size * PLUS_RING_SCALE;
        let ring_inset = px((f32::from(self.size) - f32::from(ring_size)) / 2.);

        div()
            .relative()
            .flex_none()
            .size(self.size)
            .cursor_pointer()
            .child(
                img(src)
                    .size_full()
                    .rounded_full()
                    .bg(rgb(0xf0f0f0))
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
    }
}
