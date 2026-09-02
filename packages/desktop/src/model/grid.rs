//! The arithmetic of a card grid: how many cards fit across, and how the
//! ordered ids partition into rows.
//!
//! Framework free, like everything else here — no `App`, no `Window`, no
//! `Context` — because the column count is an *input* to building the frame's
//! element tree. GPUI resolves width during layout, which is after the tree has
//! been built, so there is no measured width to read and no callback to read it
//! from: the grid derives its available width from the viewport and the shell's
//! declared chrome (`crate::SHELL_CHROME_WIDTH`) and does the rest here, where
//! it is testable with no window at all.
//!
//! `Pixels` is a plain newtype over `f32` in `gpui`, but taking it here would
//! drag the framework into the one module that must not have it, so the two
//! functions take `f32` and the view converts at the call site.

/// How many cards of `card` width fit across `available`, separated by `gap`.
///
/// The last card needs no gap after it, so `n` cards occupy
/// `n * card + (n - 1) * gap` — which rearranges to
/// `n = (available + gap) / (card + gap)`.
///
/// **Never below one.** A window narrow enough to fit no card is not a state
/// worth its own rendering: one card that overflows the body's right inset is a
/// far better answer than a division that yields zero and a grid with no rows at
/// all. That clamp is also what makes a wrong `SHELL_CHROME_WIDTH` degrade to a
/// narrow grid rather than to a panic.
#[must_use]
pub fn columns(available: f32, card: f32, gap: f32) -> usize {
    // A non-positive card width would divide by zero or go negative; both are
    // programming errors, and both answer one column here rather than
    // propagating.
    if card <= 0. {
        return 1;
    }

    let fitting = ((available + gap) / (card + gap)).floor();

    if fitting < 1. || !fitting.is_finite() {
        return 1;
    }

    fitting as usize
}

/// How many rows `count` items occupy at `columns` per row.
///
/// The last row is short rather than padded: a partial row of cards is what the
/// design draws, and a padded one would put empty cells where the eye reads
/// content.
#[must_use]
pub fn rows(count: usize, columns: usize) -> usize {
    let columns = columns.max(1);

    count.div_ceil(columns)
}

