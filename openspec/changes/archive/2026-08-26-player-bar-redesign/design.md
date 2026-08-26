## Context

`packages/desktop/src/features/player/player_view.rs` is 205 lines and holds three zones. The
first renders a `cover_placeholder` square beside the literal strings `"Title"` and
`"Artist"`. The second is a local `fn control(id, icon, size, color)` used three times —
`previous`, `PlayFilled`/`PauseFilled` at `ICON_SIZE` in `primary()`, `next`. The third
contains one thing: `constraint_notice`, a `max_w(px(320.))` block on `notice_overlay()` at
`text_size(px(11.5))` with an optional `ArrowRight` that calls `SessionVm::sign_in`. The bar
is `h_flex` id `"player"`, `justify_between`, `px(SPACE_XS)`, `rounded(RADIUS_M)`,
`bg(player_background())` — `hsla(26/360, .6, .6, 1.)`. There is no progress bar, no seek, no
volume and no queue.

Behind it, `PlayerVm` holds `play_state: PlayState` and `current_track: Option<String>` (always
`None`), with one command, `toggle_play(cx)`. `PlayState` is `Paused | Playing` with
`toggled()`. `PlaybackNotice { message, sign_in_resolves }` is built by `for_limit` /
`for_session` from hard-coded **English** strings, guarded by a test asserting that no notice
reads as an error.

`packages/ymapi` already exposes what the bar needs and nothing consumes it:
`PlaybackLimit { Full, Preview { duration }, Unavailable }`, `YMApi::playback_limit(track_id)`,
and `YMApi::track(track_id) -> TrackSummary { id, title, artists, cover_uri, duration }`.
`TrackSummary` has never reached a view. There is **no stream-URL resolution exposed and no
like/unlike endpoint** in the wrapper.

The design (`design/ym-app-design.md` §8) specifies the bar down to the pixel and §9 records
the designer's own GPUI reasoning for two of its choices.

### GPUI constraints that shape this design

- **No z-index.** Later siblings paint over earlier ones. The progress bar therefore cannot be
  a filled element positioned over a track element. §9 states the construction the design
  assumes: *"an `h_flex` of `flex_1` with a filled `div` inside. Needs neither z-index nor
  sticky."* The track is an `h_flex` at `h 3`; the fill is its first child sized by fraction;
  the remainder is a second `flex_1` spacer. The volume track is built identically.
- **No `position: sticky` and no backdrop filter.** Every surface here is flat. The notice
  pill's `#FFFFFF1F` is a solid fill over `bg-player`, not a translucent blur.
- **`svg()` rasterises to an alpha mask.** Colour inside the file is discarded and one
  `text_color` must be set *on the svg element itself* — an svg with no `text_color` paints
  nothing. Every glyph in the bar sets its own tint; none inherits from the bar.
- **No `<use href>` resolution.** `skip-back`, `skip-forward`, `repeat`, `volume-2` and
  `list-music` each need their own file under `packages/ui/assets/icons`. That extraction is
  `design-tokens-and-theme`'s work; this change consumes the resulting `AppIcon` variants.
- **A flex child that must shrink needs `min_w_0`.** The title and artist rows inside a fixed
  `w 300` NowPlaying block, and the progress track between two fixed-width time labels, all
  depend on it.
- **No transitions or animations** (§9, `MOTION_INTENSITY 2`). Hover and active states only.
  The progress fill jumps to its new width; it does not tween.
- **No pointer capture.** GPUI has no `setPointerCapture`. A drag that begins on the volume
  track and ends with the cursor outside it needs a window-level mouse-up listener, or the
  drag flag sticks and the knob keeps following the cursor.

## Goals / Non-Goals

**Goals:**

- The bar matches `design/ym-app-design.md` §8 exactly — geometry, tokens, glyph sizes and copy.
- All three designed states are reachable and each is fully specified, including which
  elements disappear.
- Position, volume, repeat and queue become real observable state on `PlayerVm`, mutated only
  through named commands, so a later audio change has somewhere to write to.
- Track metadata comes from `ymapi::TrackSummary`. No view holds a hard-coded track string.
- A guest is never dead-ended: the transport stays interactive in every state, and the notice
  is the route into sign-in.

**Non-Goals:**

- **Audio decode and output.** This change contains no decoder, no audio device, no output
  stream and no stream-URL fetch. `symphonia` / `rodio` / `cpal` selection remains a separate
  change, as it was in `guest-mode-and-auth`. Nothing here should be read as evidence that the
  app produces sound.
