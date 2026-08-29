//! The spinner the design draws for work in flight (§12.2, §12.3).

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, App, ElementId, Hsla, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, Styled, Transformation, Window, percentage, px, svg,
};
use gpui_component::{IconNamed as _, h_flex};

use crate::{AppIcon, TypeScaleExt as _, theme};

/// The size §12.2 draws the footer spinner at.
pub const SPINNER_SIZE: Pixels = px(18.);
/// The size §12.3 draws the shelf hint's spinner at.
pub const SPINNER_SIZE_SMALL: Pixels = px(16.);

/// One turn.
///
/// Linear, deliberately: an eased rotation speeds up and slows down once per
/// revolution, which reads as a spinner that is catching on something.
const PERIOD: Duration = Duration::from_millis(900);

/// The design's rotating arc: three quarters of an `accent` ring whose inner
/// radius is 0.8 of its outer (§12.2).
///
/// The arc is a file — `icons/loader-arc.svg`, a filled annulus sector — and
/// the rotation is an animation over it. GPUI has no arc primitive, and it
/// keeps only an SVG's alpha channel, so the shape cannot be a stroke and
/// cannot be a bordered `div` with a quadrant masked away.
#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: Pixels,
    color: Option<Hsla>,
}

impl Spinner {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            size: SPINNER_SIZE,
            color: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// A colour other than `accent`, for a ground `accent` does not read on.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        svg()
            .path(AppIcon::LoaderArc.path())
            .size(self.size)
            .flex_none()
            .text_color(self.color.unwrap_or(tokens.accent))
            .with_animation(self.id, Animation::new(PERIOD).repeat(), |this, delta| {
                this.with_transformation(Transformation::rotate(percentage(delta)))
            })
    }
}

/// The spinner beside a line of copy: the loading-more footer (§12.2) and the
/// shelf's fetching hint (§12.3) are the same element with different words.
#[derive(IntoElement)]
pub struct LoadingLine {
    id: ElementId,
    label: SharedString,
    size: Pixels,
    centered: bool,
}

impl LoadingLine {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size: SPINNER_SIZE,
            centered: false,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Centre the pair in the width it is given, which is what §12.2's footer
    /// does and what §12.3's hint does not.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }
}

impl RenderOnce for LoadingLine {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            .gap(theme::SPACE_S)
            .items_center()
            .when(self.centered, |this| this.w_full().justify_center())
            .child(Spinner::new(self.id).size(self.size))
            .child(
                gpui::div()
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_secondary)
                    .child(self.label),
            )
    }
}
