use gpui::{App, Entity, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px, svg};
use gpui_component::input::{Input, InputState};
use gpui_component::{IconNamed as _, h_flex};

use crate::{AppIcon, TypeScaleExt as _, theme};

/// The placeholder, verbatim from the design (§3).
pub const SEARCH_PLACEHOLDER: &str = "Трек, альбом, исполнитель";

/// The keyboard chord that opens the Search route, as the running platform
/// actually installs it.
///
/// The design draws `⌘K` unconditionally because it was drawn on a Mac. A hint
/// naming a key the keyboard does not have is worse than no hint, so the string
/// is derived rather than copied. One source, so the chip, the desktop crate's
/// key binding and the design doc cannot drift apart.
pub const fn shortcut_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘K"
    } else {
        "Ctrl+K"
    }
}

/// The search field, which the Search route's header carries and nothing else
/// does (design §3, §11).
///
/// Spans the full width of the header, on its own line beneath the page title,
/// at `h 36`, radius-m, `bg-sunken`, `h_flex gap 10, padding [0,12]`, with the
/// `search` glyph at 16 and a trailing shortcut chip.
///
/// Stateless: the editing buffer lives in a `gpui_component` `InputState` the
/// caller owns. That is a widget-library entity, not a ViewModel, so this crate
/// stays free of ViewModels — it draws the chrome and nothing else.
#[derive(IntoElement)]
pub struct SearchField {
    state: Entity<InputState>,
    tab_index: isize,
}

impl SearchField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            tab_index: 0,
        }
    }

    /// Position in the window's tab order, so the field is reachable with no
    /// mouse even if the shortcut is unavailable.
    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }
}

impl RenderOnce for SearchField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            // Full width: the field has a line of its own beneath the title, so
            // there is no sibling to negotiate width with. The former
            // `flex_1().min_w_0()` was for the row it used to share with the
            // title; `Input` is `size_full` internally
            // (`gpui-component-0.5.1/src/input/element.rs` via
            // `input/input.rs:355`), so the input column still absorbs whatever
            // the glyph, the gaps and the `flex_none` chip leave.
            .w_full()
            .h(px(36.))
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .rounded(theme::RADIUS_M)
            .bg(tokens.bg_sunken)
            // No type scale and no text colour on this row: neither would reach
            // the thing they would appear to describe. `Input` draws its own
            // buffer — `TextElement::layout` puts `cx.theme().foreground` into
            // the text run, or `cx.theme().muted_foreground` when the buffer is
            // empty and the placeholder is what is showing
            // (`gpui-component-0.5.1/src/input/element.rs:956-968`) — and sizes
            // it from `input_text_size(Size::Medium)` (`input/input.rs:360`),
            // not from the inherited style. The app only switches that library's
            // light/dark mode and never maps our tokens onto its palette
            // (`packages/desktop/src/viewmodel/theme_vm.rs:123-131`).
            //
            // So the design's 13/normal `text-tertiary` for the query describes
            // the mock-up's *placeholder* — the drawn field is empty — rather
            // than anything this widget can set, and the placeholder is already
            // drawn dimmer than the query with nothing set here.
            //
            // Forcing 13 px was considered and rejected: `input_text_size`
            // multiplies by 0.875 (`styled.rs:436-444`), so it would take
            // `Size::Size(px(14.857))` — a constant nobody can read — and
            // `Size::Size` also moves the input's own padding and height. One
            // pixel of fidelity is not worth either.
            //
            // What is ours is the chrome: the box, the glyph and the chip, each
            // of which sets its own colour where it actually paints.
            .child(
                // The glyph sets its own colour: `svg()` is an alpha mask tinted
                // by the element's own computed text colour and inherits none.
                svg()
                    .path(AppIcon::Search.path())
                    .size(px(16.))
                    .flex_none()
                    .text_color(tokens.text_secondary),
            )
            .child(
                Input::new(&self.state)
                    // The chrome above is the whole field; gpui-component must
                    // not paint a second border inside it.
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .tab_index(self.tab_index),
            )
            .child(
                // Always drawn, including while the field has focus. Hiding it
                // on focus would branch on focus state to remove information at
                // the exact moment the field is being used, and the content
                // width would jump. `flex_none`, so the input column is what
                // shrinks when the header is narrow.
                div()
                    .flex_none()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .px(px(6.))
                    .rounded(theme::RADIUS_S)
                    .bg(tokens.chip_surface)
                    .type_scale(theme::TEXT_MICRO)
                    .text_color(tokens.text_tertiary)
                    .child(shortcut_hint()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chip must name a chord that exists on the platform it renders on.
    /// Asserted from both sides so the two arms cannot drift: whichever branch
    /// this build takes, the other string must not be the one produced.
    #[test]
    fn the_shortcut_hint_names_a_real_chord() {
        if cfg!(target_os = "macos") {
            assert_eq!(shortcut_hint(), "⌘K");
        } else {
            assert_eq!(shortcut_hint(), "Ctrl+K");
        }

        assert_eq!(
            shortcut_hint() == "⌘K",
            cfg!(target_os = "macos"),
            "the mac glyph is drawn on a platform with no command key"
        );
        assert_eq!(
            shortcut_hint() == "Ctrl+K",
            !cfg!(target_os = "macos"),
            "the ctrl chord is drawn on a platform that binds cmd instead"
        );
    }
}
