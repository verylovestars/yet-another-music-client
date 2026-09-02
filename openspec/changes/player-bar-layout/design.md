## Context

The bar that ships is one `h_flex` — NowPlaying `w 300`, a `flex_1` transport, an Output slot
`w 260` — with the progress row nested *inside* the transport column so that it spans only the
middle zone (`player_view.rs:401-446`, `transport` at `:620-728`). The design's frame is the other
way round: a vertical stack whose second child is a full-bleed progress row, and whose first child
is the 50 px row of three zones. Nothing about that is a restyle; the tree changes shape.

What the design keeps is every mechanism already built. `filled_track` (`:199-238`) is the
no-stacking fill both tracks use, `fraction_at` (`:188-197`) maps a click onto recorded bounds,
`PlayerVm::seek_to` (`player_vm.rs:580-594`) clamps to `seekable_to` (`:256-265`), the volume drag
ends on a window-level mouse-up (`:812-830`), `like_control` (`:302-331`) answers whether a heart
exists at all, and `PlayerVm` owns repeat, volume, queue visibility and the queue itself. The
redesign moves these controls, resizes them and adds four glyphs beside them. It changes no command.

Three things the design draws are deliberately hollow here. Dislike and shuffle are drawn because
the bar looks wrong without them and wired by `player-dislike` and `player-shuffle-mode`; lyrics
and sound settings are drawn because the design draws them and are wired by nothing, because
nothing behind them exists in this app.

## Goals / Non-Goals

**Goals.** The frame, the zones, the sizes, the tints and the glyph set of `Board - Player States`,
exactly. The Output cluster in every session state. The like control moved into the transport with
its behaviour intact. The `⋯` opening the track menu the rest of the app already offers. One new
icon. The retirement of the notice pill, its strings and its tests.