- **A wall-clock ticker.** Elapsed position changes only when a command changes it. Pressing
  play does not start a timer, and the progress fill does not creep. A moving bar with no audio
  behind it is a lie told sixty times a second.
- **Populating the queue.** The queue is real state with a real command; nothing in this change
  calls that command, because the surfaces that would (`home-feed`, `collection-library`) are
  sibling changes.
- **Loading remote cover art.** See the decision below.
- **A like/unlike write path.** See the decision below.
- **The shell around the bar.** `app-shell-redesign` owns the root layout, the bar's placement
  in it and the 10 px gap above it.

## Decisions

### The bar is a dark island, and it is theme-independent except for its own background

`bg-player` is the only themed token in the bar (`#1F1D1A` light / `#0F0E0D` dark). `accent`,
`text-on-dark` and `text-on-dark-dim` are theme-independent by definition (§1). So the bar
looks essentially identical in both themes, which is the point: §9 says *"Player background
`hsla(26, 0.6, 0.6)` becomes `#1f1d1a`. An average-cover-colour bar gives unpredictable
contrast; a dark bar holds AA against any cover."*

**The play glyph is pinned to `#1A1A1A` and does not follow the theme.** §8 says the 38 px
circle is filled `accent` with a glyph 16 in `text-primary`, and §9 gives the reason: *"fill
`#fed42b`, glyph `#1a1a1a` — contrast 11.6:1."* But `text-primary` is themed — it is `#F2F0EC`
in dark mode. `#F2F0EC` on `#FED42B` is roughly 1.5:1 and unreadable. Reading `text-primary`
through the active theme would therefore destroy the one contrast figure the designer wrote
down. The glyph takes the light-theme value unconditionally, because `accent` is
theme-independent and so its foreground must be too.

*Alternative considered — read `text-primary` from the active theme.* Rejected: it is a
literal reading of §8 that contradicts §9's stated contrast ratio and fails AA in dark mode.

*Alternative considered — introduce an `on-accent` token.* Deferred, not rejected on merit:
that is a token decision and belongs to `design-tokens-and-theme`. If that change adds one,
this bar consumes it; until then the value is pinned locally with a comment citing §9.

### The cover placeholders use the board's literals, not the `cover-placeholder` token

The states board gives `#D8D4CC` for a selected track and `#FFFFFF14` for none. The
`cover-placeholder` token is `#DCDCDC` light / `#2A2926` dark — designed for cards on
`bg-surface`, not for a square on a near-black bar, and themed where the bar is not. The bar's
two cover fills are the board's literals.

*Alternative considered — use the token in both states.* Rejected: `#DCDCDC` on `#1F1D1A` is a
glaring white block, and the token's dark value would make the empty state invisible.

### Cover art does **not** load in this change; the square stays a placeholder

`TrackSummary::cover_uri` is carried into `PlayerVm` state — so the eventual swap is a change
to one element and not to the data flow — but nothing fetches it. Three reasons, in order of
weight: nothing in the workspace renders a remote image today, so this would mean introducing
an image source, a cache and a failure state; `cover_uri` is a Yandex size template
(`.../%%`) that must have a size substituted before it resolves, which is API knowledge and
therefore `ymapi`'s job, not a view's; and a network image on the bar needs a defined
behaviour for slow and failed loads, which the design does not draw.

*Alternative considered — fetch the cover here.* Rejected: it drags an image pipeline into a
change whose subject is the bar's chrome, and the designed states describe flat colour fills,
not artwork, so the design gives no target to match.

*Alternative considered — drop `cover_uri` from the ViewModel until it is used.* Rejected: it
is free to carry, and its presence is the marker that the placeholder is provisional rather
than final.

### The like control renders and reflects state, but carries no click handler

`ymapi` exposes **no like/unlike endpoint**. It does expose `YMApi::liked_track_ids()`, an
account-bound read. So the heart can honestly show *whether* the current track is liked; it
cannot change that. This change therefore renders `heart` 17 in `text-on-dark-dim` exactly as
§8 specifies, hides it in the empty state exactly as the board specifies, and gives it **no
`on_click`, no `cursor_pointer` and no hover affordance** — so it does not present itself as a
button that silently does nothing.

*Alternative considered — add `like`/`unlike` to `ymapi`.* Rejected. The project rule is never
to invent an endpoint; adding a write path to the vendor API is its own change with its own
verification against a live account, and it is not the subject of a bar redesign.

*Alternative considered — wire the click to a local optimistic toggle.* Rejected outright: a
heart that fills and then silently forgets on restart is worse than one that does nothing,
because it claims a server effect that never happened.

