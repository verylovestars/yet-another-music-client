use gpui::{App, Entity, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, px, svg};
use gpui_component::input::{Input, InputState};
use gpui_component::{IconNamed as _, h_flex};

use crate::{AppIcon, theme};

/// The placeholder, verbatim from the design (`Screen - Collection`, node
/// `yE0fC`).
pub const FILTER_PLACEHOLDER: &str = "Поиск в коллекции";

/// The field's height, declared rather than derived.
///
/// The design draws padding `[9,14]` around a 13/normal line, which comes to
/// 33.55 and rounds to the 34 its resolved bounds report. Declaring the height
/// and centring the row keeps the box the same size whatever the widget library
/// decides its own text metrics are — and the windowed list has to be told this
/// number to lay the header item out, so it has to be a constant either way.
pub const FILTER_HEIGHT: Pixels = px(34.);

/// The design's corner radius. Larger than any radius token, so it is the
/// design's own value — as the play-all pill's 20 already is.
const FILTER_RADIUS: Pixels = px(18.);

/// The horizontal inset, the design's `padding[1]`.
const FILTER_PADDING_X: Pixels = px(14.);

/// The glyph size, the design's `Search Icon` box.
const GLYPH_SIZE: Pixels = px(15.);

/// The field that narrows a list already on screen (`Screen - Collection`, node
/// `AQYDs`).
///
/// **Deliberately not [`crate::SearchField`].** That widget is the Search
/// *route*'s field and its geometry is specified there: `h 36`, radius-m, the
/// glyph at 16 in `text-secondary`, and a trailing `⌘K` chip
/// (`openspec/specs/search/spec.md`). Every one of those differs here, and the
/// chip is the decisive one — it names the chord that opens the Search route,
/// which is not this field, so a shared widget would either draw a false hint or
/// carry a branch to hide it. Two small widgets that each state their own
/// geometry are cheaper to read than one with four branches serving two screens.
///
/// Stateless: the editing buffer lives in a `gpui_component` `InputState` the
/// caller owns, so this crate stays free of ViewModels.
#[derive(IntoElement)]
pub struct FilterField {
    state: Entity<InputState>,
    tab_index: isize,
}

impl FilterField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            tab_index: 0,
        }
    }

    /// Position in the window's tab order, so the field is reachable with no
    /// mouse.
    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }
}

impl RenderOnce for FilterField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            .w_full()
            .h(FILTER_HEIGHT)
            .items_center()
            .gap(theme::SPACE_S)
            .px(FILTER_PADDING_X)
            .rounded(FILTER_RADIUS)
            .bg(tokens.bg_sunken)
            // No type scale and no text colour on this row, for the reason
            // `search_field.rs` records at length: `Input` draws its own buffer
            // with its own colours and its own size, and neither is inherited
            // from the element that contains it.
            .child(
                // `svg()` is an alpha mask tinted by the element's own computed
                // text colour, so the glyph sets its own.
                svg()
                    .path(AppIcon::Search.path())
                    .size(GLYPH_SIZE)
                    .flex_none()
                    .text_color(tokens.text_tertiary),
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
    }
}
