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
                                    .type_scale(theme::TEXT_BODY_MEDIUM)
                                    .text_color(tokens.text_primary)
                                    .child(self.title),
                            )
                            .child(
                                div()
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

    #[test]
    fn a_row_starts_unliked_untinted_and_real() {
        let row = TrackRow::new("t", "Хмурый");

        assert!(!row.liked);
        assert!(row.tint.is_none());
        assert!(row.duration.is_none());
        assert!(!row.provisional);
    }
}