*Alternative considered — omit the heart entirely.* Rejected: §8 draws it, and its presence
and its hidden-in-empty-state behaviour are both designed facts worth pinning now.

### Elapsed position moves only by command; there is no ticker

`PlayerVm` gains `position: Duration` and `seek_to(position, cx)`. Nothing else writes it — no
`cx.spawn` loop, no `Timer`, no `background_executor().timer()`. Pressing play flips
`PlayState` and does not start anything.

This is the single most important decision in the change, because a progress bar that advances
is how a reviewer concludes that audio works. It does not. The progress bar in this change is a
*seek control and a position readout*, and the spec says so in those words.

*Alternative considered — advance elapsed on a 250 ms timer while `Playing`, as a simulation.*
Rejected. It would make the bar demo well and would misrepresent the state of the app to
everyone who saw it, including us in three weeks.

### Seeking is clamped to the range `PlaybackLimit` permits, while the bar's geometry keeps the full duration

The track's width represents `TrackSummary::duration` — the whole track — and the total label
shows it. The **seekable** range is narrower when `PlaybackLimit::Preview { duration }` applies:
a click maps to a position along the full duration and is then clamped to the preview window,
so a click at 70 % of a 4-minute track with a 30-second preview lands at 0:30, not 2:48.
`PlaybackLimit::Unavailable` makes the whole track unseekable.

*Alternative considered — rescale the bar so its full width is the preview window.* Rejected on
two counts: the total label would then have to show `0:30` for a four-minute track, which is a
false statement about the track; and the bar would silently change meaning between tracks.

*Alternative considered — allow the seek and clamp on playback.* Rejected: there is no playback
to clamp on, and a control whose reported position differs from its accepted input is a bug in
waiting.

The permitted range is **not** drawn as a separate band on the track, because the design does
not draw one. Recorded as an open question rather than invented.

### Repeat has an enum with two reachable modes, not three

`RepeatMode { Off, All }` cycling `Off → All → Off`. `Off` renders the `repeat` glyph in
`text-on-dark-dim` per §8; `All` renders it in `text-on-dark`, which is the only active
treatment available from a single glyph and matches how §2's NavRailItem signals active state
by a stronger tint plus a fill.

The obvious third mode, repeat-one, is deliberately absent: the icon inventory (§10) contains
`repeat` and no `repeat-1`, and §9's list of nine icons to extract does not include one. With
one glyph and one tint axis, `All` and `One` would be pixel-identical and the user could not
tell which mode they were in. It stays an enum rather than a `bool` precisely so that adding
`One` later touches the enum and the render arm, not every call site.

*Alternative considered — three modes with identical glyphs for All and One.* Rejected: an
indistinguishable state is worse than an absent one.

*Alternative considered — add a `repeat-1` icon.* Rejected: that is inventing a design element,
and the icon set belongs to `design-tokens-and-theme`.

### The volume drag ends on a window-level mouse-up

`volume: f32` in `0.0..=1.0`, initialised to `0.64` so a fresh launch reproduces the board's
64 % fill. `on_mouse_down` on the 72 px track sets the level from the click x and raises a
`dragging_volume` flag; `on_mouse_move` updates the level while the flag is set; the flag is
cleared by a **window-level** mouse-up, not by the track's own, because GPUI has no pointer
capture and a drag that exits the 72×3 rectangle would otherwise never end.

*Alternative considered — click-to-set only, no drag.* Rejected: 72 px is 1.4 px per percent,
so click-only makes fine adjustment impossible.

*Alternative considered — a `gpui-component` slider.* Rejected: the design specifies a bare
3 px track with no thumb, and a widget would have to be styled back down to that.

### The queue panel is a deliberate extension, and this records what it shows

§9 names the right cluster as *"repeat, volume, queue"* and §8 gives the `list-music` glyph, but
no board draws the queue surface. So the surface is an extension beyond the design, and it is
recorded here rather than smuggled in.

`list-music` toggles `queue_visible: bool` on `PlayerVm`. When true, a panel shows **the tracks
queued after the current one**: a heading, then one row per queued track reusing §4.3's
`TrackRow` shape — cover 40×40 `radius-s`, title 13/500, artist 12/normal, duration 12/normal —
with the current track marked. It adopts §7's account-popover construction (`radius-l`, fill
`bg-surface`, 1px `border-hairline`, `clip`) because that is the only surface treatment the
design defines for a floating panel. When the queue is empty — which it is throughout this
change, since nothing calls `set_queue` yet — the panel shows a single line saying so, and that
line is not worded as an error.

