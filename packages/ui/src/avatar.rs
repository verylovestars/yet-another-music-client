use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, px,
};
use gpui_component::{Selectable, h_flex};

use crate::theme::TypeScale;
use crate::{TypeScaleExt as _, theme};

/// Scale of the Plus ring relative to the portrait, from `.avatar.plus::after`.
const PLUS_RING_SCALE: f32 = 1.208;

const DEFAULT_AVATAR: &str = "images/default-avatar.webp";
const PLUS_RING: &str = "images/plus.svg";

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The account portrait: initials on a `logo` circle when there is an account,
/// and the bundled placeholder image when there is not.
///
/// Stateless by design: it takes what to draw and reports a click. It never
/// accepts a ViewModel — the session lives in `packages/desktop`, and this crate
/// holds widgets and design tokens only, so deriving initials from an account is
/// not its job either.
#[derive(IntoElement)]
pub struct Avatar {
    id: ElementId,
    src: Option<SharedString>,
    initials: Option<SharedString>,
    size: Pixels,
    /// Type scale for the initials. Sized with the circle rather than derived
    /// from it: the design gives 12/600 at 32 on the rail (§2) and 13/600 at 36
    /// in the popover and on Настройки (§6, §7), which is not one ratio.
    initials_scale: TypeScale,
    is_plus: bool,
    selected: bool,
    /// Where keyboard focus lands. Held by the caller, because the caller is
    /// what wants focus back — an account popover returning it here on dismiss.
    focus: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
}

impl Avatar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            src: None,
            initials: None,
            size: theme::AVATAR_SIZE,
            initials_scale: theme::TEXT_INITIALS_S,
            is_plus: false,
            selected: false,
            focus: None,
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

    /// Initials to draw on a `logo`-filled circle. When unset or empty the
    /// avatar falls back to the portrait path, which is the anonymous rendering.
    pub fn initials(mut self, initials: impl Into<SharedString>) -> Self {
        let initials = initials.into();
        self.initials = (!initials.is_empty()).then_some(initials);
        self
    }

    /// Make the portrait focusable, tracking the caller's handle.
    ///
    /// Only while it is *not* selected. A `Popover` sets `selected` for the
    /// duration its menu is open, and it focuses its own handle when it opens so
    /// that its key context sees Escape. A trigger that stayed focusable would
    /// take focus back on the same mouse-down that opened the menu — and then
    /// Escape reaches nothing and the menu cannot be closed from the keyboard at
    /// all. Focusable only when closed, so the caller can hand focus back here
    /// on dismissal without costing the menu its Escape.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Type scale for the initials, when the default does not match the size.
    pub fn initials_scale(mut self, scale: TypeScale) -> Self {
        self.initials_scale = scale;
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
        let ring_size = self.size * PLUS_RING_SCALE;
        let ring_inset = px((f32::from(self.size) - f32::from(ring_size)) / 2.);

        let face = match self.initials {
            Some(initials) => h_flex()
                .size_full()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(tokens.logo)
                .type_scale(self.initials_scale)
                // `logo` is theme-independent, so the ink on it must be too: the
                // active `text_primary` is near-white in dark and would vanish.
                .text_color(theme::Tokens::light().text_primary)
                .child(initials)
                .into_any_element(),

            None => img(self.src.unwrap_or_else(|| DEFAULT_AVATAR.into()))
                .size_full()
                .rounded_full()
                .bg(tokens.cover_placeholder)
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        };

        div()
            .id(self.id)
            .when_some(
                self.focus.as_ref().filter(|_| !self.selected),
                |this, focus| this.track_focus(focus),
            )
            .relative()
            .flex_none()
            .size(self.size)
            .rounded_full()
            // A portrait with nothing to activate is not a control: no pointer,
            // no hover, no dimmed idle state. Настройки draws exactly that.
            .when(self.on_click.is_some(), |this| {
                this.cursor_pointer()
                    // Consistent with the app's other interactive controls, and
                    // it keeps the avatar visibly active while its menu is open.
                    .opacity(if self.selected { 1. } else { 0.9 })
                    .hover(|this| this.opacity(1.))
            })
            .child(face)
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
    fn empty_initials_fall_back_to_the_portrait_path() {
        assert!(Avatar::new("avatar").initials("").initials.is_none());
        assert!(Avatar::new("avatar").initials("АК").initials.is_some());
    }

    /// The default size is the design's rail avatar, 32x32.
    #[test]
    fn the_default_size_is_the_rail_avatars() {
        assert_eq!(Avatar::new("avatar").size, theme::AVATAR_SIZE);
        assert_eq!(theme::AVATAR_SIZE, px(32.));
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
