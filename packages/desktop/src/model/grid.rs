//! How a row of fixed-width cards fills the width it is given.
//!
//! Pure, and in the model layer, because a windowed grid has to know its column
//! count *before* it builds a row — `v_virtual_list` takes one `Size` per item
//! and derives the item count from that vector, so the number of rows is an
//! input to the list rather than something the layout discovers. A rule that
//! lived inside `render` would be unreachable from an ordinary `cargo test`.
//!
//! Shared by the three Collection tabs that draw a grid; whichever lands first
//! adds it.

/// How many cards of width `card`, separated by `gap`, fit in `available`.
///
/// **Never zero.** A width narrower than one card still draws that card — it
/// overflows its column rather than the grid rendering nothing — because a
/// column count of zero would make the row count a division by zero and the
/// grid would vanish at exactly the moment the window is smallest.
///
/// Plain `f32` rather than `gpui::Pixels`, because this module may not import
/// `gpui` (AGENTS.md, "State layering"): that rule is what lets the tests below
/// run with no `App`, `Window` or `Context`, which is exactly what the
/// capability requires of this helper. Callers hand it `f32::from(pixels)`.
#[must_use]
pub fn columns(available: f32, card: f32, gap: f32) -> usize {
    if card <= 0. {
        return 1;
    }

    // n cards take n*card + (n-1)*gap, so solve for n and floor it. Written as
    // `(available + gap) / (card + gap)` because that is the same expression
    // with the trailing gap added to both sides, and it avoids a loop.
    let fitted = ((available + gap) / (card + gap)).floor();

    if fitted.is_finite() && fitted >= 1. {
        fitted as usize
    } else {
        1
    }
}

/// Deal `items` into rows of at most `columns` each, in order.
///
/// The windowing unit is a row, so this is what the list's items are. Order is
/// preserved exactly: the caller has already decided it, and a grid that
/// re-sorted here would silently disagree with the order its own spec states.
///
/// A `columns` of zero is treated as one, for the same reason [`columns`] never
/// returns zero: it is better to draw a single column than nothing at all.
#[must_use]
pub fn rows<T: Clone>(items: &[T], columns: usize) -> Vec<Vec<T>> {
    let columns = columns.max(1);

    items.chunks(columns).map(<[T]>::to_vec).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constructed with no `App`, no `Window` and no `Context` — which is the
    /// point of this module living in `model`.
    #[test]
    fn the_column_count_is_what_fits_with_the_gaps_between() {
        let card = 128.;
        let gap = 21.;

        // 4*128 + 3*21 = 575, and one more card would need 724.
        assert_eq!(columns(575., card, gap), 4);
        assert_eq!(columns(723., card, gap), 4);
        assert_eq!(columns(724., card, gap), 5);
    }

    /// A window narrower than one card still draws one. Zero columns would make
    /// the row count a division by zero and the grid would disappear exactly
    /// when the window is smallest.
    #[test]
    fn the_column_count_is_never_zero() {
        assert_eq!(columns(0., 128., 21.), 1);
        assert_eq!(columns(10., 128., 21.), 1);
        assert_eq!(columns(-500., 128., 21.), 1);
        assert_eq!(columns(500., 0., 21.), 1);
    }

    #[test]
    fn the_rows_are_the_items_in_order_at_the_given_width() {
        let items: Vec<usize> = (0..7).collect();

        assert_eq!(
            rows(&items, 3),
            vec![vec![0, 1, 2], vec![3, 4, 5], vec![6]],
            "the last row is short rather than padded, and nothing is re-sorted"
        );
    }

    #[test]
    fn no_items_is_no_rows_rather_than_one_empty_row() {
        assert!(rows::<usize>(&[], 4).is_empty());
    }

    /// The degenerate column count cannot panic: `chunks(0)` does.
    #[test]
    fn a_column_count_of_zero_is_treated_as_one() {
        assert_eq!(rows(&[1, 2], 0), vec![vec![1], vec![2]]);
    }
}