Because GPUI has no z-index, the panel paints as the **last child of the root**, by the same
mechanism §9 describes for the account popover. That mount point is owned by
`app-shell-redesign`; see Risks.

*Alternative considered — the button toggles a flag and nothing renders.* Rejected: a control
that changes only an invisible boolean is indistinguishable from a broken one.

*Alternative considered — the queue replaces the screen body.* Rejected: the screen bodies are
out of scope, and a full-screen takeover is a much larger design decision than a bar redesign
should make.

### The Russian preview copy is formatted from the response, not pasted

The design's guest string is `"Гостям доступно 30 секунд трека"`. Taken literally, that
hard-codes 30 — which directly contradicts the standing `guest-mode` requirement that preview
duration is read from the response and never assumed, and the existing test
`the_preview_length_is_taken_from_the_limit`.

The resolution: the string is a **rendering** of `PlaybackLimit::Preview { duration }`. The
message is formatted as `"Гостям доступно {n} {секунд} трека"` from `duration.as_secs()`, which
reproduces the design's string character-for-character in the observed 30-second case and
stays truthful in any other. `{секунд}` goes through a small pluralisation helper, because
Russian inflects the noun by the last digits: `21 секунда`, `22 секунды`, `30 секунд`. A
`format!` with a bare `секунд` would read wrong at 21 and 22, and those are reachable values.

The remaining notices have no designed copy. They are translated, kept non-error-worded, and
recorded here as provisional:

| case | message |
| --- | --- |
| `Preview`, anonymous | `"Гостям доступно {n} {секунд} трека"` — **from the design** |
| `Preview`, signed in | `"По вашей подписке доступно {n} {секунд} трека"` |
| `Unavailable`, anonymous | `"Трек доступен после входа в аккаунт"` |
| `Unavailable`, signed in | `"Трек недоступен для вашего аккаунта"` |
| no track, anonymous | `"Войдите, чтобы слушать треки целиком"` |

The last must contain no digit — `the_standing_notice_states_no_duration` guards that no
duration is stated when no response has supplied one, and that guard survives the translation.

**The error-wording test must be translated too, or it becomes vacuous.** It currently scans
for `error`, `failed`, `failure`, `denied`, `crash`; against Russian strings it would pass
trivially. It scans for Russian stems instead — `ошиб`, `сбой`, `не удалось`, `отказ`,
`недоступ`… with the caveat that `недоступ` appears legitimately in *"Трек недоступен для
вашего аккаунта"*, which is a statement of availability and not of failure. So the banned list
is `ошиб`, `сбой`, `не удалось`, `отказ`, `авари`, and `недоступ` is deliberately excluded with
a comment saying why.

### The notice pill keeps its trailing arrow

§8 specifies the pill as `fill #FFFFFF1F, radius-s, gap 7, padding [7,10]` with the text — and
a `gap 7` on a single-child flex has no effect, which reads as room left for a second child.
The existing `ArrowRight` 12 stays in that slot when `sign_in_resolves` is true, and the
**entire pill** is the click target rather than just the arrow, which satisfies the standing
`guest-mode` requirement that activating the notice opens sign-in with a much larger hit area
than a 12 px glyph.

When `sign_in_resolves` is false — a signed-in account on a preview-limited track — the pill
renders text only, with no arrow, no `cursor_pointer` and no click handler, because signing in
would not help someone already signed in.

*Alternative considered — text-only pill in all cases.* Rejected: the affordance would be
invisible on a flat surface with no animation and no border, and `gap 7` would be inert.

### The pill occupies the Output slot whenever a notice exists, not only for guests

§9: *"Right cluster: repeat, volume, queue. The guest notice occupies the same slot."* The board
names the guest case, but the rule is about the slot. Whenever `SessionVm::playback_notice()`
is `Some`, the pill replaces the Output cluster; otherwise the cluster renders. That keeps one
`w 260` slot with two mutually exclusive occupants rather than a special case for one session
state.

The cost is real and worth naming: while a notice is showing, the user cannot reach volume,
repeat or the queue. That is the design's instruction, and it is listed under Risks.

### Track metadata loads through a command; nothing in this change calls it

`PlayerVm::load_track(track_id, cx)` spawns `YMApi::track` and `YMApi::playback_limit` and
fills `track`, `limit` and `position: 0`. A synchronous sibling, `set_track(summary, limit,
cx)`, takes already-resolved data — that is what the headless tests drive, and what a future
queue advance will call. Neither is invoked by any view in this change, because the surfaces
that select a track are sibling changes.

The consequence: the **Играет** state is not reachable by running the app until `home-feed` or
`collection-library` lands. It is verified headlessly instead. Stated plainly here so nobody
reports it as a defect.

