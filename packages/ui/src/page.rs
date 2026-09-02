use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, point,
    px, svg,
};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, AxisLockedScroll as _, ScrollAxis, TypeScaleExt as _, theme};

/// The handler shape every clickable widget in this package takes.
type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The back glyph's size and the gap after it, from `Header Crumb` (`vNwhh`).
const BACK_SIZE: gpui::Pixels = px(18.);
const BACK_GAP: gpui::Pixels = theme::SPACE_S;

/// Gap between the scroll area's children (design §4).
///
/// Public because a body that owns its own scrolling carries this itself: a
/// windowed list has no flex `gap` to set, so the spacing goes into the item
/// sizes it declares.
pub const BODY_GAP: gpui::Pixels = px(19.);

/// The scroll area's padding, `[0, 21, 21, 21]` (design §4).
///
/// Public for the same reason as [`BODY_GAP`]: in the framing form the padding
/// belongs to the self-scrolling child, so that the child's scrollbar sits at
/// the edge of the card rather than inside the inset.
pub const BODY_PADDING_X: gpui::Pixels = theme::SPACE_L;
pub const BODY_PADDING_BOTTOM: gpui::Pixels = theme::SPACE_L;

/// A route's root element: the fixed header row above the scrolling body.
///
/// The header is a *sibling* of the scroll area, not an overlay on it. GPUI has
/// no `position: sticky` and no backdrop filter, so a header that overlapped
/// scrolling content could only hide it by painting an opaque fill — which is
/// what the previous sticky header did. Keeping the header outside the scroller
/// removes the reason for the substitute entirely.
#[derive(IntoElement)]
pub struct PageContainer {
    children: Vec<AnyElement>,
}

impl PageContainer {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }
}

impl Default for PageContainer {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for PageContainer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PageContainer {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        v_flex().size_full().children(self.children)
    }
}

/// Gap between the header's title and the slot beneath it (design §11).
///
/// A literal, because 12 is not on the design's spacing scale: the tokens are
/// `SPACE_XS` 7, `SPACE_S` 10, `SPACE_M` 14, `SPACE_L` 21 and `SPACE_XL` 28
/// (`theme.rs:24-28`). Do **not** reach for `theme::RADIUS_L` because it
/// happens to equal `px(12.)` — that is a corner radius, and borrowing it would
/// tie this spacing to a constant that moves for an unrelated reason.
const HEADER_GAP: gpui::Pixels = px(12.);

/// The header's vertical padding, `[16, 21]` on every screen whose title line
/// is the title alone (`CKst2`, `S1y4l`, `y1PH9`, `nabzi`, `mILEw`, `bTdNs`).
const HEADER_PADDING_Y: gpui::Pixels = px(16.);

/// The vertical padding when the title line also carries a [`PageHeader::beside`]
/// slot: `[12, 21]` on `Screen - Collection` (`kqt1d`).
///
/// The design holds the header band at 54 on every screen. A 30-tall tab row
/// beside a 22-tall title makes the line 30 tall, so the padding gives up the
/// difference rather than the band growing by it — which is what a fixed 16
/// did, leaving Collection's header 8 taller than every other route's. A
/// literal like [`HEADER_GAP`], and not `theme::RADIUS_L`, for the same reason.
const HEADER_PADDING_Y_BESIDE: gpui::Pixels = px(12.);

/// The fixed header inside the content card: the page title, then an optional
/// slot stacked beneath it.
///
/// A column, not a row, and unconditionally so. The design draws two header
/// shapes and neither is horizontal: five screens hold a `Page Title` alone
/// (`CKst2`, `kqt1d`, `S1y4l`, `y1PH9`, `nabzi`) and `Screen - Search`
/// (`G847ny`) holds the title with its field on the next line. A title-only
/// header renders identically under either axis — a gap separates siblings and
/// there is one child — so the axis is fixed rather than a second geometry or a
/// branch on whether the slot is filled. A variant would be the dead weight
/// this change's `design.md` decision 9 rejected for `SearchField`.
///
/// Its height is whatever its padding, its children and the gaps between them
/// produce. Height is a consequence, not a property, so there is no header
/// height constant to keep in sync.
#[derive(IntoElement)]
pub struct PageHeader {
    title: SharedString,
    below: Option<AnyElement>,
    /// The slot on the *title line*, after the title. See [`PageHeader::beside`].
    beside: Option<AnyElement>,
    /// The leading control, set only by a route that is reached from content
    /// rather than from the rail. `None` renders exactly the header every other
    /// route has always rendered — no reserved space and no placeholder glyph.
    back: Option<ClickHandler>,
}

