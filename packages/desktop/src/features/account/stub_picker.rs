use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, theme};

/// The locales the app will offer once the picker is wired up.
pub fn language_options() -> Vec<(SharedString, SharedString)> {
    vec![
        ("en".into(), "English".into()),
        ("ru".into(), "Русский".into()),
    ]
}

/// The themes the app will offer once the picker is wired up.
///
/// Light and Dark only. `ThemeMode` has exactly these two variants — there is no
/// system-follow mode — so offering a third option would promise something the
/// framework cannot deliver.
pub fn appearance_options() -> Vec<(SharedString, SharedString)> {
    vec![
        ("light".into(), "Light".into()),
        ("dark".into(), "Dark".into()),
    ]
}

type SelectHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A picker that opens, lists its options and applies none of them.
///
/// Deliberately provisional: the note says so in words, and the note is styled
/// as information rather than as a failure, because nothing here is broken.
#[derive(IntoElement)]
pub struct StubPicker {
    id: ElementId,
    options: Vec<(SharedString, SharedString)>,
    selected: SharedString,
    on_select: Option<SelectHandler>,
}

impl StubPicker {
    pub fn new(id: impl Into<ElementId>, options: Vec<(SharedString, SharedString)>) -> Self {
        let selected = options
            .first()
            .map(|(value, _)| value.clone())
            .unwrap_or_default();

        Self {
            id: id.into(),
            options,
            selected,
            on_select: None,
        }
    }

    pub fn selected(mut self, selected: impl Into<SharedString>) -> Self {
        self.selected = selected.into();
        self
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for StubPicker {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let selected = self.selected.clone();
        let on_select = self.on_select.clone();
        // Scoped to this picker: two pickers offering the same option value
        // would otherwise claim the same element id.
        let scope = match &self.id {
            ElementId::Name(name) => name.to_string(),
            other => format!("{other:?}"),
        };

        v_flex()
            .w_full()
            .gap(theme::SPACE_XXS)
            .pl(theme::SPACE_XL)
            .pr(theme::SPACE_XS)
            .pb(theme::SPACE_XS)
            .children(self.options.into_iter().map(move |(value, label)| {
                let is_selected = value == selected;
                let handler = on_select.clone();
                let chosen = value.clone();

                h_flex()
                    .id(ElementId::Name(format!("{scope}-{value}").into()))
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(theme::SPACE_XS)
                    .px(theme::SPACE_XS)
                    .py(theme::SPACE_XXS)
                    .rounded(theme::RADIUS_XS)
                    .cursor_pointer()
                    .hover(|this| this.bg(theme::hover_overlay()))
                    .child(div().child(label))
                    .child(
                        // A tick, or an equally sized gap, so the rows do not
                        // shift as the selection moves.
                        div().flex_none().size(px(14.)).when(is_selected, |this| {
                            this.child(
                                svg()
                                    .path(AppIcon::Check.path())
                                    .size(px(14.))
                                    .text_color(theme::text_primary()),
                            )
                        }),
                    )
                    .on_click(move |_: &ClickEvent, window, cx| {
                        if let Some(handler) = handler.as_ref() {
                            handler(&chosen, window, cx);
                        }
                    })
            }))
            .child(
                div()
                    .w_full()
                    .px(theme::SPACE_XS)
                    .pt(theme::SPACE_XXS)
                    .text_size(px(11.5))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(theme::text_provisional())
                    .child("Not applied yet."),
            )
    }
}
