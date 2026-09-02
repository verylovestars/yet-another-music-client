//! «Перемешать» — a permutation, without a random number generator.
//!
//! The workspace has no `rand` dependency, and one menu item is not a reason to
//! add a crate, a lockfile entry and a supply chain to a program that already
//! ships an audio decoder. What shuffle actually needs is far smaller than a
//! statistical library: an order the user cannot predict, produced once per
//! click and never reused. A 64-bit xorshift seeded from the clock is
//! indistinguishable from that at the scale of a playlist.
//!
//! It is deliberately *not* cryptographic and must never be used where that
//! matters. Nothing here does: the output is the order of somebody's tracks.

/// One step of Marsaglia's xorshift64. Full period over the non-zero state, and
/// the three shifts are his published triple — changing them changes the period
/// and there is no reason to.
///
/// A zero seed is the one state this generator cannot leave, so [`shuffled`]
/// substitutes a non-zero constant rather than silently returning the identity
/// permutation, which is exactly the failure a shuffle must not have.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// `items` in a shuffled order, driven by `seed`.
///
/// Fisher–Yates, walked from the end: every permutation is reachable and each
/// element is moved exactly once, which is the property that matters here —
/// naive "sort by a random key" loses it as soon as two keys collide.
///
/// The seed is a parameter rather than read from the clock inside, so the tests
/// can pin the result. Production passes [`seed_from_clock`].
#[must_use]
pub fn shuffled<T: Clone>(items: &[T], seed: u64) -> Vec<T> {
    let mut out = items.to_vec();
    // The generator's dead state. Any non-zero constant does; this one is the
    // 64-bit golden ratio, which is what most implementations reach for.
    let mut state = if seed == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        seed
    };

    for i in (1..out.len()).rev() {
        // Modulo bias exists and is irrelevant at these lengths: the bias is on
        // the order of `len / 2^64`, and a playlist is not 2^63 tracks long.
        let j = (next(&mut state) % (i as u64 + 1)) as usize;
        out.swap(i, j);
    }

    out
}

/// A seed from the wall clock's nanoseconds.
///
/// Not called by anything testable: two clicks in the same nanosecond would
/// shuffle alike, and there is no way to observe that in a test that does not
/// also make the test flaky. Kept beside [`shuffled`] so the only untestable
/// line in the feature is one line, in the open.
#[must_use]
pub fn seed_from_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos() as u64 ^ since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(count: u64) -> Vec<String> {
        (0..count).map(|id| id.to_string()).collect()
    }

    /// The property a shuffle exists to keep: it reorders, it does not edit.
    /// A permutation that drops a track silently shortens somebody's queue.
    #[test]
    fn every_item_survives_exactly_once() {
        let items = ids(50);

        let mut shuffled = shuffled(&items, 12_345);
        shuffled.sort();
        let mut original = items.clone();
        original.sort();

        assert_eq!(shuffled, original);
    }

    /// A zero seed is the xorshift's one dead state, so it is substituted rather
    /// than accepted.
    ///
    /// Asserted as *which* seed it becomes, not merely that the result differs
    /// from the input: an unguarded zero state makes `next` return zero forever,
    /// which still moves elements around — `swap(i, 0)` every step — and so an
    /// "it is not the identity" assertion passes while the shuffle has exactly
    /// one reachable permutation.
    #[test]
    fn a_zero_seed_is_substituted_rather_than_left_dead() {
        let items = ids(30);

        assert_eq!(
            shuffled(&items, 0),
            shuffled(&items, 0x9E37_79B9_7F4A_7C15),
            "a zero seed did not fall back to the substitute"
        );
        assert_ne!(shuffled(&items, 0), items, "the queue came back in order");
    }

    #[test]
    fn a_seed_gives_the_same_order_twice() {
        let items = ids(30);

        assert_eq!(shuffled(&items, 7), shuffled(&items, 7));
    }

    #[test]
    fn two_seeds_disagree() {
        let items = ids(30);

        assert_ne!(shuffled(&items, 7), shuffled(&items, 8));
    }

    /// Called on whatever the entity turned out to hold, including nothing.
    #[test]
    fn an_empty_or_single_queue_is_not_a_panic() {
        assert!(shuffled::<String>(&[], 3).is_empty());
        assert_eq!(shuffled(&ids(1), 3), ids(1));
    }
}
