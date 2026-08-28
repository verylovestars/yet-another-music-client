use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Hover group, so the row's fill reacts wherever in the row the pointer is.
const TRACK_ROW_GROUP: &str = "track-row";

const COVER: gpui::Pixels = px(40.);
const HEART: gpui::Pixels = px(16.);

/// The row's height, fixed by its own geometry rather than by its text.
///
/// The 40 px cover is the tallest thing in the row — the meta column's two
/// lines come to about 35 — so the height is the cover plus the row's vertical
/// padding. It is stated rather than left to fall out of layout because a
/// windowed list is told each item's height in advance: a row that disagreed
/// with its declared size would be squeezed or gapped and the scroll extent
/// would drift, with no panic and no warning. The title and artist lines
/// truncate for the same reason — a title long enough to wrap would make one
/// row taller than every other.
/// Stated as a literal because `Pixels` arithmetic is not `const`; the test
/// `the_declared_row_height_is_the_designed_geometry` is what ties it to
/// `COVER` and `SPACE_XS`, and fails if either moves.
pub const ROW_HEIGHT: gpui::Pixels = px(54.);

/// One track: cover, title, artist, a like control and a duration (design §4.3).
///
/// Two callbacks rather than one, because a single callback would make the heart
/// impossible to click without also starting the track.
#[derive(IntoElement)]
pub struct TrackRow {
    id: ElementId,
    title: SharedString,
    artist: SharedString,
    duration: Option<Duration>,
    liked: bool,
    /// Flat tint standing in for the cover art. Remote image loading is not
    /// owned by any change yet, so every cover is a tint.
    tint: Option<Hsla>,
    /// Whether this row stands in for content that does not exist yet.
    provisional: bool,
    on_activate: Option<ClickHandler>,
    on_toggle_like: Option<ClickHandler>,
}

impl TrackRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            artist: SharedString::default(),
            duration: None,
            liked: false,
            tint: None,
            provisional: false,
            on_activate: None,
            on_toggle_like: None,
        }
    }

    pub fn artist(mut self, artist: impl Into<SharedString>) -> Self {
        self.artist = artist.into();
        self
    }

    /// The track's length. Rendered `m:ss`; omitted when the service gave none.
    pub fn duration(mut self, duration: Option<Duration>) -> Self {
        self.duration = duration;
        self
    }

    pub fn liked(mut self, liked: bool) -> Self {
        self.liked = liked;
        self
    }

    pub fn tint(mut self, tint: impl Into<Hsla>) -> Self {
        self.tint = Some(tint.into());
        self
    }

    /// Marks the row as standing in for content that does not exist yet.
    pub fn provisional(mut self, provisional: bool) -> Self {
        self.provisional = provisional;
        self
    }

    /// Play, or whatever the caller decides activation means.
    pub fn on_activate(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_activate = Some(Rc::new(handler));
        self
    }

    pub fn on_toggle_like(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_like = Some(Rc::new(handler));
        self
    }
}

/// `m:ss`, the form the design writes durations in — `1:24`, `4:11`.
///
/// Public because the player bar and the queue panel render the same form, and
/// this crate is the only one both of them and `TrackRow` can reach: the
/// framework-free `model/` layer may not depend on it, and it may not depend on
/// `model/`.
pub fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}

