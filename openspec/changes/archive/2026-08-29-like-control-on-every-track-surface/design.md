## Context

Three surfaces were wired when `track-likes` landed. Two more have appeared since, both building
`TrackRow`s from real tracks, and both were drawing the default outlined heart with no handler.

## Decisions

**1. One rule, stated by what a surface holds rather than by a list of screens.** The old wording
enumerated three screens, so every screen added later was outside it by default — which is exactly
how the album screen shipped with a dead heart. The rule now keys on the row carrying a service
track id, which a new screen satisfies or does not without anyone remembering to amend a list.

**2. The queue panel is included.** Its rows are the same `TrackSummary` values the search results
carry. The original exclusion was about scope, not about the panel, and leaving it out now means a
user looking at a queue of liked tracks sees no hearts on any of them.

**3. Both surfaces read the set once per frame.** `Playlist::row` runs per visible row inside a
virtual list, and `queue_panel` maps the whole queue, so a per-row `LikesVm::global(cx).read(cx)`
would be a borrow per row. The read is hoisted the way `Search::windowed_results` hoists it. The
player bar already reads both values for its own heart, so the queue panel adds none.

**4. Absence stays the answer for a control that cannot act.** Anonymous, unloaded, loading or
failed set — `TrailingControl::Absent`, no glyph and no gap. That is the rule the earlier fixes
established and neither surface gets an exception.

**5. Home's placeholder rows keep their inert heart.** They carry no service track id, so there is
nothing for a control to be about. This is the same carve-out `home-feed` already records.

## Risks

The glyph itself — filled versus outlined — is still not assertable headlessly: `TrackRow` paints
one `debug_selector` for both states, so the tests pin the control's presence and its click, not
its colour. The two states are pinned in `packages/ui/src/track_row.rs`'s own unit tests instead.
