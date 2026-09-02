//! Which of the three states the Collection Overview's Liked card takes, from
//! the width the card has.
//!
//! Framework free, like everything else here, and for the same reason
//! [`crate::model::grid`] is: the state is an *input* to building the element
//! tree. GPUI resolves width during layout, which is after `render` has
//! returned, so there is no measured width to branch on — the view derives the
//! card's width from the viewport and the shell's declared chrome
//! (`crate::body_content_width`) and the decision is made here, where it is
//! testable with no window at all.
//!
//! `Pixels` is a plain newtype over `f32` in `gpui`, but taking it here would
//! drag the framework into the one module that must not have it, so the input
//! is an `f32` and the view converts at the call site.

/// The narrowest card that still draws `Board - Liked Card Responsive States`'
/// wide state.
///
/// 959 rather than a round 960: the board's own wide screen draws the card at
/// **959** px, so a threshold of 960 would put the design's own drawing into the
/// medium state. The boundary is therefore the drawn width itself, inclusive.
pub const LIKED_CARD_WIDE_MIN: f32 = 959.;

/// The narrowest card that keeps a two-column preview and the 96 px cover. Below
/// it the card is one column of six rows.
pub const LIKED_CARD_MEDIUM_MIN: f32 = 560.;

/// The three states of the Liked card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikedCardLayout {
    /// One row: the info block, then the preview beside it.
    Wide,
    /// A column: the info block over a two-column preview.
    Medium,
    /// A column, a smaller cover and a smaller title: the info block over one
    /// column of six rows.
    Compact,
}

/// Which state a card `card_width` px wide takes.
///
/// A non-finite or negative width is the compact state rather than a panic: the
/// narrowest layout is the one that survives any width at all.
#[must_use]
pub fn liked_card_layout(card_width: f32) -> LikedCardLayout {
    if card_width >= LIKED_CARD_WIDE_MIN {
        LikedCardLayout::Wide
    } else if card_width >= LIKED_CARD_MEDIUM_MIN {
        LikedCardLayout::Medium
    } else {
        LikedCardLayout::Compact
    }
}

/// The title scale a state draws. Two rows of the type scale, named rather than
/// measured in pixels here, because the scale itself lives in `ui::theme` and
/// this module may not import it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikedCardTitle {
    /// The shipped hero scale, which the design draws at 24/700.
    Hero,
    /// 20/700, the board's compact title.
    Compact,
}

impl LikedCardLayout {
    /// The cover box, in pixels: 96 everywhere but the compact state, which
    /// draws 72.
    #[must_use]
    pub fn cover_size(self) -> f32 {
        match self {
            Self::Wide | Self::Medium => 96.,
            Self::Compact => 72.,
        }
    }

    /// The heart glyph inside the cover: 40, or 30 under the 72 px cover.
    #[must_use]
    pub fn glyph_size(self) -> f32 {
        match self {
            Self::Wide | Self::Medium => 40.,
            Self::Compact => 30.,
        }
    }

    /// The title scale. Only the compact state steps down.
    #[must_use]
    pub fn title(self) -> LikedCardTitle {
        match self {
            Self::Wide | Self::Medium => LikedCardTitle::Hero,
            Self::Compact => LikedCardTitle::Compact,
        }
    }

    /// How many preview columns the state draws. Two, until the card is too
    /// narrow for a 54 px row twice over.
    #[must_use]
    pub fn preview_columns(self) -> usize {
        match self {
            Self::Wide | Self::Medium => 2,
            Self::Compact => 1,
        }
    }

    /// Whether the info block and the preview sit on one row (wide) or stack.
    #[must_use]
    pub fn is_row(self) -> bool {
        matches!(self, Self::Wide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two boundaries, from both sides. The design's own wide drawing is
    /// 959 px across, so 959 must be wide and 958 must not be.
    #[test]
    fn the_boundaries_are_the_designs_own_widths() {
        assert_eq!(liked_card_layout(959.), LikedCardLayout::Wide);
        assert_eq!(liked_card_layout(958.), LikedCardLayout::Medium);
        assert_eq!(liked_card_layout(560.), LikedCardLayout::Medium);
        assert_eq!(liked_card_layout(559.), LikedCardLayout::Compact);
        assert_eq!(liked_card_layout(320.), LikedCardLayout::Compact);
    }

    /// A width no window produces is still a state, not a panic.
    #[test]
    fn a_degenerate_width_is_the_narrowest_state() {
        assert_eq!(liked_card_layout(0.), LikedCardLayout::Compact);
        assert_eq!(liked_card_layout(-100.), LikedCardLayout::Compact);
        assert_eq!(liked_card_layout(f32::NAN), LikedCardLayout::Compact);
        assert_eq!(liked_card_layout(f32::INFINITY), LikedCardLayout::Wide);
    }

    /// Only the compact state changes the cover, the glyph and the title, and it
    /// changes all three together.
    #[test]
    fn only_the_compact_state_resizes_the_info_block() {
        for layout in [LikedCardLayout::Wide, LikedCardLayout::Medium] {
            assert_eq!(layout.cover_size(), 96.);
            assert_eq!(layout.glyph_size(), 40.);
            assert_eq!(layout.title(), LikedCardTitle::Hero);
            assert_eq!(layout.preview_columns(), 2);
        }

        let compact = LikedCardLayout::Compact;
        assert_eq!(compact.cover_size(), 72.);
        assert_eq!(compact.glyph_size(), 30.);
        assert_eq!(compact.title(), LikedCardTitle::Compact);
        assert_eq!(compact.preview_columns(), 1);
    }

    /// Wide is the only state that keeps the preview beside the info block.
    #[test]
    fn only_the_wide_state_is_one_row() {
        assert!(LikedCardLayout::Wide.is_row());
        assert!(!LikedCardLayout::Medium.is_row());
        assert!(!LikedCardLayout::Compact.is_row());
    }
}
