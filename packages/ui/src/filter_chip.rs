use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, px,
};
use gpui_component::h_flex;

use crate::{TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One chip in the Search route's type-filter row (design §11): `h 28`,
/// radius 14, padding `[0,14]`, selected or not.
///
/// A separate widget from Home's hero chips on purpose. Those are radius 20,
/// padding `[8,13]`, `chip-surface` behind a 1 px `border-hairline`, always
/// 12/normal, and they carry a `"Скоро"` badge. The two share a word and
/// nothing else, so one widget covering both would need a parameter for every
/// one of those differences.
///
/// Takes `active: bool` and a callback, never an entity: this crate may not
/// know about ViewModels.
#[derive(IntoElement)]
pub struct FilterChip {
    id: ElementId,
    label: SharedString,
    active: bool,
    raised: bool,
    on_click: Option<ClickHandler>,
}

impl FilterChip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            active: false,
            raised: false,
            on_click: None,
        }
    }

    /// Paint the selected state in the **raised** tone rather than in `accent`.
    ///
    /// One tone, one difference: the active chip fills `surface_raise` and puts
    /// its label in `text_primary`. Everything else — height, radius, padding,
    /// the idle state, the hover rule, the pointer rule — is shared, which is
    /// why this is a flag on the one chip widget and not a second widget.
    ///
    /// The Liked screen's genre chips call it; the Search route's type filters
    /// do not, and are unchanged by its existence.
    pub fn raised(mut self) -> Self {
        self.raised = true;
        self
    }

    /// Whether this chip is the selected one. The row's own state, passed in as
    /// a plain value so the widget never reads a selection itself.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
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

/// How one chip paints, in the one place every part of it is decided.
///
/// Fill, label scale, label colour, the pointer and the hover fill move
/// together, so they are resolved together rather than by five branches a later
/// change could leave disagreeing. Named rather than inlined into `render`
/// because the tests assert on it directly — a `RenderOnce` body is not
/// reachable without a window.
struct Appearance {
    fill: Hsla,
    scale: theme::TypeScale,
    label: Hsla,
    /// Whether the chip shows a pointer, which is whether it has a handler at
    /// all. An already-selected chip is still a control, so it keeps the
    /// pointer; a chip built with no handler never gets one, because
    /// advertising a click it does not have is a lie the pointer tells wherever
    /// it crosses the row.
    pointer: bool,
    /// The hover fill, present only when the chip is idle *and* clickable.
    ///
    /// Hover is a third state, not a preview of the selected one. Painting
    /// `hover_overlay` over the selected chip's `accent` washes the accent out,
    /// so the chip the user just clicked renders grey for as long as the pointer
    /// rests on it — it stops looking selected at the exact moment it is being
    /// pointed at. `NavRailItem` solved this first and for the same reason
    /// (`navbar.rs:176-182`): a hovered showing destination keeps its own fill,
    /// because stacking the two reads as neither.
    hover: Option<Hsla>,
}

impl Appearance {
    fn resolve(active: bool, raised: bool, interactive: bool, tokens: &theme::Tokens) -> Self {
        // Idle *and* clickable. Either condition alone would repaint a selected
        // chip or decorate a dead one.
        let hover = (interactive && !active).then_some(tokens.hover_overlay);

        if active && raised {
            Self {
                // The raised tone's fill *is* a theme token, so unlike `accent`
                // its foreground has to follow the theme too — a fixed label
                // colour would be near-black on the dark palette's raise.
                fill: tokens.surface_raise,
                scale: theme::TEXT_SMALL_STRONG,
                label: tokens.text_primary,
                pointer: interactive,
                hover,
            }
        } else if active {
            Self {
                fill: tokens.accent,
                scale: theme::TEXT_SMALL_STRONG,
                // `accent` is theme-independent, so its foreground has to be
                // too.
                label: theme::Tokens::light().text_primary,
                pointer: interactive,
                hover,
            }
        } else {
            Self {
                fill: tokens.bg_sunken,
                scale: theme::TEXT_SMALL,
                label: tokens.text_secondary,
                pointer: interactive,
                hover,
            }
        }
    }
}

impl RenderOnce for FilterChip {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let appearance =
            Appearance::resolve(self.active, self.raised, self.on_click.is_some(), &tokens);