impl PageHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            below: None,
            beside: None,
            back: None,
        }
    }

    /// Put a back control before the title, matching `Header Crumb` (`vNwhh`).
    ///
    /// The handler is the route's, not the header's: this widget holds no
    /// navigation state and knows nothing about where "back" goes — the same
    /// rule every other widget in this package follows.
    pub fn back(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.back = Some(Rc::new(handler));
        self
    }

    /// The slot under the title, optional. Exactly one route fills it: Search
    /// puts its field here. Every other route's header is its title alone.
    ///
    /// Named for where it draws. `trailing` was a main-axis word from when the
    /// header was a row, and it made `PageHeader::new(TITLE).trailing(field)`
    /// read as a field to the *right* of the title, which is no longer where it
    /// goes.
    pub fn below(mut self, below: impl IntoElement) -> Self {
        self.below = Some(below.into_any_element());
        self
    }

    /// The slot on the **title line**, drawn after the title. Exactly one route
    /// fills it: Collection puts its tab row here.
    ///
    /// Not a return of the old `trailing`. The header is still a column; what
    /// this names is a position on the one line *inside* it that is a row — the
    /// same line [`PageHeader::back`] already puts a control at the start of.
    /// A route that fills neither slot renders the title alone, exactly as
    /// before.
    ///
    /// The slot takes an element rather than a description of one, because
    /// this package may not depend on the feature crate: a tab row that knew
    /// `CollectionTab` would be the layering violation the workspace exists to
    /// prevent, so the row is built in the view and handed over whole.
    pub fn beside(mut self, beside: impl IntoElement) -> Self {
        self.beside = Some(beside.into_any_element());
        self
    }
}

/// The header's leading glyph, built here so the title line's two forms cannot
/// draw it differently.
fn back_control(handler: ClickHandler, tokens: &theme::Tokens) -> impl IntoElement + use<> {
    div()
        .id("page-back")
        .flex_none()
        .size(BACK_SIZE)
        .cursor_pointer()
        // A flat fill change, like every other hover in this package: there are
        // no transitions.
        .hover(|this| this.opacity(0.7))
        .child(
            svg()
                .path(AppIcon::ArrowLeft.path())
                .size(BACK_SIZE)
                // An SVG rasterises to an alpha mask, so the glyph is tinted by
                // the element's own text colour.
                .text_color(tokens.text_secondary),
        )
        .on_click(move |event, window, cx| handler(event, window, cx))
}

impl RenderOnce for PageHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        v_flex()
            .flex_none()
            .w_full()
            .gap(HEADER_GAP)
            .px(theme::SPACE_L)
            .py(if self.beside.is_some() {
                HEADER_PADDING_Y_BESIDE
            } else {
                HEADER_PADDING_Y
            })
            // No `items_center` and no `justify_between`, matching the design,
            // which leaves `alignItems` and `justifyContent` unset on `g60Hz`.
            // On a column the first would centre the title horizontally, and
            // the second has nothing to do: an auto-height column has no free
            // space to distribute.
            //
            // No background of its own: nothing passes underneath, so there is
            // nothing to conceal, and the content card's surface shows through.
            .child({
                let has_beside = self.beside.is_some();

                let title = div()
                    .map(|this| {
                        if has_beside {
                            // On the title line width is the **main** axis, so
                            // `w_full()` — which is `relative(1.)` — would
                            // consume the whole line and push the slot off its
                            // end. The title takes only the width it needs, and
                            // an over-long one clips rather than displacing the
                            // tabs.
                            this.flex_none().overflow_hidden()
                        } else {
                            // Full width rather than `flex_1`, which on a column
                            // would mean vertical growth. With nothing beside it
                            // the title has nothing to yield to — the layout
                            // every header has had, kept exactly.
                            this.w_full()
                        }
                    })
                    .type_scale(theme::TEXT_PAGE_TITLE)
                    .text_color(tokens.text_primary)
                    .child(self.title);

                // The leading run: the back control and the title, at the back
                // control's own gap. That gap stays `SPACE_S` whatever else the
                // line carries, which is why it is a group rather than a sibling
                // sharing the line's larger gap.
                let leading = match self.back {
                    None => title.into_any_element(),
                    Some(handler) => h_flex()
                        .w_full()
                        .items_center()
                        .gap(BACK_GAP)
                        .child(back_control(handler, &tokens))
                        .child(title)
                        .into_any_element(),
                };

                match self.beside {
                    // Nothing beside the title, so the line is what it has
                    // always been: the back form, or the bare full-width title
                    // with no wrapper and no reserved inset.
                    None => leading,
                    Some(beside) => h_flex()
                        .w_full()
                        .items_center()
                        // The title line's own gap, from `Header` on `WkRkf`,
                        // which puts the `Tabs` frame 21 after the `Page Title`.
                        // Deliberately **not** `HEADER_GAP`: that is the
                        // *column's* 12, a measurement from a different frame,
                        // and borrowing it would move one when the other changed.
                        .gap(theme::SPACE_L)
                        .child(div().flex_none().child(leading))
                        .child(beside)
                        .into_any_element(),
                }
            })
            .children(self.below)
    }
}

