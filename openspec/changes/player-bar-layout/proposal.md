## Why

The design file's `Board - Player States` redraws the bar from scratch, and what ships no longer
matches it in any dimension: the bar is one horizontal row of three zones with the progress track
buried inside the middle one (`player_view.rs:400-446`), where the design is a **vertical** stack —
a 50 px main row over a full-width 12 px progress row. The zones are 300/260 where the design says
325/240, the transport carries three controls where the design draws seven, the like heart sits in
NowPlaying where the design moves it into the transport beside `repeat`, and the guest state is a
notice pill that the design deletes outright. Every later player change — the seek-hover state, the
shuffle toggle, the dislike API — hangs off geometry that does not exist yet, so the geometry lands
first, on its own, with nothing behind the new glyphs.

## What Changes

- **The bar becomes a vertical frame.** `v_flex` at `h 70`, `radius-l`, `bg-player`, gap 2,
  padding `[4, 12, 2, 12]`: a `h 50` main row over a full-width `h 12` progress row. Today's
  `h_flex` with `px(space-m)` (`player_view.rs:406-411`) and today's progress-inside-transport
  nesting (`:620-728`) both go.
- **NowPlaying is 325 wide** with a **50×50** cover at `radius-m 8` (today 52 at `radius-s`,
  `player_view.rs:520-523`), a title at 14/600 in `text-on-dark`, an `ellipsis` 16 beside it that
  opens the app's existing track context menu for the loaded track, and a 12/normal artist line
  that truncates.
- **The transport carries seven controls** in a centred row, gap 6, each a 32×32 hit frame:
  `heart-off` 19, `shuffle` 18, `skip-back` 20, a **44 px** `accent` circle with a 19 px glyph
  (today 38/16, `player_view.rs:44`, `:663`), `skip-forward` 20, `repeat` 18, `heart` 18. Repeat
  **moves in** from the Output cluster and like **moves in** from NowPlaying.
- **Dislike and shuffle render but do nothing here.** Both are drawn at the design's size and tint
  and are wired by the changes that own their behaviour (`player-dislike`,
  `player-shuffle-mode`). This change ships no dislike request and no shuffle state.
- **Output is 240 wide, gap 11, right-aligned**: `mic-vocal` 18 (lyrics), `list-music` 18 (queue,
  the toggle it already is), `sliders-horizontal` 18 (sound settings), `volume-2` 19, and a
  **60×4** track filled `#FFFFFF33`. Lyrics and sound settings are **inert glyphs** — no handler,
  no id, no cursor, no hover, no tooltip, and not disabled-styled either.
- **The progress row is full-bleed and label-less.** A 3 px track at `#FFFFFF2E` spanning the bar's
  whole inner width, `accent` fill, click-to-seek with today's clamping unchanged. The inline
  elapsed/total labels the design disables are **not rendered**; `ui::format_duration`
  (`packages/ui/src/track_row.rs:347`) stays where it is for the hover popups `player-seek-hover`
  will draw.
- **BREAKING (user-visible): the guest notice pill is deleted.** The Output cluster renders in every
  session state. `notice_pill` (`player_view.rs:832-875`), `output_slot` (`:333-342`),
  `Player::sign_in` (`:138-146`), `SessionVm::playback_notice` (`session_vm.rs:115-120`), the whole
  `PlaybackNotice` type with its Russian copy and its nine tests (`model/playback.rs:6-77`,
  `:129-262`) and the four headless notice tests (`headless.rs:6451`, `:7131`, `:7148`, `:7178`)
  all go. The 30-second preview clamp is untouched — it lives in `PlayerVm::seekable_to`
  (`player_vm.rs:256-265`) off `SessionVm::record_playback_limit`, not off the notice. Sign-in stays
  reachable through the account menu (`features/account/account_menu.rs:356`).
- **A playback fault keeps its voice, in a new slot.** `fault_pill` (`player_view.rs:877-899`) is
  removed with the Output slot it shared; the fault message takes over the **artist line** instead,
  so the bar's geometry is identical whether or not playback failed and no failure goes silent.
- **One new glyph.** `sliders-horizontal`, hand-written as an inline filled path in
  `tools/icons/extract.py`. The design's `heart-off` and `mic-vocal` already ship as
  `AppIcon::Dislike` and `AppIcon::Artist` — `extract.py:47-63` records both mappings — so no
  lookalike is added beside them.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `player-bar`: every requirement about geometry, zone contents and the Output slot changes.
  MODIFIED: *Player bar renders the designed chrome*, *Now Playing shows the current track from the
  API model*, *Transport controls are present and interactive in every state*, *The empty state
  describes itself without reading as a failure*, *The progress row reports position without
  implying playback*, *Seeking is bounded by what the playback limit permits*, *The Output cluster
  owns repeat, volume and the queue*. REMOVED: *A playback notice replaces the Output cluster* and
  *Playback notices are Russian and derived, never hard-coded or error-worded* — the surface both
  requirements govern no longer exists. ADDED: *The bar names actions it does not yet perform*,
  *A track's own actions are reachable from the bar*, *A playback fault is stated without moving
  the bar*.
- `design-system` is **not** modified. The scale entry the 14/600 title needs already exists
  (`TEXT_STATE_TITLE`, `theme.rs:107`), and the one new glyph is added under the design's own name,
  which is exactly what *Every icon the design names resolves to exactly one embedded file*
  (`openspec/specs/design-system/spec.md:214`) already requires.
- `track-likes` is **not** modified. The heart moves 300 px to the right; what it commands, when it
  is absent and which state it reads are unchanged.
- `guest-mode` is **not** modified. Nothing in it is about the bar's pill: the preview clamp,
  the limit recording and the sign-in route are all where they were.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`, `tools/icons`. `packages/ymapi` and
`packages/audio` are **not** modified.

- `packages/desktop` — `features/player/player_view.rs` is rebuilt: new constants, a vertical root,
  `now_playing`/`transport`/`output_cluster` rewritten, `progress_row` extracted as its own
  function, `notice_pill`/`fault_pill`/`output_slot`/`Player::sign_in` deleted, `Player` gains a
  `MenuState` and a `FocusHandle` for the ellipsis menu. `model/playback.rs` loses `PlaybackNotice`
  and keeps `PlaybackFault`; `model/plural.rs` loses `seconds` if nothing else calls it (`plural`
  stays for `track_count.rs`). `viewmodel/session_vm.rs` loses `playback_notice`.
  `main.rs:293` gains the two arguments `Player::new` now needs. `headless.rs` loses four notice
  tests and gains the cases §4 of `tasks.md` names.
- `packages/ui` — `icon.rs` gains `AppIcon::SlidersHorizontal`; `assets/icons/sliders-horizontal.svg`
  is generated. `theme.rs` is read, not changed.
- `tools/icons/extract.py` — one `INLINE_ICONS` entry and the helper that draws it.

**Depends on** nothing unlanded. **Consumed by** `player-seek-hover` (which overrides this progress
row on hover), `player-shuffle-mode` (which wires the shuffle button this change draws) and
`player-dislike` (which wires the dislike button this change draws); all three name the geometry
and the glyphs fixed here.
