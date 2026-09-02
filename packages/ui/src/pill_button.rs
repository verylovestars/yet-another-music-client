//! The pill the design draws for an empty state's actions (§12.4).

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Which of the two pills §12.4 draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillVariant {
    /// Filled `accent`, no border. The action the surface wants taken.
    Primary,
    /// Filled `bg-sunken` under a hairline. The alternative beside it.
    Secondary,
}

/// A pill-shaped action: radius 99, padding [9,16], a 12/600 label (§12.4).
///
/// A second button geometry beside [`crate::BorderedButton`], not a
/// replacement for it. The outlined button is a control on a surface that has
/// other content; this pill is the one thing on a surface that has none, which
/// is why it is filled and fully rounded.
#[derive(IntoElement)]
pub struct PillButton {
    id: ElementId,
    label: SharedString,
    variant: PillVariant,
    on_click: Option<ClickHandler>,
}

impl PillButton {
    /// The `accent` pill.
    pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: PillVariant::Primary,
            on_click: None,
        }
    }

    /// The `bg-sunken` pill under a hairline.
    pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            variant: PillVariant::Secondary,
            ..Self::primary(id, label)
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PillButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let primary = self.variant == PillVariant::Primary;

        // On `accent`, which is theme-independent, so its foreground has to be:
        // the dark label is the only one that reads on yellow in either
        // appearance. This is the rule the §11 chip already follows for the
        // same reason. On `bg-sunken`, which *is* themed, the themed
        // `text-primary` is what reads.
        let label_color = if primary {
            theme::Tokens::light().text_primary
        } else {
            tokens.text_primary
        };

        // The pill's own id, again, as the name a headless test finds its bounds
        // by. Derived rather than passed: `debug_bounds` matches a
        // `debug_selector` and never an element id, so a pill inside an
        // `EmptyState` — which is where every one of them lives — would
        // otherwise be unclickable in a test, and the alternative is a
        // test-only builder on a shipped widget.
        let selector = self.id.to_string();

        div()
            .id(self.id)
            .debug_selector(move || selector.clone())
            .flex_none()
            .px(px(16.))
            .py(px(9.))
            .rounded_full()
            .cursor_pointer()
            .type_scale(theme::TEXT_SMALL_STRONG)
            .text_color(label_color)
            .map(|this| {
                if primary {
                    this.bg(tokens.accent)
                } else {
                    this.bg(tokens.bg_sunken)
                        .border_1()
                        .border_color(tokens.border_hairline)
                }
            })
            .hover(|this| this.opacity(0.9))
            .child(self.label)
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