/// The body of a page, below [`PageHeader`].
///
/// Takes the route's own element id, so two routes cannot share one scroll
/// position, and the `ScrollHandle` that owns the body's offset, so the position
/// survives navigating away and back: GPUI drops the element state of an
/// element it did not render last frame, and the handle is where the offset
/// lives instead.
///
/// The handle feeds exactly two things besides scrolling: the scrollbar's thumb
/// and the return-to-top control's presence (design §13). Nothing derives a
/// *header* state from it — the header is a sibling of this body, so there is
/// no sticky mode to feed.
///
/// # Two forms
///
/// [`PageContent::new`] is the **scrolling column**: the body scrolls and every
/// child is built each frame. This is right for a route whose content length
/// the design fixes.
///
/// [`PageContent::framed`] is a **frame around one self-scrolling child**, for a
/// route whose content length a service response decides and which therefore
/// windows its rows. The two must never be nested: GPUI's scroll listener is
/// bubble-phase and does not stop propagation (`div.rs`
/// `paint_scroll_listener`), so a self-scrolling list inside a scrolling
/// ancestor receives one wheel event and applies its delta twice. The framing
/// form takes the child's handle for the two overlays only, and installs no
/// scrolling of its own.
///
/// Both forms owe the same contract — filling the remaining height, clipping to
/// their own bounds, one scroll position per route, a thumb at the right edge
/// and a way back to the top. What differs is only where the spacing and the
/// scrolling live: in the framing form the child carries [`BODY_GAP`],
/// [`BODY_PADDING_X`] and [`BODY_PADDING_BOTTOM`] itself.
#[derive(IntoElement)]
pub struct PageContent {
    id: ElementId,
    /// The handle that owns the body's offset: this body's own in the scrolling
    /// form, the child's in the framing form.
    scroll_handle: ScrollHandle,
    /// Whether this body installs the scroll listener. `false` is the framing
    /// form, where the child does.
    scrolls_itself: bool,
    children: Vec<AnyElement>,
}

impl PageContent {
    /// The scrolling column.
    pub fn new(id: impl Into<ElementId>, scroll_handle: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            scroll_handle: scroll_handle.clone(),
            scrolls_itself: true,
            children: Vec::new(),
        }
    }

    /// A frame around one self-scrolling child.
    ///
    /// Takes the child's handle — a `VirtualListScrollHandle` derefs to one —
    /// for the scrollbar and the return-to-top control, and for nothing else:
    /// the child owns its scroll position, and tracking the handle here would
    /// install a second scroll listener over the same bounds.
    pub fn framed(id: impl Into<ElementId>, scroll_handle: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            scroll_handle: scroll_handle.clone(),
            scrolls_itself: false,
            children: Vec::new(),
        }
    }

    /// Whether this body scrolls itself. Lets a test assert the framing form
    /// installs no scrolling of its own.
    #[must_use]
    pub fn scrolls_itself(&self) -> bool {
        self.scrolls_itself
    }
}

impl ParentElement for PageContent {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PageContent {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let handle = self.scroll_handle;

        let body = v_flex()
            .id(self.id)
            .flex_1()
            .min_h_0()
            .w_full()
            // On the body in both forms: in the scrolling form it is the
            // scroller, and in the framing form it is the element that frames
            // one, which is where a windowed list's lock has to live.
            .lock_scroll_axis(ScrollAxis::Vertical, &handle)
            .when(self.scrolls_itself, |this| {
                this.overflow_y_scroll()
                    .track_scroll(&handle)
                    .gap(BODY_GAP)
                    // No top padding: the header's own bottom padding is the
                    // whole gap.
                    .px(BODY_PADDING_X)
                    .pb(BODY_PADDING_BOTTOM)
            })
            .children(self.children);

