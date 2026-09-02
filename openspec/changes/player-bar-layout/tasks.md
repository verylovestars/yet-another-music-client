## 1. `packages/ui` + `tools/icons` — the one new glyph

- [x] 1.1 Add a `sliders-horizontal` entry to `INLINE_ICONS` in `tools/icons/extract.py`
      (`:374-400`), drawn on the 16 grid as three horizontal round-capped bars with a filled knob on
      each, **each bar broken either side of its knob** so no subpath overlaps another (the trap
      `cross()` at `:234` and `cloud()` at `:311` document). Run `python3 tools/icons/extract.py`
      and verify `packages/ui/assets/icons/sliders-horizontal.svg` is a single filled path, that a
      second run leaves `git status` clean, and that no other icon file changed.
- [x] 1.2 Add `AppIcon::SlidersHorizontal` in the three places `packages/ui/src/icon.rs`'s tests
      require — the enum, `ALL`, and `path()` → `"icons/sliders-horizontal.svg"`. Verify
      `cargo test -p ui` (`every_icon_resolves_to_an_embedded_file`, `no_two_icons_share_a_file`,
      `every_embedded_file_has_a_name` all green).
- [x] 1.3 Confirm **no** `heart-off` or `mic-vocal` file is added: the bar uses the existing
      `AppIcon::Dislike` (`dislike.svg`, the sprite's crossed-out heart) and `AppIcon::Artist`
      (`artist.svg`, the microphone), both recorded as the design's Lucide names at
      `tools/icons/extract.py:47-63`. Verify by `ls packages/ui/assets/icons` — the directory gains
      exactly one file — and by `cargo test -p ui`, whose `no_two_icons_share_a_file` would catch a
      duplicate glyph.

## 2. `packages/desktop` — retire the notice

- [x] 2.1 Delete `notice_pill` (`features/player/player_view.rs:832-875`), `fault_pill`
      (`:877-899`), `OutputSlot` and `output_slot` (`:325-342`), and `Player::sign_in`
      (`:138-146`), plus the `PlaybackNotice` import at `:15`. Verify `cargo check -p desktop`
      names the call sites that must move (they are handled in §3).
- [x] 2.2 Delete `SessionVm::playback_notice` (`viewmodel/session_vm.rs:115-120`) and the
      `PlaybackNotice` type with its `for_limit` / `for_session` constructors and all nine of its
      unit tests (`model/playback.rs:6-77`, `:129-262`); keep `PlaybackFault` and its `message()`
      and `from_audio` untouched. Remove `model/plural.rs`'s `seconds` and its tests **only if**
      `grep -rn "seconds(" packages/desktop/src` shows no remaining caller; `plural` itself stays
      for `model/track_count.rs`. Verify `cargo test -p desktop` and
      `cargo clippy -p desktop --all-targets` report no dead code.
- [x] 2.3 Delete the four headless notice tests — `a_fault_outranks_a_preview_notice`
      (`headless.rs:6451`), `the_notice_pill_replaces_the_output_cluster` (`:7131`),
      `a_signed_in_notice_offers_no_sign_in` (`:7148`) and `signing_in_returns_the_output_cluster`
      (`:7178`) — and any remaining `playback_notice()` assertions elsewhere in that file
      (`:3059`, `:3074`, `:5271`, `:6459`, `:7140`, `:9634`), rewriting each host test to assert
      only what it was really about. Verify `cargo test -p desktop` green and
      `grep -rn "PlaybackNotice\|playback_notice\|Гостям доступно" packages/` returns nothing.
- [x] 2.4 Confirm the guest clamp survived the deletion: `SessionVm::record_playback_limit`
      (`session_vm.rs:325`) and `PlayerVm::seekable_to` (`player_vm.rs:256-265`) are unchanged.
      Verify by the existing preview-seek headless case still passing under
      `cargo test -p desktop seek`.

## 3. `packages/desktop` — the frame

- [x] 3.1 Replace the bar's zone and geometry constants in `player_view.rs:34-45`:
      `NOW_PLAYING_WIDTH` 325, `OUTPUT_WIDTH` 240, `MAIN_ROW_HEIGHT` 50, `PROGRESS_ROW_HEIGHT` 12,
      `COVER` 50, `PLAY_BUTTON` 44, `HIT_TARGET` 32, `PROGRESS_TRACK_HEIGHT` 3,
      `VOLUME_TRACK_HEIGHT` 4, `VOLUME_WIDTH` 60, keeping `TRACK_RADIUS` 2. Verify
      `cargo check -p desktop`.
- [x] 3.2 Rebuild `Render for Player` (`:400-446`) as a `v_flex` at `PLAYER_BAR_HEIGHT` with gap 2
      and padding `[4, 12, 2, 12]`, holding the 50 px main row (`now_playing`, `transport`,
      `output_cluster`, gap `space-m`) and a new full-width `progress_row`. The queue panel stays
      the last child of the outer wrapper. Verify `cargo run -p desktop` shows the bar 70 tall with
      the progress track running edge to edge inside the 12 px padding.
- [x] 3.3 Give `filled_track` (`:199-238`) a `height: Pixels` parameter and update both call sites
      (progress 3 / `#FFFFFF2E`, volume 4 / `#FFFFFF33`). Verify `cargo check -p desktop` and that
      the bounds-recording `canvas` is untouched.
- [x] 3.4 Extract `progress_row(progress, bounds, tokens, cx)`: `h_flex` full width, `h 12`, items
      centred, one child — the 3 px track — carrying today's `on_mouse_down` seek handler and
      `fraction_at` mapping verbatim, and **no** elapsed or total label. Verify
      `cargo clippy -p desktop --all-targets` clean and that `ui::format_duration` is no longer
      imported by `player_view.rs` unless the queue panel still needs it.

## 4. `packages/desktop` — the zones

- [x] 4.1 Rewrite `now_playing` (`:480-618`): 50×50 cover at `RADIUS_M`, `v_flex` gap 2, a title row
      (`h_flex` gap 3) with the title at `theme::TEXT_STATE_TITLE` (14/600, `theme.rs:107`) and the
      `ellipsis` 16, and the artist line at `TEXT_SMALL` in `text-on-dark-dim` that truncates. The
      heart is **removed** from this zone. Verify `cargo check -p desktop`.
- [x] 4.2 Add `pub(crate) fn secondary_line(artist: Option<&str>, fault: Option<PlaybackFault>)`
      returning the fault message, else the artists, else `EMPTY_ARTIST`, and render the artist line
      from it. Unit-test all three branches plus fault-wins-over-artists in `headless.rs` with no
      window. Verify `cargo test -p desktop secondary_line`.
- [x] 4.3 Rewrite `transport` (`:620-728`) as one centred `h_flex` gap 6 of seven 32×32 frames in
      the spec's order, with the 44 px `accent` play circle carrying a 19 px glyph at the pinned
      `theme::Tokens::light().text_primary`. Dislike (`AppIcon::Dislike` 19) and shuffle
      (`AppIcon::Shuffle` 18) are drawn as bare tinted `svg()` inside their frames — no id, no
      handler, no cursor, no hover. Previous, next, play and repeat keep today's listeners; repeat
      moves here from `output_cluster`. Verify `cargo run -p desktop`: all seven glyphs render and
      the four wired ones still act.
- [x] 4.4 Move the like control into the transport as its last child at 18 px, still built from
      `like_control` (`:302-331`) and still carrying its `#[cfg(test)] debug_selector("player-like")`.
      Render dislike under exactly the same `LikeControl::Present` condition, so the two appear and
      disappear together and the play button stays centred. Verify `cargo test -p desktop like`.
- [x] 4.5 Rewrite `output_cluster` (`:729-830`): `w 240`, `justify_end`, gap 11 —
      `AppIcon::Artist` 18 and `AppIcon::SlidersHorizontal` 18 as bare inert `svg()`s,
      `AppIcon::ListMusic` 18 keeping its `toggle_queue` listener, `AppIcon::Volume2` 19 in
      `text-on-dark`, and the 60×4 track with today's press/drag/`on_mouse_up_out` handlers
      unchanged. Verify `cargo run -p desktop`: volume drag works, the queue panel still toggles,
      and clicking lyrics or sound settings does nothing at all.

## 5. `packages/desktop` — the `⋯` menu

- [x] 5.1 Give `Player` a `menu: MenuState` (`views/track_menu.rs:67`) and a `menu_focus:
      FocusHandle`, and change `Player::new` to take an `Entity<AppVm>` and `cx`; update the one
      call site (`main.rs:293`), where both are already in scope. **No `&mut Window`** — the focus
      handle comes from the context, and the window reaches `MenuState` through the trigger's own
      click handler (design §7). Verify `cargo check -p desktop`.
- [x] 5.2 Wire the `ellipsis` to `ui::ContextMenu` (`packages/ui/src/context_menu.rs:152`) over
      `track_menu_items(row_id, track, TrackMenuContext { likeable, player, app: Some(&app) })`,
      following `views/search.rs:778-806`: `.corner(Corner::BottomRight)` so it opens upward,
      `.focus(..)`, `.on_dismiss(..)`, `.on_activate(..)`, and the trigger toggling through
      `MenuState`. Draw no `ellipsis` when no track is loaded. Verify `cargo run -p desktop`: the
      menu opens above the bar, Escape and an outside press close it, and a second press on the
      `⋯` closes rather than reopens.

## 6. Headless tests

- [x] 6.1 Against `wired_player` (`headless.rs:344`): `the_bar_draws_the_output_cluster_for_a_guest`
      — an anonymous session with a `Preview` limit recorded still paints the volume track and the
      queue button, and `cx.debug_bounds("playback-constraint")` is `None`.
- [x] 6.2 `a_fault_takes_the_artist_line_and_moves_nothing` — load a track the fake backend fails,
      then assert `secondary_line` returns the fault's message and that the queue button's painted
      bounds are unchanged from the non-faulted frame.
- [x] 6.3 `the_transport_holds_the_like_control` — with an authenticated session and a loaded liked
      track, `cx.debug_bounds("player-like")` is inside the transport's horizontal span, not
      NowPlaying's; and with an anonymous session it is `None` together with the dislike glyph.
- [x] 6.4 `the_bar_menu_opens_for_the_loaded_track` — pressing the `⋯` opens the popup
      (`{id}-popup` debug selector), its items are `track_menu_items`' for the loaded id, and with
      no track loaded no trigger is painted.
- [x] 6.5 `an_inert_glyph_does_nothing` — clicking where lyrics and sound settings are painted
      changes no ViewModel state and opens no surface; assert too that neither is a stateful
      element (no `debug_bounds` id is registered for them).
- [x] 6.6 `seeking_still_clamps_to_the_preview_window` — the existing preview-clamp case retargeted
      at the full-width progress track, proving the geometry change did not change the clamp.

## 7. Verification

- [ ] 7.1 `cargo run -p desktop` and check the four boards by eye at the design's sizes: playing,
      idle (`Ничего не играет`, zero fill, no `⋯`/like/dislike), guest (identical to playing, no
      pill) and a forced fault (artist line carries the message, nothing moves).
- [x] 7.2 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.
