use gpui::{Styled, relative};

/// GPUI ships `flex_1` and `flex_grow` (both grow by 1) but no `flex: <n>`.
pub trait FlexExt: Styled + Sized {
    /// The CSS `flex: <n>` shorthand: grow by `n`, shrink by 1, zero basis.
    fn flex_n(mut self, grow: f32) -> Self {
        let style = self.style();
        style.flex_grow = Some(grow);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(relative(0.).into());
        self
    }
}

impl<E: Styled> FlexExt for E {}
