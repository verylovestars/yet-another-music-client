//! Scrolling along one axis, and only one.
//!
//! GPUI's scroll listener (`gpui-0.2.2/src/elements/div.rs`
//! `paint_scroll_listener`) is bubble-phase and never stops propagation, so a
//! wheel event reaches every scroller under the pointer. Two things follow that
//! a reader feels as "the wrong thing moved":
//!
//! * A trackpad swipe is never purely along one axis — a few px of the other
//!   axis ride along — so a sideways swipe over a rail also nudges the column
//!   under it, and a downward swipe over a rail drags the rail a little.
//! * `v_virtual_list` scrolls **both** axes and sizes its content by measuring
//!   item 0 at min-content width, so a header wider than a narrow window turns
//!   into sideways travel for the whole list.
//!
//! [`AxisLockedScroll::lock_scroll_axis`] is the one answer to the first, and
//! [`VerticalOnly::vertical_only`] to the second. Every scroller in the app
//! goes through them, so the rule cannot be right on one screen and wrong on
//! the next.

use gpui::{InteractiveElement, Overflow, Pixels, Point, ScrollHandle, ScrollWheelEvent, Styled};

/// The one axis a scroller moves along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollAxis {
    Horizontal,
    Vertical,
}

/// Which axis a wheel gesture is *for*: the larger component wins, and a
/// tie — including a zero delta — reads as horizontal, which is the harmless
/// direction for a tie to fall (nothing moves on a zero delta either way).
#[must_use]
pub fn gesture_axis(delta: Point<Pixels>) -> ScrollAxis {
    if delta.x.abs() >= delta.y.abs() {
        ScrollAxis::Horizontal
    } else {
        ScrollAxis::Vertical
    }
}

/// Keep a scroller on its own axis, whatever the pointer does.
pub trait AxisLockedScroll: InteractiveElement + Styled + Sized {
    /// Install on the element that scrolls along `axis` — or on the element
    /// that *frames* a self-scrolling child, such as a windowed list, which
    /// cannot take a listener of its own. `handle` is the handle that owns the
    /// scroller's offset.
    ///
    /// Dispatch order is what makes this work with no hook into the scroller:
    /// an element registers its `on_scroll_wheel` listeners before its own
    /// offset listener (`div.rs` `paint_mouse_listeners`, then
    /// `paint_scroll_listener`), children register after their parent, and the
    /// bubble phase runs the list in reverse. So by the time this runs the
    /// scroller under it has already applied the event, and there are two
    /// cases:
    ///
    /// * The gesture is along `axis`: the scroller was right to move. Stop the
    ///   event here, so an ancestor scrolling the other axis does not also
    ///   apply the gesture's noise.
    /// * The gesture is along the other axis: the scroller applied its own
    ///   axis's component of the noise. Put that component back, and let the
    ///   event go on to whichever ancestor the gesture was for.
    ///
    /// Also sets `restrict_scroll_to_axis`, because without it GPUI turns a
    /// wheel delta with a zero component into travel along the *other* axis
    /// (`div.rs:2427`, `:2435`) — a sideways tilt over a column would become a
    /// vertical scroll that the undo above, seeing a zero component, would
    /// not put back.
    fn lock_scroll_axis(mut self, axis: ScrollAxis, handle: &ScrollHandle) -> Self {
        self.style().restrict_scroll_to_axis = Some(true);

        let handle = handle.clone();
        self.on_scroll_wheel(move |event: &ScrollWheelEvent, window, cx| {
            let delta = event.delta.pixel_delta(window.line_height());

            if gesture_axis(delta) == axis {
                cx.stop_propagation();
                return;
            }

            let offset = handle.offset();
            handle.set_offset(match axis {
                ScrollAxis::Horizontal => gpui::point(offset.x - delta.x, offset.y),
                ScrollAxis::Vertical => gpui::point(offset.x, offset.y - delta.y),
            });
        })
    }
}

impl<E: InteractiveElement + Styled + Sized> AxisLockedScroll for E {}

/// A windowed list that scrolls vertically and nothing else.
pub trait VerticalOnly: Styled + Sized {
    /// `v_virtual_list` installs `overflow_scroll` on both axes and measures
    /// item 0 at min-content width to size its content (`virtual_list.rs:365`,
    /// `:310`). A header item wider than the viewport — a filter row of
    /// `flex_none` chips on a narrow window — would otherwise give the whole
    /// list sideways travel. There is no fluent setter for one axis of an
    /// existing refinement, so it is written directly. `restrict_scroll_to_axis`
    /// for the reason [`AxisLockedScroll::lock_scroll_axis`] gives.
    fn vertical_only(mut self) -> Self {
        let style = self.style();
        style.overflow.x = Some(Overflow::Hidden);
        style.restrict_scroll_to_axis = Some(true);
        self
    }
}

impl<E: Styled + Sized> VerticalOnly for E {}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    /// The larger component names the axis; the noise a trackpad adds to a
    /// swipe never does.
    #[test]
    fn the_dominant_component_names_the_gesture() {
        assert_eq!(
            gesture_axis(point(px(-40.), px(3.))),
            ScrollAxis::Horizontal
        );
        assert_eq!(gesture_axis(point(px(2.), px(-60.))), ScrollAxis::Vertical);
        assert_eq!(gesture_axis(point(px(0.), px(-1.))), ScrollAxis::Vertical);
        assert_eq!(gesture_axis(point(px(1.), px(0.))), ScrollAxis::Horizontal);
    }

    /// A tie is harmless either way, so it must at least be deterministic.
    #[test]
    fn a_tie_is_horizontal() {
        assert_eq!(gesture_axis(point(px(0.), px(0.))), ScrollAxis::Horizontal);
        assert_eq!(gesture_axis(point(px(5.), px(-5.))), ScrollAxis::Horizontal);
    }
}