*Alternative considered — load one hard-coded track id at startup so the state is visible.*
Rejected: it fakes content, it would have to be found and deleted by a sibling change, and a
demo affordance in `main.rs` is exactly the sort of thing that survives to production.

## Risks / Trade-offs

- **A progress bar reads as proof that audio works.** The single largest risk in this change.
  Mitigated by refusing the ticker, by stating the non-goal in the spec's own requirement text
  rather than only in prose, and by naming the requirement *"The progress row reports position
  without implying playback"* so the constraint travels with the requirement.
- **The notice hides volume, repeat and the queue for the whole time it is shown.** For an
  anonymous session that is *always* — `for_session(false)` returns a standing notice with no
  track loaded. So a guest currently never sees the Output cluster at all. This is the design's
  explicit instruction (§9), and the guest-mode requirement that a guest is never dead-ended is
  satisfied through the transport, which stays interactive. Flagged for the designer under Open
  Questions.
- **The queue panel's mount point is owned by another change.** It must paint as the last child
  of the root, and the root is `app-shell-redesign`'s. If that change is not yet merged, the
  panel is built against the existing root and re-parented; the coupling is one line. If the
  two land together, coordinate so only one of them defines the overlay slot.
- **`text-primary` in the play button is a contrast trap.** Anyone reading §8 alone and wiring
  the themed token will ship a 1.5:1 glyph in dark mode. Mitigated by pinning the value with a
  comment citing §9's 11.6:1, and by a task that checks the glyph colour in both themes.
- **`design/ym-app-design.md` names the volume icon inconsistently.** §8 and §10 both say
  `volume-2`; §9's list of nine icons to extract says `volume`. This change uses `volume-2`
  (two sources agree) and depends on `design-tokens-and-theme` shipping that name. If it ships
  `volume`, one `AppIcon` variant name changes and nothing else.
- **The current numeric tokens do not match the design.** `RADIUS_L` is 10.5 where the design
  says 12; `SPACE_M` is 10.5 where the design says 14. Building the bar before
  `design-tokens-and-theme` lands would produce a bar that is subtly wrong everywhere. This
  change must not hard-code the corrected values as local constants to get ahead — it waits.
- **Volume is state with no effect.** A user can drag it to zero and nothing changes, because
  nothing plays. Accepted: the control is real, its state is real, and the absence of audio is
  stated. The alternative — hiding the control until audio exists — would leave the bar not
  matching its own design.
- **No like write path means a control that looks like a button.** Mitigated by removing the
  pointer affordances entirely, so it reads as an indicator. Accepted as the honest option.

## Open Questions

- **Should the seekable range be visible on the track for a preview-limited track?** Clicking
  at 70 % and landing at 0:30 is correct but unexplained. A second fill band at a dimmer tint
  would show the permitted window. The design draws no such band, so this change does not add
  one — but the interaction is arguably confusing without it, and it is the designer's call.
- **Does the guest really lose volume, repeat and queue permanently?** §9 puts the notice in
  the same slot, and an anonymous session always has a standing notice, so a guest never sees
  those three controls. That may be intended, or the standing (no-track) notice may belong
  somewhere else — for instance only once a track is loaded.

  **Answered empirically while implementing.** Yes, permanently. With no track loaded the
  standing notice occupies the slot; and every one of eight tracks probed anonymously through
  the real endpoint — from four different searches, including podcasts and classical — came
  back `PlaybackLimit::Preview { 30s }`, so loading a track replaces one notice with another.
  An anonymous session therefore never reaches repeat, volume or the queue at all, in any
  state. That also makes those three controls unverifiable by running the app without an
  account; they are covered headlessly instead. This now needs the designer's decision rather
  than a note: the likeliest fix is that the standing no-track notice belongs somewhere other
  than the Output slot.
- **What is the queue panel's width, and does it dismiss on outside click?** Neither is drawn.
  This change proposes matching the account popover's behaviour (dismiss on outside click and
  on Escape) and leaves the width to implementation until the design covers it.
- **Does `PlaybackLimit::Preview` bound seeking from 0, or from an arbitrary offset?** The
  preview segment is assumed to start at the beginning of the track. That is the observed
  behaviour for anonymous requests but was not independently verified against a live account,
  and `PlaybackLimit` carries a duration with no start offset.
- **What should the total label show when `TrackSummary::duration` is `None`?** This change
  renders `0:00` and a zero-width fill, matching the empty state, because that is the only
  time value the design writes down. `--:--` would be clearer but is undesigned copy.