        h_flex()
            .id(self.id)
            .flex_none()
            .h(px(28.))
            .items_center()
            .px(px(14.))
            .rounded(px(14.))
            .bg(appearance.fill)
            .type_scale(appearance.scale)
            .text_color(appearance.label)
            .child(self.label)
            .when(appearance.pointer, |this| this.cursor_pointer())
            .when_some(appearance.hover, |this, hover| {
                this.hover(move |this| this.bg(hover))
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palettes() -> [theme::Tokens; 2] {
        [theme::Tokens::light(), theme::Tokens::dark()]
    }

    /// The Liked screen's chips are `surface-raise` under `text-primary` where
    /// Search's are `accent` under the light palette's foreground. That is the
    /// **one** difference the tone introduces, so it is the one asserted — and
    /// asserted in both palettes, because unlike `accent` the raise is a themed
    /// token and a fixed foreground over it would be unreadable in one of them.
    #[test]
    fn the_raised_tone_paints_the_selected_chip_in_the_raise() {
        for tokens in palettes() {
            let raised = Appearance::resolve(true, true, true, &tokens);

            assert_eq!(raised.fill, tokens.surface_raise);
            assert_eq!(raised.label, tokens.text_primary);
        }
    }

    /// The tone changes the selected state and nothing else. An idle raised chip
    /// that drifted from an idle accent one would be a second geometry smuggled
    /// in behind a colour flag.
    #[test]
    fn a_raised_chip_is_idle_exactly_as_an_accent_one_is() {
        for tokens in palettes() {
            for interactive in [false, true] {
                let raised = Appearance::resolve(false, true, interactive, &tokens);
                let accent = Appearance::resolve(false, false, interactive, &tokens);

                assert_eq!(raised.fill, accent.fill);
                assert_eq!(raised.label, accent.label);
                assert_eq!(raised.scale, accent.scale);
                assert_eq!(raised.pointer, accent.pointer);
                assert_eq!(raised.hover, accent.hover);
            }
        }
    }

    /// The raised tone's two states have to stay as distinguishable as the
    /// accent tone's: `surface_raise` is a far quieter fill than `accent`, so
    /// this is where a selection could plausibly stop reading as one.
    #[test]
    fn the_raised_tone_s_two_states_cannot_collapse_either() {
        for tokens in palettes() {
            let active = Appearance::resolve(true, true, true, &tokens);
            let idle = Appearance::resolve(false, true, true, &tokens);

            assert_ne!(
                active.fill, idle.fill,
                "the raised chip's two fills are one colour"
            );
            assert_ne!(
                active.scale.weight, idle.scale.weight,
                "the raised chip's selected label is no longer the heavier one"
            );
            assert!(
                active.hover.is_none(),
                "the raised selected chip acquired a hover fill, which paints over its raise"
            );
        }
    }

    /// The selected chip and an idle one must differ by fill *and* by label
    /// scale. Either difference alone is a single change away from being
    /// undone, and a filter row where the selection is not readable is worse
    /// than no filter row.
    #[test]
    fn the_two_states_cannot_collapse_into_one() {
        for tokens in palettes() {
            let active = Appearance::resolve(true, false, true, &tokens);
            let idle = Appearance::resolve(false, false, true, &tokens);

            assert_ne!(active.fill, idle.fill, "the two chip fills are one colour");
            assert_ne!(
                active.scale, idle.scale,
                "the two chip label scales are one scale"
            );
            assert_ne!(
                active.scale.weight, idle.scale.weight,
                "the selected chip's label is no longer the heavier one"
            );
        }
    }

    /// The selected chip's label sits on `accent`, which carries the same value
    /// in both palettes. Its foreground therefore has to as well: theming it
    /// would put the dark palette's near-white text on the light palette's
    /// yellow in one appearance and nothing would report it.
    #[test]
    fn the_active_label_colour_is_theme_independent() {
        let fixed = theme::Tokens::light().text_primary;

        for tokens in palettes() {
            assert_eq!(
                Appearance::resolve(true, false, true, &tokens).label,
                fixed,
                "the selected chip's label colour now follows the theme"
            );
        }
    }

    /// A chip with no handler must offer no affordance for one: neither the
    /// pointer nor the hover fill arrives before the click does.
    #[test]
    fn a_chip_starts_idle_and_inert() {
        let chip = FilterChip::new("all", "Всё");

        assert!(!chip.active);
        assert!(chip.on_click.is_none());

        for tokens in palettes() {
            for active in [false, true] {
                let inert = Appearance::resolve(active, false, false, &tokens);

                assert!(!inert.pointer, "a chip with no handler shows a pointer");
                assert!(
                    inert.hover.is_none(),
                    "a chip with no handler still fills on hover"
                );
            }
        }
    }

    /// The selected chip must keep its `accent` fill while the pointer rests on
    /// it. Painting `hover_overlay` over `accent` washes it out, so the chip the
    /// user just clicked renders grey until the pointer moves away — it stops
    /// looking selected at the exact moment it is being pointed at. Observed on
    /// `"Треки"` and `"Исполнители"` before this was gated, and this assertion
    /// is what stops it coming back.
    #[test]
    fn an_active_chip_keeps_its_fill_under_the_pointer() {
        for tokens in palettes() {
            let active = Appearance::resolve(true, false, true, &tokens);
            let idle = Appearance::resolve(false, false, true, &tokens);

            assert!(
                active.hover.is_none(),
                "the selected chip acquired a hover fill, which paints over its accent"
            );
            assert!(
                idle.hover.is_some(),
                "an idle chip lost the hover fill that shows it is clickable"
            );

            // Both are still controls, so both still show a pointer: clicking
            // the selected chip is a no-op, not something to hide.
            assert!(active.pointer, "the selected chip stopped being a control");
            assert!(idle.pointer, "an idle chip with a handler shows no pointer");
        }
    }
}
