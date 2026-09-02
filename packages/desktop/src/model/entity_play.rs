/// What a surface asked to happen to an album or a playlist it has the tracks
/// for.
///
/// One value rather than three commands' worth of branching, because the three
/// share everything up to the last line: the same fetch, the same supersede
/// rule, the same failure notice. What differs is one call on the player, and
/// naming that difference here keeps it from being spelt three times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityPlay {
    /// The card's play control and the screen's play-all: every track, in the
    /// entity's own order, from the first.
    FromStart,
    /// «Перемешать»: the same tracks in an order the user did not choose,
    /// starting immediately.
    Shuffled,
    /// «Слушать далее»: queued after the current track, in order, starting
    /// nothing. The one disposition that leaves playback alone.
    Next,
}