        // Read once, before the handle moves into the control: the bounds are
        // last frame's, which is the only frame there is to read during a build.
        let offset_y = handle.offset().y;
        let viewport_height = handle.bounds().size.height;

        // The overlays are later siblings of the body, which is how GPUI stacks
        // without a `z-index`: paint order is child order. `relative()` so the
        // absolute layers measure against this frame and not the window.
        //
        // A flex column, not a bare `div()`: GPUI's `div()` is `display: block`,
        // and a block wrapper resolves the body's percentage width against an
        // indefinite size on the first layout pass — the Collection card drew
        // at its content width until a resize forced a second pass. As a flex
        // item of a flex column the body keeps the geometry it always had.
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .child(body)
            // The library's scrollbar, over the body's right edge. Its colours
            // are the theme's, which the theme command sets from the tokens.
            .vertical_scrollbar(&handle)
            .when(to_top_visible(offset_y, viewport_height), |this| {
                this.child(to_top_control(handle, &tokens))
            })
    }
}

/// The return-to-top control's size, from `ScrollToTop` (`UbeiB`).
const TO_TOP_SIZE: Pixels = px(40.);
/// Its glyph's size, from the same frame.
const TO_TOP_ICON_SIZE: Pixels = px(18.);

/// Whether the return-to-top control is drawn (design §13).
///
/// One viewport down: at that point the top is no longer a flick away and the
/// header's context is gone. Expressed in the viewport's own height rather than
/// a pixel constant, so a short window and a tall one agree on when the reader
/// is *far*. A body that has not been laid out reports a zero-height viewport
/// and shows nothing — the alternative would draw the control on the first
/// frame of every route.
///
/// `offset_y` is negative when scrolled down, which is the direction a scrolled
/// list carries its content.
#[must_use]
pub fn to_top_visible(offset_y: Pixels, viewport_height: Pixels) -> bool {
    viewport_height > px(0.) && -offset_y >= viewport_height
}

