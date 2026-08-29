## 1. The album and playlist screen

- [x] 1.1 `Playlist::row` takes the liked flag and whether the control is offerable; when it is not, the row carries `TrailingControl::Absent`. Verify `cargo check -p desktop`.
- [x] 1.2 `Playlist::like_state` reads the liked set and the session once per frame, outside the per-row builder. Verify by reading the call site back and finding no global read inside `range.map`.
- [x] 1.3 `Playlist::ensure_likes_loaded` mirrors `Search::ensure_likes_loaded` — `Idle`-only, authenticated-only, through `cx.defer`. Verify a session restored before the view existed still resolves the hearts.
- [x] 1.4 Three headless tests driving the rendered row through its `debug_selector`: anonymous absence, the heart not starting the track, and the like landing in the shared set. Verify each fails with its wiring line deleted.

## 2. The queue panel

- [x] 2.1 `queue_panel` takes the liked set and the offerable flag from `Player::render`, which already reads both. Verify no per-row global read.
- [x] 2.2 Rows carry the liked glyph and route their click to `LikesVm::toggle`; the click does not skip to that track. Verify by headless test.
- [x] 2.3 The comment claiming nothing in the panel can be liked is replaced with what is true. Verify by reading it back.
- [x] 2.4 The panel still requests no covers. Verify `grep '\.cover(' packages/desktop/src/features/player/player_view.rs` finds nothing.
- [x] 2.5 Three headless tests: the heart reads and writes the shared set, anonymous absence, and a failed set drawing nothing. Verify each fails with its wiring removed.

## 3. Verification

- [x] 3.1 `cargo test --workspace` passes — 344 desktop, 36 ui, 85 ymapi — and `cargo clippy --workspace --all-targets` is clean.
- [x] 3.2 **Observed, signed in.** Searching `yung lean robotboy` shows the track with a filled red heart; opening its album shows the same track with a filled red heart in the album's row, which is the defect this change fixes; the player bar agrees while it plays.