**Non-Goals.** The seek-hover overrides — the 8 px track, the thumb and the two time popups —
which are `player-seek-hover`'s, and which is why the `m:ss` formatter is kept although this change
renders no time. A dislike request (`player-dislike`). A shuffle mode (`player-shuffle-mode`). A
lyrics surface or a sound-settings surface: no change proposes either, and this one draws their
glyphs without promising them. Any change to the queue panel, which the design does not draw
(it is this bar's existing extension) and which keeps the geometry it has.

## Decisions

### 1. The bar is a `v_flex`, and the progress row is its second child

`v_flex().h(PLAYER_BAR_HEIGHT).gap(px(2.)).pt(px(4.)).pb(px(2.)).px(px(12.))` with two children:
`h_flex().h(px(50.)).gap(space-m 14)` and the progress row `h(px(12.))`. The arithmetic closes
exactly — 4 + 50 + 2 + 12 + 2 = 70 — so `theme::PLAYER_BAR_HEIGHT` (`theme.rs:52`) and the shell's
mount (`main.rs:483-489`) are unchanged and the bar neither overflows nor leaves slack.

The padding is written as four literals rather than tokens: 4, 12 and 2 are not `space-*` values,
and *Numeric tokens are the design's whole pixel values* (`specs/design-system/spec.md:170`) tells
a surface needing a value no token carries to use the design's number rather than invent a token
between two existing ones. The 14 gap between the zones is `space-m` and stays a token.

The queue panel stays the last child of the outer `v_flex` that already wraps the bar
(`player_view.rs:446-470`): GPUI has no z-index, so paint order is the only mechanism, and the
panel must be painted after the bar it floats over.

### 2. The fault takes the artist line; the Output cluster is never replaced

Today the Output slot has three mutually exclusive occupants and `output_slot` (`:333-342`) ranks
them: fault, then notice, then cluster. The design has no pill of any kind and always draws the
cluster, so the ranking has nothing left to rank — and deleting the fault surface with it would
mean a stream that would not start says nothing at all, which is the one outcome none of the three
occupants was allowed to produce.

**Decision: the fault message replaces the artist string, in place.** Same 12/normal slot, same
`text-on-dark-dim` tint, same truncation, `PlaybackFault::message()` (`model/playback.rs:106-112`)
unchanged. The bar's geometry is then *identical* whether or not playback failed — no element
appears, disappears or resizes — which is what the brief asks for and what the pill could never
give, since it took a 260 px slot away from four controls.

`output_slot` and `fault_pill` are deleted and a pure function takes their place:

```rust
pub(crate) fn secondary_line(artist: Option<&str>, fault: Option<PlaybackFault>) -> &str
```

— the fault's message when there is one, the artists when there is a track, `EMPTY_ARTIST`
otherwise. Pure, like `like_control` and the old `output_slot` beside it, so the precedence is
assertable in an ordinary test with no window; and one function, so what is drawn and what is
checked cannot disagree.

*Alternative rejected — keep the fault as a pill somewhere else in the bar.* There is no room: the
main row is three fixed zones summing to the full width, and any pill takes width from the
transport, which is exactly the failure mode the notice pill had.

*Alternative rejected — drop the fault surface entirely.* `PlayerVm::fault()` would become state
nothing renders, and a silent failure is worse than a plain sentence in the line under the title.

### 3. The notice goes all the way down, not just out of the view

`SessionVm::playback_notice()` (`session_vm.rs:115-120`) has exactly one caller — the bar. With the
pill gone, leaving `PlaybackNotice` in the model would leave a Russian-copy generator, a plural
helper and nine tests that no rendered surface reads, and the next reader of `model/playback.rs`
would have to work out whether they were live. So `PlaybackNotice` (`model/playback.rs:6-77`) and
its tests (`:129-262`) go with it, as does `plural::seconds` if nothing else calls it (`plural`
itself stays — `model/track_count.rs:1`).

What emphatically stays: `SessionVm::record_playback_limit` (`:325-333`), the recorded
`playback_limit` and `PlayerVm::seekable_to`. The 30-second guest clamp is theirs, not the notice's;
a guest still cannot seek past the preview window and is still never told this is an error
(nothing is told to them at all now). Sign-in stays reachable from the account menu
(`features/account/account_menu.rs:356`), which is the route the brief names.

### 4. Inert glyphs are bare `svg()`, not `control()` with no handler

`control` (`:240-260`) builds a `Stateful<Div>` with an id, `cursor_pointer()` and a hover opacity
ramp. Lyrics and sound settings must have none of those: a pointer cursor over something that does
nothing is a promise the app breaks on click, and hover feedback is the same promise with a shorter
fuse. They are also **not** styled as disabled — a disabled control says "not now", and the truth is
"not implemented", which the user has no way to change.

So they are drawn as the design draws them, and as nothing else:
`svg().path(icon.path()).size(px(18.)).flex_none().text_color(tokens.text_on_dark_dim)` — the same
construction the volume glyph already uses (`:766-772`). No `.id()`, so there is no interactive
element at all; no listener; no tooltip. Dislike and shuffle are the same in *this* change, at the
design's own sizes (19 and 18), inside their 32×32 frames so that `player-dislike` and
`player-shuffle-mode` change one call site each and no geometry.

### 5. `filled_track` takes a height

The design gives the progress track 3 px and the volume track 4, so the single `TRACK_HEIGHT`
constant (`:40`) becomes a parameter: `filled_track(filled, height, fill, background, bounds)`.
Radius stays 2 for both. Nothing else about the helper changes — the fill is still a sized child
beside a `flex_1` remainder in an `h_flex`, because GPUI has no z-index to stack a fill over a
track with, and the bounds canvas above it is still what a click is mapped against.

The progress row's fills are the design's literals: track `#FFFFFF2E` (today `#FFFFFF26`), volume
track `#FFFFFF33` (today `#FFFFFF26`), volume fill `text-on-dark`, progress fill `accent`. They are
literals rather than tokens for the reason the bar's other literals are: this surface is dark in
both themes and a themed token would move under it.

### 6. Like moves into the transport, and its absence keeps the play button centred

`like_control` (`:302-331`) is unchanged — `Absent` for no track, an anonymous session, or a liked
set that is not loaded — and the heart it decides on is now the transport's **last** control while
dislike is its **first**. Both are drawn under the same condition, so they appear and disappear
together, and because they sit at opposite ends of the row, the row's centre — the play button —
does not move between the idle and the playing states. Nothing is reserved, dimmed or replaced in
their place; the row is simply shorter, which is the same rule the bar already applies to the
missing heart.

### 7. The `⋯` opens the app's existing track menu

`track_menu_items` (`views/track_menu.rs:242`) already builds the items for one track and
`ui::ContextMenu` (`packages/ui/src/context_menu.rs:152`) already renders a popup that takes focus,
dismisses on Escape or an outside press and closes after an action. Search wires exactly this pair
without a `TrackRow` doing anything special (`views/search.rs:778-806`), and the bar can do the
same: `Player` gains a `MenuState` (`track_menu.rs:67`) and a `FocusHandle`, so `Player::new` gains
an `Entity<AppVm>` and a `Context<Self>`, supplied at `main.rs:293` where both are in scope. Not a
`&mut Window`, unlike `Search::new` (`views/search.rs:202`): Search takes one because it builds an
`InputState`, and the focus handle this view needs comes from the context alone. The window reaches
the menu where it is actually used — the trigger's own click handler, which is where `MenuState`
moves focus.

`app: Some(&app_vm)` rather than Search's `None`: the shell owns the navigator, so the bar's menu
can offer `Перейти к альбому` for the track it is playing, which is the one surface where "where is
this from?" is asked with no list on screen to answer it.

The popup hangs from `Corner::BottomRight` (`context_menu.rs:186-190` defaults to `TopRight`) —
this trigger is at the bottom of the window, so a menu anchored below it would open off-screen.
The `⋯` is absent when no track is loaded, for the reason `ContextMenu::is_empty` records: a
trigger that opens nothing is the same defect as one that opens an empty popup.

The row id the menu opens under is the constant `player-bar`, not `player-{track.id}`. `MenuState`
keys the open menu by row, and the bar's row is the *bar*: with a track-keyed id, an auto-advance
under an open menu left `open` holding an id nothing rendered any more — the popup disappeared,
focus stayed parked on the bar's `menu_focus`, Escape had no popup to reach and the next press on
the `⋯` did not reopen it. A stable id makes the open menu follow the track the bar is playing,
which is the only track it could ever act on.

### 8. Two of the design's three "new" glyphs already ship

The design file was drawn with Lucide loaded, so it names `heart-off`, `mic-vocal` and
`sliders-horizontal`. `tools/icons/extract.py:47-63` already records the first two as decided
questions: `dislike_xxs` → `dislike.svg` is the sprite's crossed-out heart, extracted for the track
menu under the design's *other* name for the same glyph, and `artist_xxs` → `artist.svg` is
"a microphone, which is what the design asked for by naming `mic-vocal`". Adding Lucide lookalikes
beside them would put one glyph behind two names, which
`specs/design-system/spec.md:214` forbids outright. So the bar uses `AppIcon::Dislike` and
`AppIcon::Artist`, and this change adds **one** icon.

`sliders-horizontal` has no sprite equivalent (`settings_xxs` is the gear already extracted for the
Settings route, and the sheet carries no mixer), so it is written inline in `extract.py`'s
`INLINE_ICONS` (`:374-400`) like `house`, `user` and `sun-moon` before it. It is drawn as three
horizontal round-capped bars with a filled knob on each, and **each bar is broken either side of
its knob**: GPUI keeps only the alpha channel, so a stroked Lucide path rasterises to nothing and
must become a filled area, and a filled bar running *through* a filled knob is an overlap that
`evenodd` cancels into a hole — the same trap `cross()` and `cloud()` document at `extract.py:234`
and `:311`.

### 9. The times are not rendered, and the formatter stays

The design disables the inline elapsed and total labels in every state, so the progress row has one
child: the track. `ui::format_duration` (`packages/ui/src/track_row.rs:347`) is untouched — it is
`TrackRow`'s own function, not the bar's, so nothing about keeping it is a favour to a future
change; `player-seek-hover` will call it for the two popups. The empty state therefore no longer
has "both time labels read `0:00`" to satisfy: with no labels the only visible answer to "no track"
in that row is a fill of zero width, which the spec now says instead.

## GPUI constraints that shape this

- **No z-index.** Paint order is child order, so the queue panel stays the last child of the root
  and the progress fill stays a sibling inside the track's `h_flex` rather than a layer over it.
  The `⋯` popup is `anchored()` inside `ui::ContextMenu`, which is the framework's own escape from
  the same problem.
- **No `position: sticky`, no backdrop filter.** Neither is used; the bar is opaque `bg-player` and
  is pinned by the shell's own `flex_none` row (`main.rs:483-489`).
- **SVG tinting is an alpha mask.** Every glyph must be a filled path and takes its colour from
  `text_color` on the element that draws it — which is why the inert glyphs still set a tint
  (a glyph with no colour set paints nothing, not a default) and why `sliders-horizontal` is drawn
  as areas rather than strokes.
- **No pointer capture.** The volume drag keeps its `on_mouse_up_out` window-level end
  (`:812-830`); a 60×4 rectangle is even easier to leave mid-drag than the 72×3 one it replaces.
- **Mouse handlers get window coordinates, not elements.** Both tracks keep the zero-height
  `canvas` that records their painted bounds for `fraction_at`.

### 10. NowPlaying and Output give way; the transport keeps 272

325 + 272 + 240 plus two 14 gaps plus the bar's 24 padding is 889, and the window this app opens is
never narrower than 760 (`main.rs:73`). So the resting widths cannot all hold, and something has to
yield. It is not the transport: its seven controls are `flex_none`, so a squeezed zone does not
compress — it paints its own controls over each other and over its neighbour.

The zones either side yield instead. NowPlaying and Output drop `flex_none` for `flex_shrink()`
with their design widths as the flex basis and a floor under each — `min_w(170)` and `min_w(120)` —
plus `overflow_hidden()` so a zone pushed to its floor clips rather than bleeds. The transport keeps
`flex_1` but trades `min_w_0` for `min_w(272)`, which is exactly what its row measures (6 × 32
frames + the 44 circle + 6 × 6 gaps). Flexbox then freezes the transport at 272 and takes the whole
deficit from the two shrinkable zones in proportion to their bases: at a 760 px bar that is
NowPlaying 251, Transport 272, Output 185. Output is right-aligned, so what a clipped Output loses
is `mic-vocal` first and the volume track last.

Each zone carries a test-only `debug_selector`, because "the zones tile the row" is a claim about
three painted boxes and nothing else can be asserted against.

### 11. The design's numbers, at full opacity

Two small corrections to the first cut. NowPlaying's gap is the design's **8**, written as a
literal — `space-s` is 10 and was the nearest token, which is the case
*Numeric tokens are the design's whole pixel values* covers. And `control()` no longer paints at a
resting `opacity(0.9)`: `text-on-dark` at 0.9 is not `text-on-dark`, so the row drew its wired
glyphs and its inert ones — which have no ramp at all — in two different tints. Every glyph rests at
its designed colour, and the hover affordance is the only thing that moves it (0.7, the ramp
`ui::page`'s back button already uses).

## Risks / Trade-offs

- [The Output cluster now renders for guests, where a pill used to explain the 30-second cut-off]
  → the clamp is unchanged and still silent-by-design, and the design's own guest board is
  pixel-identical to the playing board, so this is the designed behaviour rather than a regression.
  The account menu remains the sign-in route.
- [Deleting `PlaybackNotice` deletes tested Russian copy and its pluralisation] → it is copy for a
  surface that no longer exists; the `plural` helper stays for `track_count`, and the "no notice
  reads as a fault" rule dies with the notices it guarded, not with the fault messages, which were
  always exempt from it.
- [The fault message in the artist line is quieter than a pill was] → it is in the same line the eye
  is already on for "what is playing", it is the only content in that line while it applies, and it
  costs no geometry. A louder failure surface is a separate design question this change does not
  invent an answer to.
- [Four glyphs on the bar do nothing when this change lands alone] → two are wired by named pending
  changes, and the other two are drawn exactly as the design draws them with no affordance
  suggesting otherwise. The spec pins this so a later reader cannot mistake it for an omission.
- [`Player::new` gains parameters, so the shell's construction changes] → one call site
  (`main.rs:293`), inside the closure that already holds `app_vm` and `window`.

## Open Questions

None. The three questions this change had to answer — what happens to the fault surface, whether
`heart-off`/`mic-vocal` are new files, and what the idle title reads — are decided above and in the
brief's own user decisions.
