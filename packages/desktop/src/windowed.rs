//! What every windowed list in the app needs and none of them own alone.
//!
//! Three surfaces window their rows — Collection's library, search's results
//! and the player bar's queue panel — and each of them needs the same two
//! things from `v_virtual_list`, which supplies neither:
//!
//! * a `Vec<Size<Pixels>>` with one entry per item, rebuilt only when the
//!   shape it describes moves ([`ItemSizes`]);
//! * a rule for when the visible range has reached the end of what is loaded,
//!   so the next page is asked for ([`reached_end`]).
//!
//! Both were written out three times, and both are the kind of thing that
//! regresses in one copy and not the others. What is *not* here is the item
//! builder: the three lists read different ViewModels and build different
//! items, and a generic over that would cost more than it saves.
//!
//! **Not observable state.** An [`ItemSizes`] is a memo a view keeps beside its
//! list: nothing but the list reads it, and changing it cannot change what
//! anything else renders — which is why a `render` body may refresh it.

use std::ops::Range;
use std::rc::Rc;

use gpui::{Pixels, Size, px, size};

/// A windowed list's per-item sizes, and the shape they were built for.
///
/// `v_virtual_list` takes one `Size` per item and derives its item count from
/// the vector's length, so the vector *is* the list's structure. Rebuilding it
/// in `render` would be an item-count-sized allocation every frame — at
/// search's reachable ceiling, two thousand of them — so it is memoised on
/// every input that decides it. Keeping those inputs beside the vector is what
/// makes the memo checkable.
#[derive(Default)]
pub(crate) struct ItemSizes {
    /// Whether `sizes` describes anything at all. Tracked separately from
    /// `sizes.is_empty()`, because a list with no rows and no extras is a
    /// legitimate shape whose vector is empty — and treating it as "not built
    /// yet" would rebuild it on every frame of exactly the state that has the
    /// least to gain from a memo.
    built: bool,
    leading: Vec<Pixels>,
    rows: usize,
    row: Pixels,
    trailing: Vec<Pixels>,
    sizes: Rc<Vec<Size<Pixels>>>,
}

impl ItemSizes {
    /// Sizes for `leading` fixed items, then `rows` items of height `row`, then
    /// `trailing` fixed items — sharing the previous allocation when none of
    /// those has moved.
    ///
    /// The extras are given as heights rather than as flags, so a caller whose
    /// header grows with a notice line keys the memo on the height it actually
    /// laid out rather than on the flags it derived that height from. Passing
    /// an empty slice for either end is the ordinary case for a list that is
    /// nothing but rows.
    ///
    /// Every width is `0` and deliberately so: `v_virtual_list` lays each item
    /// out at the list's own width and reads only the height from this vector.
    pub(crate) fn get(
        &mut self,
        leading: &[Pixels],
        rows: usize,
        row: Pixels,
        trailing: &[Pixels],
    ) -> Rc<Vec<Size<Pixels>>> {
        if self.built
            && self.rows == rows
            && self.row == row
            && self.leading == leading
            && self.trailing == trailing
        {
            return Rc::clone(&self.sizes);
        }

        let mut sizes = Vec::with_capacity(leading.len() + rows + trailing.len());
        sizes.extend(leading.iter().map(|height| size(px(0.), *height)));
        sizes.extend(std::iter::repeat_n(size(px(0.), row), rows));
        sizes.extend(trailing.iter().map(|height| size(px(0.), *height)));

        self.built = true;
        self.leading = leading.to_vec();
        self.rows = rows;
        self.row = row;
        self.trailing = trailing.to_vec();
        self.sizes = Rc::new(sizes);

        Rc::clone(&self.sizes)
    }
}

/// Whether a visible `range` has come within one screenful of the end of
/// `items`, which is a windowed list's paging trigger.
///
/// The visible range is what the windowing element already computes, for every
/// way of scrolling — a wheel notch, a trackpad flick, a keyboard, and a
/// scrollbar drag, which emits no wheel event at all and is why a wheel
/// listener is not enough. Expressed in items rather than pixels, so no margin
/// constant needs tuning: one more screenful ahead is one more `range.len()`.
pub(crate) fn reached_end(range: &Range<usize>, items: usize) -> bool {
    range.end + range.len() >= items
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The memo hands back the same allocation while the shape holds, and a new
    /// one as soon as any input moves. This is the whole point of it: without
    /// it a windowed list allocates one `Size` per item on every frame.
    #[test]
    fn the_size_vector_is_shared_until_its_shape_moves() {
        let mut memo = ItemSizes::default();
        let row = px(54.);

        let first = memo.get(&[px(100.)], 40, row, &[]);
        let again = memo.get(&[px(100.)], 40, row, &[]);
        assert!(
            Rc::ptr_eq(&first, &again),
            "an unchanged shape rebuilt the size vector"
        );

        for changed in [
            memo.get(&[px(120.)], 40, row, &[]),
            memo.get(&[px(120.)], 41, row, &[]),
            memo.get(&[px(120.)], 41, px(55.), &[]),
            memo.get(&[px(120.)], 41, px(55.), &[px(55.)]),
        ] {
            assert!(
                !Rc::ptr_eq(&first, &changed),
                "a moved shape handed back the previous size vector"
            );
        }
    }

    /// A list that is nothing but rows is a shape like any other, and an empty
    /// one is too: neither may rebuild every frame.
    #[test]
    fn a_list_with_no_extras_and_no_rows_is_still_memoised() {
        let mut memo = ItemSizes::default();

        let empty = memo.get(&[], 0, px(54.), &[]);
        assert!(empty.is_empty());
        assert!(
            Rc::ptr_eq(&empty, &memo.get(&[], 0, px(54.), &[])),
            "an empty list rebuilt its size vector"
        );

        let rows = memo.get(&[], 3, px(54.), &[]);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|size| size.height == px(54.)));
    }

    /// The extras land at the ends, in the order they were given, and the rows
    /// sit between them.
    #[test]
    fn the_extras_bracket_the_rows() {
        let mut memo = ItemSizes::default();

        let sizes = memo.get(&[px(84.)], 2, px(54.), &[px(55.)]);

        assert_eq!(sizes.len(), 4);
        assert_eq!(sizes[0].height, px(84.));
        assert_eq!(sizes[1].height, px(54.));
        assert_eq!(sizes[2].height, px(54.));
        assert_eq!(sizes[3].height, px(55.));
        assert!(
            sizes.iter().all(|size| size.width == px(0.)),
            "a width was declared, and the list would lay the item out at it"
        );
    }

    /// The paging trigger fires one screenful before the end and not at it: a
    /// list that only asked once the last item was visible would show the gap
    /// it exists to prevent.
    #[test]
    fn the_paging_trigger_fires_a_screenful_early() {
        // Ten items loaded, a viewport of five.
        assert!(!reached_end(&(0..5), 20));
        assert!(!reached_end(&(5..10), 20));
        assert!(reached_end(&(10..15), 20));
        assert!(reached_end(&(15..20), 20));
    }
}
