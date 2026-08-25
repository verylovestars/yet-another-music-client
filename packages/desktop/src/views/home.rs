use gpui::{Context, IntoElement, Render, Styled, Window, div};

pub struct Home;

impl Render for Home {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}
