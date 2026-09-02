//! How a row of fixed-width cards is fitted to a width, and how an ordered list
//! of them is cut into rows.
//!
//! A grid is not a list. Windowing one means knowing the column count, and the
//! column count is a function of a width that nobody has measured at the moment
//! `v_virtual_list` must be handed its item sizes — GPUI resolves layout after
//! `render` returns. So the arithmetic is done ahead of the element tree, from
//! the viewport and the shell's declared chrome, and it lives here rather than
//! in a view so that it is checkable without one.
//!
//! Shared by the three Collection tabs that draw a grid — `Артисты`, `Альбомы`
//! and `Плейлисты` — which is why the card width and the gap are parameters
//! rather than the artist card's own constants.
//!
//! **The one `gpui` import in this module tree.** `model/` is otherwise
//! framework-free, and the rule behind that is testability: nothing here may
//! need an `App`, a `Window` or a `Context`. `Pixels` is a `Copy` newtype over
//! `f32` with no runtime behind it, and the tests below construct one in an
//! ordinary `cargo test`, so the rule that matters is kept. Taking `f32`
//! instead would only move the conversion to every call site and let a caller
//! pass a number that is not a length.

use gpui::Pixels;

/// How many `card`-wide columns fit in `available` at `gap` between them.
///
/// `n` columns occupy `n * card + (n - 1) * gap`, which is under `available`
/// exactly while `n <= (available + gap) / (card + gap)` — so the floor of that
/// quotient is the answer, with no loop and no accumulation.
///
/// Never fewer than one. That is not defensive padding: at the app's 760 px
/// minimum window the formula gives three, but a future narrower minimum must
/// degrade to a one-card row that overflows rather than to a division producing
/// zero rows and a grid that renders nothing at all.
#[must_use]
pub fn columns(available: Pixels, card: Pixels, gap: Pixels) -> usize {
    let available = f32::from(available);
    let card = f32::from(card);
    let gap = f32::from(gap);

    // A card with no width would divide by zero and a negative one is not a
    // length: both are a caller's defect, and the answer to either is the same
    // single column the formula's floor already guarantees.
    if card <= 0. {
        return 1;
    }

    let fitted = ((available + gap) / (card + gap)).floor();

    // `as usize` saturates at zero for a negative or NaN quotient, which a
    // negative `available` produces; `max(1)` is what turns that into the one
    // column the doc comment promises.
    (fitted.max(0.) as usize).max(1)
}

/// The ordered partition of `items` into rows of `columns`.
///
/// Order-preserving and total: every item appears exactly once, in the order it
/// was given, and the last row is short rather than padded — a grid pads with
/// nothing, and a `None` cell would be a card-shaped hole to render.
///
/// `columns` of zero yields no rows rather than looping forever. [`columns`]
/// cannot return zero, so that is unreachable through the intended path and is
/// handled here anyway because the parameter is a plain `usize` that a future
/// caller could compute some other way.
#[must_use]
pub fn rows<T: Clone>(items: &[T], columns: usize) -> Vec<Vec<T>> {
    if columns == 0 {
        return Vec::new();
    }

    items.chunks(columns).map(<[T]>::to_vec).collect()
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// The artist card's metrics, restated here so this module's tests do not
    /// depend on the `ui` crate's constants moving in step with them.
    const CARD: Pixels = px(142.);
    const GAP: Pixels = px(21.);

    /// The design draws six across, and six is not a number copied off the
    /// canvas: 1100 − 99 of shell chrome − 42 of body inset is 959, where six
    /// cards at `space-l` occupy 957 and seven would need 1120.
    #[test]
    fn the_designed_window_fits_the_designs_six_columns() {
        assert_eq!(columns(px(959.), CARD, GAP), 6);

        assert_eq!(
            6. * f32::from(CARD) + 5. * f32::from(GAP),
            957.,
            "six cards no longer fit the design's 959"
        );
        assert!(
            7. * f32::from(CARD) + 6. * f32::from(GAP) > 959.,
            "a seventh card would have fitted, so six is the wrong answer"
        );
    }

    /// The 760 px minimum window: 760 − 99 − 42 is 619, which holds three.
    #[test]
    fn the_minimum_window_narrows_the_grid_to_three() {
        assert_eq!(columns(px(619.), CARD, GAP), 3);
    }

    /// Narrower than one card still draws one, so a future minimum degrades to
    /// an overflowing row rather than to a grid with no rows in it.
    #[test]
    fn a_width_under_one_card_still_draws_one_column() {
        assert_eq!(columns(px(100.), CARD, GAP), 1);
        assert_eq!(columns(px(0.), CARD, GAP), 1);
        assert_eq!(columns(px(-40.), CARD, GAP), 1);
        assert_eq!(columns(px(959.), px(0.), GAP), 1);
    }

    /// The boundary is exact on both sides: the width that fits `n` cards
    /// exactly gives `n`, and one pixel less gives `n - 1`.
    #[test]
    fn the_column_count_changes_exactly_where_the_card_stops_fitting() {
        assert_eq!(columns(px(957.), CARD, GAP), 6);
        assert_eq!(columns(px(956.), CARD, GAP), 5);
        assert_eq!(columns(px(1120.), CARD, GAP), 7);
        assert_eq!(columns(px(1119.), CARD, GAP), 6);
    }

    /// Thirteen ids across six columns are 6 / 6 / 1 — and every id is present
    /// exactly once, which is the property a resize must not break.
    #[test]
    fn a_partition_keeps_every_id_once_and_in_order() {
        let ids: Vec<u64> = (1..=13).collect();

        let rows = rows(&ids, 6);

        assert_eq!(
            rows.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![6, 6, 1],
            "the last row was padded, or the partition dropped an id"
        );

        let flattened: Vec<u64> = rows.into_iter().flatten().collect();
        assert_eq!(flattened, ids, "an id was dropped, duplicated or reordered");
    }

    /// The same ids at every column count the app can reach are still the same
    /// ids: a re-partition after a resize may not lose or duplicate one.
    #[test]
    fn every_column_count_partitions_the_same_ids() {
        let ids: Vec<u64> = (1..=37).collect();

        for columns in 1..=8 {
            let rows = rows(&ids, columns);

            assert_eq!(
                rows.iter().flatten().copied().collect::<Vec<_>>(),
                ids,
                "{columns} columns changed the ids"
            );
            assert!(
                rows.iter().all(|row| row.len() <= columns),
                "{columns} columns produced an over-long row"
            );
            assert_eq!(rows.len(), ids.len().div_ceil(columns), "{columns}");
        }
    }

    /// No items is no rows, not one empty row: an empty row would be a
    /// card-height gap above an empty state.
    #[test]
    fn an_empty_list_has_no_rows() {
        assert!(rows(&Vec::<u64>::new(), 6).is_empty());
    }

    /// Zero columns terminates rather than looping, even though [`columns`]
    /// cannot produce it.
    #[test]
    fn zero_columns_yields_no_rows() {
        assert!(rows(&[1_u64, 2, 3], 0).is_empty());
    }
}