impl RenderOnce for TrackRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let liked = self.liked;
        let activate_id = ElementId::Name(format!("{}-activate", self.id).into());
        let like_id = ElementId::Name(format!("{}-like", self.id).into());

        h_flex()
            .id(self.id)
            .group(TRACK_ROW_GROUP)
            .w_full()
            // Declared, not derived: a windowed list is told this height in
            // advance. The value is what the row already measured, so nothing
            // moves.
            .h(ROW_HEIGHT)
            .flex_none()
            .items_center()
            .gap(theme::SPACE_M)
            .px(theme::SPACE_S)
            .py(theme::SPACE_XS)
            .rounded(theme::RADIUS_M)
            .bg(tokens.transparent)
            .hover(|this| this.bg(tokens.hover_overlay))
            .child(
                // The activate target is the cover and the text, not the whole
                // row: nesting the like control inside a clickable row would fire
                // both handlers on one click, and occluding the heart would drop
                // the row's hover fill whenever the pointer crossed it.
                h_flex()
                    .id(activate_id)
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(theme::SPACE_M)
                    .when_some(self.on_activate, |this, handler| {
                        this.cursor_pointer()
                            .on_click(move |event, window, cx| handler(event, window, cx))
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(COVER)
                            .rounded(theme::RADIUS_S)
                            .bg(self.tint.unwrap_or(tokens.cover_placeholder))
                            // Provisional content is dimmed rather than captioned;
                            // the section that holds the rows carries the wording.
                            .when(self.provisional, |this| this.opacity(0.55)),
                    )
                    .child(
                        v_flex()
                            // The meta column is the one that yields, so a long
                            // title shrinks instead of pushing the duration out.
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w_full()
                                    // One line, ellipsised. Wrapping would make
                                    // this row taller than its neighbours, which
                                    // a windowed list cannot represent — and the
                                    // column already clipped a wrapped second
                                    // line mid-glyph, so this replaces an
                                    // accidental clip with an intentional one.
                                    .truncate()
                                    .type_scale(theme::TEXT_BODY_MEDIUM)
                                    .text_color(tokens.text_primary)
                                    .child(self.title),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_tertiary)
                                    .child(self.artist),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .id(like_id)
                    .flex_none()
                    .cursor_pointer()
                    .child(
                        svg()
                            .path(AppIcon::Heart.path())
                            .size(HEART)
                            // The design gives no filled heart, so a liked track
                            // is the accent colour on the same glyph.
                            .text_color(if liked {
                                tokens.accent
                            } else {
                                tokens.text_tertiary
                            }),
                    )
                    .when_some(self.on_toggle_like, |this, handler| {
                        this.on_click(move |event, window, cx| handler(event, window, cx))
                    }),
            )
            .when_some(self.duration, |this, duration| {
                this.child(
                    div()
                        .flex_none()
                        .type_scale(theme::TEXT_SMALL)
                        .text_color(tokens.text_tertiary)
                        .child(format_duration(duration)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_render_as_minutes_and_padded_seconds() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(9)), "0:09");
        assert_eq!(format_duration(Duration::from_secs(84)), "1:24");
        assert_eq!(format_duration(Duration::from_secs(251)), "4:11");
        assert_eq!(format_duration(Duration::from_secs(600)), "10:00");
    }

    /// The declared height must equal the geometry the design specifies, so that
    /// a future change to the cover size or the row padding fails here rather
    /// than silently corrupting a windowed list's scroll extent.
    #[test]
    fn the_declared_row_height_is_the_designed_geometry() {
        // Design §4.3: a 40 px cover with padding [7,10]. The cover is the
        // tallest child, so the row is the cover plus 7 above and 7 below.
        assert_eq!(COVER, px(40.), "the design's cover size changed");
        assert_eq!(
            theme::SPACE_XS,
            px(7.),
            "the row's vertical padding changed"
        );
        assert_eq!(
            ROW_HEIGHT,
            COVER + theme::SPACE_XS + theme::SPACE_XS,
            "the declared height no longer matches the row's own geometry"
        );
    }

    /// The meta column's two lines must stay shorter than the cover, or the
    /// cover would stop being what sets the row's height and `ROW_HEIGHT` would
    /// be wrong.
    #[test]
    fn the_cover_is_the_tallest_thing_in_the_row() {
        let title = theme::TEXT_BODY_MEDIUM.size * theme::TEXT_BODY_MEDIUM.line_height;
        let artist = theme::TEXT_SMALL.size * theme::TEXT_SMALL.line_height;
        // Plus the meta column's own 1 px gap.
        let meta = title + artist + px(1.);

        assert!(
            meta < COVER,
            "the meta column ({meta:?}) is now taller than the cover ({COVER:?}), \
             so ROW_HEIGHT no longer describes the row"
        );
    }

    #[test]
    fn a_row_starts_unliked_untinted_and_real() {
        let row = TrackRow::new("t", "Хмурый");

        assert!(!row.liked);
        assert!(row.tint.is_none());
        assert!(row.duration.is_none());
        assert!(!row.provisional);
    }
}