/// The design's `ScrollToTop` (`UbeiB`): a raised disc at the body's
/// bottom-right, `SPACE_L` from both edges — the body's own inset, so it sits
/// over the padding rather than over a row's trailing controls.
fn to_top_control(handle: ScrollHandle, tokens: &theme::Tokens) -> impl IntoElement + use<> {
    div()
        .id("page-to-top")
        .absolute()
        .right(theme::SPACE_L)
        .bottom(theme::SPACE_L)
        .size(TO_TOP_SIZE)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(tokens.bg_surface)
        .border_1()
        .border_color(tokens.border_hairline)
        // The context menu's shadow, because it is the one raised surface the
        // design draws over a list of rows (`Board - Context Menus`), and this
        // is the second.
        .shadow(vec![gpui::BoxShadow {
            color: tokens.menu_shadow,
            offset: point(px(0.), theme::MENU_SHADOW_OFFSET_Y),
            blur_radius: theme::MENU_SHADOW_BLUR,
            spread_radius: px(0.),
        }])
        .cursor_pointer()
        // A flat fill change, like every other hover in this package.
        .hover(|this| this.bg(tokens.bg_sunken))
        .child(
            svg()
                .path(AppIcon::ArrowUp.path())
                .size(TO_TOP_ICON_SIZE)
                // An SVG rasterises to an alpha mask tinted by the text colour.
                .text_color(tokens.text_primary),
        )
        .on_click(move |_, window, _| {
            // The vertical offset only: a body that also scrolled sideways keeps
            // its column. `refresh` because a `RenderOnce` has no entity to
            // notify, and the write alone schedules nothing.
            let offset = handle.offset();
            handle.set_offset(point(offset.x, px(0.)));
            window.refresh();
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A self-scrolling body must never sit inside a scrolling one. GPUI's
    /// scroll listener is bubble-phase and never stops propagation, so both
    /// would apply the same wheel delta and one notch would move two.
    ///
    /// Pinned on the constructor rather than on a rendered tree: an element's
    /// computed overflow is consumed during layout and never exposed, so the
    /// checkable form of the invariant is that the framing constructor installs
    /// no scrolling of its own.
    #[test]
    fn only_the_scrolling_form_scrolls_itself() {
        let handle = ScrollHandle::new();

        assert!(PageContent::new("route", &handle).scrolls_itself());
        assert!(!PageContent::framed("route", &handle).scrolls_itself());
    }

    /// The control is absent at the top and for anything under one viewport,
    /// present from exactly one viewport on, and never drawn before layout.
    #[test]
    fn the_return_to_top_control_appears_one_viewport_down() {
        let viewport = px(500.);

        assert!(!to_top_visible(px(0.), viewport), "drawn at the top");
        assert!(
            !to_top_visible(px(-499.), viewport),
            "drawn under one viewport"
        );
        assert!(
            to_top_visible(px(-500.), viewport),
            "absent at one viewport"
        );
        assert!(to_top_visible(px(-4000.), viewport), "absent far down");

        assert!(
            !to_top_visible(px(-4000.), px(0.)),
            "drawn before the body has a viewport to measure against"
        );
    }

    /// The spacing the `page-header` capability requires. Public so a body that
    /// owns its own scrolling can carry them, which is the only way the contract
    /// survives the framing form.
    #[test]
    fn the_body_spacing_is_the_designed_spacing() {
        assert_eq!(BODY_GAP, px(19.));
        assert_eq!(BODY_PADDING_X, px(21.));
        assert_eq!(BODY_PADDING_BOTTOM, px(21.));
    }

    /// The two slots are independent: filling one must not fill or disturb the
    /// other, and a bare header fills neither. Pinned on the builder rather than
    /// on a rendered tree because a filled slot is an `AnyElement` — opaque once
    /// built — so presence is the only checkable fact, and it is the one the
    /// `page-header` capability states.
    #[test]
    fn the_two_header_slots_are_independent() {
        let bare = PageHeader::new("Коллекция");
        assert!(bare.below.is_none());
        assert!(bare.beside.is_none());
        assert!(bare.back.is_none());

        let beside = PageHeader::new("Коллекция").beside(div().child("tabs"));
        assert!(beside.beside.is_some());
        assert!(
            beside.below.is_none(),
            "filling the title line also filled the slot beneath it"
        );

        let below = PageHeader::new("Поиск").below(div().child("field"));
        assert!(below.below.is_some());
        assert!(
            below.beside.is_none(),
            "filling the slot beneath the title also filled the title line"
        );
    }

    /// A back control and a `beside` slot are the two ends of one line, so both
    /// may be set at once — and neither replaces the title.
    #[test]
    fn a_back_control_and_a_beside_slot_coexist() {
        let header = PageHeader::new("Коллекция")
            .back(|_, _, _| {})
            .beside(div().child("tabs"));

        assert!(header.back.is_some());
        assert!(header.beside.is_some());
        assert_eq!(header.title, SharedString::from("Коллекция"));
    }

    /// The band is 54 on every screen: the title-only form and the tabbed form
    /// reach it from different paddings, so a title line that grows must take
    /// the growth out of the padding, not add it to the band.
    #[test]
    fn the_header_band_is_the_same_height_with_or_without_a_beside_slot() {
        assert_eq!(HEADER_PADDING_Y, px(16.));
        assert_eq!(HEADER_PADDING_Y_BESIDE, px(12.));

        let title_only = HEADER_PADDING_Y * 2. + px(22.);
        let with_tabs = HEADER_PADDING_Y_BESIDE * 2. + px(30.);
        assert_eq!(title_only, with_tabs);
        assert_eq!(with_tabs, px(54.));
    }

    /// The header gap is 12, which is deliberately *not* a spacing token.
    ///
    /// Pinned because `theme::RADIUS_L` also equals `px(12.)`, and reaching for
    /// it here would read as correct while tying the header's spacing to a
    /// corner radius. The chip row already made this class of mistake once by
    /// borrowing `SPACE_XS` for a value that only happened to match.
    #[test]
    fn the_header_gap_is_not_a_spacing_token() {
        assert_eq!(HEADER_GAP, px(12.));

        for token in [
            theme::SPACE_XS,
            theme::SPACE_S,
            theme::SPACE_M,
            theme::SPACE_L,
            theme::SPACE_XL,
        ] {
            assert_ne!(
                HEADER_GAP, token,
                "the header gap matches a spacing token, so use the token"
            );
        }

        assert_eq!(
            HEADER_GAP,
            theme::RADIUS_L,
            "12 is also RADIUS_L; this assert exists so that coincidence stays \
             visible here rather than becoming a borrowed constant above"
        );
    }
}