/// The items of one row, by row index — the slice the grid's windowed builder
/// asks for when the list hands it an item range.
///
/// A slice of the caller's own list rather than a partition allocated up front:
/// the whole point of windowing is that a frame touches only the rows in view,
/// so materialising every row would undo it. An index past the end answers an
/// empty slice rather than panicking, because a windowed list can ask about a
/// range built from the previous frame's row count.
#[must_use]
pub fn row<T>(items: &[T], row: usize, columns: usize) -> &[T] {
    let columns = columns.max(1);
    let start = row.saturating_mul(columns);

    if start >= items.len() {
        return &[];
    }

    let end = start.saturating_add(columns).min(items.len());

    &items[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The designed body width at the designed window: 1100 less the shell's
    /// chrome is 957, and six 128-wide cards at 21 px gaps need 873 while seven
    /// need 1022.
    const DESIGNED_BODY: f32 = 957.;
    const CARD: f32 = 128.;
    const GAP: f32 = 21.;

    #[test]
    fn the_designed_body_width_holds_six_cards() {
        assert_eq!(columns(DESIGNED_BODY, CARD, GAP), 6);

        // Exactly six, either way: one pixel under seven cards' worth is still
        // six, and one pixel over is seven.
        let seven = 7. * CARD + 6. * GAP;
        assert_eq!(columns(seven - 1., CARD, GAP), 6);
        assert_eq!(columns(seven, CARD, GAP), 7);
    }

    /// A row must never be wider than the body, or the last card is clipped at
    /// the right edge.
    #[test]
    fn a_row_never_overflows_the_width_it_was_given() {
        for available in [200., 400., 617., 760., 957., 1400., 2400.] {
            let count = columns(available, CARD, GAP) as f32;
            let width = count * CARD + (count - 1.) * GAP;

            assert!(
                width <= available || count == 1.,
                "{count} cards is {width} wide in {available}"
            );
        }
    }

    /// Any width answers at least one column, including the degenerate ones a
    /// first frame or a bad chrome constant can produce.
    #[test]
    fn there_is_always_at_least_one_column() {
        for available in [-500., 0., 1., 50., 127.] {
            assert_eq!(columns(available, CARD, GAP), 1, "at {available}");
        }

        assert_eq!(columns(DESIGNED_BODY, 0., GAP), 1);
        assert_eq!(columns(f32::NAN, CARD, GAP), 1);
    }

    /// The `Плейлисты` grid's own boundary, at the same card the albums grid
    /// uses: four cards occupy 575, a fifth needs 724, and 723 is still four.
    #[test]
    fn the_column_count_is_what_fits_with_the_gaps_between() {
        assert_eq!(columns(575., CARD, GAP), 4);
        assert_eq!(columns(723., CARD, GAP), 4);
        assert_eq!(columns(724., CARD, GAP), 5);
    }

    /// The minimum window still draws a usable grid rather than one column.
    #[test]
    fn the_minimum_window_keeps_several_columns() {
        // 760 less the shell's chrome.
        assert_eq!(columns(617., CARD, GAP), 4);
    }

    /// The `Артисты` card is wider than the album's, and the design draws six
    /// of *those* across the same body — so the same arithmetic is checked at
    /// the other card the Collection's grids use.
    const ARTIST_CARD: f32 = 142.;

    #[test]
    fn the_designed_body_width_holds_the_designs_six_artists() {
        assert_eq!(columns(DESIGNED_BODY, ARTIST_CARD, GAP), 6);

        assert_eq!(
            6. * ARTIST_CARD + 5. * GAP,
            DESIGNED_BODY,
            "six artist cards no longer fill the design's body exactly"
        );
        // A seventh needs a wider body than the design's, which is what makes
        // six the answer rather than an undercount.
        assert_eq!(
            columns(7. * ARTIST_CARD + 6. * GAP, ARTIST_CARD, GAP),
            7,
            "seven cards no longer fit the width seven cards occupy"
        );
    }

    /// The boundary is exact on both sides, at the artist card's own metrics:
    /// the width that fits `n` cards gives `n`, and one pixel less gives
    /// `n - 1`.
    #[test]
    fn the_artist_column_count_changes_exactly_where_a_card_stops_fitting() {
        assert_eq!(columns(957., ARTIST_CARD, GAP), 6);
        assert_eq!(columns(956., ARTIST_CARD, GAP), 5);
        assert_eq!(columns(1120., ARTIST_CARD, GAP), 7);
        assert_eq!(columns(1119., ARTIST_CARD, GAP), 6);
    }

    /// The minimum window narrows the artist grid to three, and never below
    /// one however narrow the window or the card.
    #[test]
    fn the_minimum_window_narrows_the_artist_grid_to_three() {
        assert_eq!(columns(617., ARTIST_CARD, GAP), 3);
        assert_eq!(columns(100., ARTIST_CARD, GAP), 1);
        assert_eq!(columns(-40., ARTIST_CARD, GAP), 1);
    }

    #[test]
    fn the_last_row_is_short_rather_than_padded() {
        assert_eq!(rows(0, 6), 0);
        assert_eq!(rows(1, 6), 1);
        assert_eq!(rows(6, 6), 1);
        assert_eq!(rows(7, 6), 2);
        assert_eq!(rows(12, 6), 2);
        assert_eq!(rows(13, 6), 3);

        // A column count of zero cannot divide, and answers as one column would.
        assert_eq!(rows(5, 0), 5);
    }

    /// Every id lands in exactly one row, in order, with none dropped and none
    /// drawn twice — the property the whole partition exists for.
    #[test]
    fn the_ids_are_partitioned_in_order_with_none_lost() {
        let ids: Vec<u64> = (0..17).collect();

        for columns in 1..=8 {
            let mut seen = Vec::new();

            for index in 0..rows(ids.len(), columns) {
                let slice = row(&ids, index, columns);

                assert!(!slice.is_empty(), "row {index} of {columns} is empty");
                assert!(
                    slice.len() <= columns,
                    "row {index} holds more than {columns} cards"
                );
                seen.extend_from_slice(slice);
            }

            assert_eq!(seen, ids, "at {columns} columns the order or the set moved");
        }
    }

    /// A windowed list can ask about a range built from the previous frame's
    /// row count, so a row past the end is an empty slice and not a panic.
    #[test]
    fn a_row_past_the_end_is_empty() {
        let ids = [1_u64, 2, 3];

        assert_eq!(row(&ids, 1, 6), &[] as &[u64]);
        assert_eq!(row(&ids, 900, 6), &[] as &[u64]);
        assert_eq!(row(&[] as &[u64], 0, 6), &[] as &[u64]);
        assert_eq!(row(&ids, 0, 6), &ids);
    }
}
