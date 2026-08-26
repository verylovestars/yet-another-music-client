## Context

The shell today is `AppLayout::render` in `packages/desktop/src/main.rs` plus `Navbar`/`NavLink` in `packages/ui/src/navbar.rs`. Both are close to the target in gross structure and wrong in almost every detail.

What exists:

- `AppLayout::render` builds `v_flex().size_full()` with gap `SPACE_M` (10.5), `pt`/`pb` `SPACE_M`, `pl` `SPACE_XS` (7), `pr` `SPACE_M`, `bg(theme::background())`, `font_family(FONT_FAMILY)` — `Helvetica`. Its body is an `h_flex` of `[navbar | route_outlet]` with the same gap, then a `flex_none` row of `PLAYER_BAR_HEIGHT` (70).
- `route_outlet()` already has the right shape: `flex_1`, `min_w_0`, `h_full`, `overflow_hidden`, `bg(content_background())`, `border_1` + `outline_disabled()`, `rounded(RADIUS_XL)` — and `RADIUS_XL` is already `px(14.)`.
- `Navbar` is `w(NAVBAR_WIDTH)` = 72 with `pt(NAVBAR_TOP_INSET)` = 42, a `MusicLogo` svg at `ICON_SIZE` (35), then a scrollable link list — `overflow_y_scroll`, gap `SPACE_XL`, `py(FADE_HEIGHT)` — sandwiched between two absolutely-positioned linear-gradient strips of 14 px, and finally an account row padded by the same 14.
- `NavLink` is an `h_flex` with a `caption` that is never set (`main.rs` never calls `.caption()`), an icon at `NAV_ICON_SIZE` (21, already correct), and an active state that is purely `text_color`.
- `Avatar` is a stateless `RenderOnce` with `src` (empty → `images/default-avatar.webp`), `size` (default `AVATAR_SIZE` = 31.5), `plus(bool)` drawing an `images/plus.svg` ring, and a `Selectable` impl so it can be a popover trigger.
- `Route` is `{ Home, Collection, Settings }` with `IN_NAVBAR = &[Home, Collection]`; `route.rs` carries a unit test named `settings_is_not_a_navbar_destination` that asserts `IN_NAVBAR.len() == 2`.
- `packages/desktop/src/headless.rs` runs nine `#[gpui::test]` cases over a `Probe` view that counts repaints. There is no pixel or snapshot infrastructure, so nothing here can assert a colour or a rectangle. Geometry is verified by reading the code and by running the app.

The design's targets are in `design/ym-app-design.md` §2 and §9. Copy is Russian and verbatim; there is no i18n layer.

### GPUI constraints that shape this design

- **No z-index.** Later siblings paint over earlier ones, full stop. This decides where the account popover is mounted, and it is why the two gradient fade strips work at all today — they are the last children of their container.
- **No `position: sticky` and no backdrop filter.** Every shell surface is flat; separation comes from `border-hairline` and from the difference between `bg-shell` and `bg-surface`. The design has already absorbed this: §9 records that the old 112 px sticky header was painting a flat `content_background` substitute, which is why it becomes a fixed row (in `page-header-and-search`).
- **`svg()` rasterises to an alpha mask** tinted by the element's *own* computed `text_color`. Colour inside the file is discarded, and an `svg` that does not set `text_color` on itself paints nothing — it does not inherit. So the rail icon must set its own colour, and a pill that recolours its icon on hover needs `group_hover`, which `NavLink` already uses.
- **GPUI cannot resolve `<use href="sprite.svg#id">`.** Every glyph is its own file under `packages/ui/assets/icons`; `tools/icons/extract.py` flattens the sprite. `design-tokens-and-theme` owns that extraction.
- **A flex child that must shrink needs `min_w_0` / `min_h_0`.** Without it a child sizes to its content and pushes its siblings out of the window instead of yielding.
- **`cx.notify()` is the only thing that paints.** Reading an entity in `render` is the subscription; mutation without a notify is silent. `AppVm::navigate` already no-ops when the route is unchanged, which is what makes a repeated click on the active rail item free.
- **No transitions or animations** (§9: `MOTION_INTENSITY 2`). Hover and active are static states, not tweens — which is precisely why they have to be legible on their own.

## Goals / Non-Goals

**Goals:**

- A frame whose metrics match `design/ym-app-design.md` §2 value for value.
- A rail where the showing destination is unmistakable at a glance on a light background.
- Three rail destinations, with Settings promoted, without breaking the account menu's route into Settings.
- A rail avatar built from data `AccountSummary` actually carries.
- Layout and paint-order invariants written down as behaviour, so a later change cannot quietly reintroduce a clipped popover or a shell that squeezes the player bar.
- Less machinery in `packages/ui/src/navbar.rs` than before, not more.

**Non-Goals:**

- The header row and the search field. `page-header-and-search` owns the content card's first child.
- The player bar's internals — fill, radius, transport, guest notice. `player-bar-redesign` owns everything inside the 70 px row; this change owns only the row.
- Screen bodies. `home-feed`, `collection-library` and `settings-screen` own what renders inside the content card's scroll area.
- The account popover's contents, including its 36×36 header avatar. `account-menu-redesign` owns those.
- Defining tokens, the type scale or extracting icons. `design-tokens-and-theme` owns those; this change consumes them.
- Dark theme rendering. Tokens are themed, so the shell inherits dark for free; verifying it is `design-tokens-and-theme`'s job.
- Audio decode and output — a standing non-goal for the whole project.

## Decisions

### The active rail item is a filled pill, not a darker icon

`NavRailItem` is a 72-wide frame, centred both ways, containing a 44×38 pill at radius `12`, containing a 21×21 icon. Active fills the pill `surface-raise` and tints the icon `text-primary`. Idle leaves the pill `transparent` and tints the icon `text-secondary`.

The reason is on record from the designer (§9): *"The active item gets a `#00000014` pill at radius 12 instead of a colour change alone — `#666666 → #1a1a1a` is too weak on a light background."* `surface-raise` in light theme is exactly `#00000014` and `text-secondary`/`text-primary` are exactly `#666666`/`#1A1A1A`, so the note and the token table describe the same thing. This is a contrast argument, not a taste argument: an 8 % black wash reads as a shape, whereas the icon-colour delta has to survive an alpha-masked 21 px glyph on a near-white card edge.

*Alternative considered — keep the colour change and add weight.* There is no weight to add; the glyph is an alpha mask with no stroke-width control from the element side.

*Alternative considered — an accent-coloured active icon.* `accent` `#FED42B` on `bg-shell` `#E6E6E6` is a low-contrast pairing, and the design reserves `accent` for the play affordances (play pill, play button, active toggle). Overloading it onto navigation would blunt it.

*Alternative considered — a left edge indicator bar.* Common in rails, and it survives colour-blindness better than a wash. Rejected because the design does not have one and inventing one would put the shell out of step with the rest of the screens. Recorded under Open Questions instead.

### Hover is a third state, and it is not allowed to look active

Idle → `transparent`, hover → `hover-overlay`, active → `surface-raise`. In light theme `hover-overlay` is `#0000000D` (5 %) and `surface-raise` is `#00000014` (8 %), so they are close but not equal, and hover keeps the `text-secondary` icon while active takes `text-primary`. The pair of differences is what separates them; neither alone would.

Today's `NavLink` hover sets `text_color(nav_link_active())` — hover renders *identically to active*. That is the defect this decision removes, and it is why the requirement states the two must be distinguishable rather than merely stating what each fill is.

The design brief does not give an explicit hover fill for `NavRailItem`; it gives `hover-overlay` for the TrackRow (§4.3) and for popover menu items (§7), and §9 says "hover and active states only". Using the same token here is consistent rather than invented, but it is a small inference and is listed in Open Questions.

*Alternative considered — no hover state at all.* Cheapest, and it removes the confusion by removing the state. Rejected: the rail is the app's primary control and a pointer target with no hover feedback reads as inert.

### The scroll container and both fade strips are deleted

`Navbar` currently nests the links in `overflow_y_scroll` with a 14 px gradient strip absolutely positioned at each end. The strips exist to soften the clipped edge of a list that can scroll.

The list can no longer scroll. Three items at 38 px with two 6 px gaps is 126 px, inside a rail that is the full body height minus 42 top and 14 bottom — 564 px at the designed 720 px window and never below roughly 364 px at the 520 px `window_min_size` already set in `main.rs`. The margin is enormous.

Keeping the strips would be actively wrong, not merely redundant: they paint `theme::background()` fading to transparent, and once the window fill becomes `bg-shell` they are a rectangle of shell colour drawn on top of the rail. They would also keep two absolutely-positioned children whose correctness depends on paint order, in a component that no longer needs paint order to mean anything.

So the rail becomes exactly what §2 describes: `v_flex`, `justify space_between`, with a Rail Top group (`v_flex gap 26`: logo, then links at `gap 6`) and the avatar as the second child. `FADE_HEIGHT` is deleted.

*Alternative considered — keep the scroll container, drop only the strips.* Rejected: an `overflow_y_scroll` with a stable `.id()` still installs a scroll handle and still swallows wheel events over the rail. Nothing gained, one live behaviour retained for no reason.

*Alternative considered — keep both, on the theory that destinations may be added later.* Rejected as speculative. The rail holds every route the app has; a fourth destination is a design conversation, not a scrolling problem, and the spec says the rail must not clip so the failure would be loud.

### Settings is promoted to a rail destination and the account menu keeps its route

`Route::IN_NAVBAR` becomes `&[Home, Collection, Settings]`, matching the design's three items. `navbar_icon` remaps to the design's glyphs: Home → `house` (today `MusicNote`), Collection → `heart`, Settings → `settings`.

Both entry points call the same command. `AccountMenu` already does `app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx))`, and `AppLayout::navbar` derives the active item from `app.read(cx).route()`. So arriving from the popover lights the Settings pill with no extra wiring — one route value, one active state, no second source of truth. This is the `app-state` capability's rule that mutation flows one way, and it is what makes the promotion cheap.

Two pieces of existing text stop being true and must be corrected as part of the work: the doc comment on `Route::Settings` ("Reached from the account menu, not from the navbar rail") and the unit test `settings_is_not_a_navbar_destination` in `route.rs`, which asserts `IN_NAVBAR.len() == 2`. The test is inverted rather than deleted, so the ordering stays pinned.

`openspec/specs/account-menu/spec.md` requires the popover to contain a **Settings** entry. That requirement is *not* modified: it says the entry exists and is reachable in both session states, and a second route to the same screen does not falsify it. The entry keeps working.

*Alternative considered — leave Settings in the popover only, and put a fourth non-route control in the rail.* Rejected: the design shows a settings gear as the third rail item, and hiding a whole screen behind a popover is the defect being fixed.

### Rail avatar: initials derived in the model, drawn by a stateless widget

`ymapi::AccountSummary` is `display_name`, `login`, `has_plus`, `service_available`. There is no avatar image and no initials field. The design's rail avatar is a 32×32 circle filled `logo` with centred initials at 12/600 — "АК" for "Анна Ковалёва".

Derivation, stated so the placeholder path is not accidental:

1. Split `display_name` on whitespace. Take the first character of the first word and of the second word, if there is one, uppercased.
2. If `display_name` is absent or yields no character, take the first character of `login`, uppercased.
3. If neither yields a character — or there is no account at all — render the bundled `images/default-avatar.webp` on the existing photograph path, with no `logo` fill and no initials.

A single-word `display_name` gives one initial. The design does not show that case and inventing a two-letter rule for it (first two letters of the word? first letter plus first letter of the login?) would be guessing, so one letter it is.

The derivation lives in `packages/desktop/src/model/` — no `gpui` import, constructible in a plain `cargo test`, per the `app-state` capability. `Avatar` in `packages/ui` takes the resulting string through its builder and stays a `RenderOnce` that accepts no ViewModel, per the same capability's rule that `packages/ui` stays free of ViewModels.

*Alternative considered — put the derivation in `packages/ui/src/avatar.rs`.* Rejected: it is domain logic about how a Yandex account names itself, and the ui crate holds widgets and tokens. It would also be untestable without the widget.

*Alternative considered — fetch an avatar URL from the API.* Rejected under the project rule against inventing endpoints. `yandex-music` 0.7.0's account summary does not expose one, and adding a speculative field is exactly the failure mode the rule exists to prevent.

*Alternative considered — a generic person glyph instead of the bundled photograph for the anonymous case.* Tempting for consistency with the initials treatment, but `images/default-avatar.webp` is already embedded and already the anonymous rendering that `account-menu`'s spec names. Changing it would be churn outside this change's reason to exist.

### The Plus ring leaves the rail avatar

§2 describes the rail avatar as fill `logo` with centred initials and nothing else. The designed account (Анна Ковалёва) holds Plus — §6 shows "Плюс активен до 14 марта" — and still has no ring. So the design has deliberately dropped it from the rail.

`openspec/specs/account-menu/spec.md`'s **Avatar reflects session state** says the navbar avatar "SHALL render the account's image" and "SHALL show the Plus ring only when the account actually holds a Plus subscription". Both clauses are now false, so that requirement is restated in full under `## MODIFIED Requirements` in this change's `specs/account-menu/spec.md` delta. Restating it is the honest move; leaving it would put two specs in direct contradiction about the same pixel.

`Avatar::plus` is not removed from `packages/ui` — the popover header avatar is `account-menu-redesign`'s call, and deleting a builder that another in-flight change may want is a needless collision.

### The content card is the shell's only clipping surface

The window fill is `bg-shell`; the card is `bg-surface` at radius 14 with a 1 px `border-hairline`, clipped. Everything a screen renders is inside that clip, which is what lets `home-feed` and friends scroll without a mask and without `position: sticky`.

The card carries `flex_1` and `min_w_0` — already true in `route_outlet()` and worth keeping deliberately rather than by accident. Without `min_w_0` a wide child (a shelf of six 158 px cards, say) sizes the card to its content, and because the rail is `flex_none` the overflow goes off the right edge of the window. The card must be the thing that yields.

The body row carries `flex_1` and `min_h_0` for the same reason vertically, so that the 70 px player row is never compressed by a tall body.

*Alternative considered — clip at the window instead and let the card be plain.* Rejected: the radius and hairline are the design's entire depth model, and a clip at the window would let a scroll area's content paint over the card's rounded corners.

### The account popover is the last child of the root, not a child of the rail

GPUI has no z-index (§9 says so in as many words: *"the account popover is the last child of the root, so it paints on top"*). The popover anchors to the rail avatar at the bottom-left of the window and opens upward and to the right, so it overlaps both the content card and the player-bar row.

If it were mounted inside the rail, the content card — a later sibling of the rail in the body `h_flex` — would paint over it. If it were mounted inside the body, the player row would paint over its lower edge. Mounted as the root's last child, it paints over everything.

This change owns that placement invariant and nothing else about the popover. `gpui_component::Root` is already the window's outermost view, so the overlay layer exists; the mechanism is `account-menu-redesign`'s to choose.

### Names: `NavLink` becomes `NavRailItem`, `Navbar` stays

The design's vocabulary is NavRail / NavRailItem. `NavLink` is renamed because the name now actively misleads — the thing is a pill with three fills, not a link, and it never had the caption a link implies. `caption` is deleted with it: `main.rs` never calls it and the design has no rail captions.

`Navbar` keeps its name and, more importantly, keeps the shape of its `.account(impl IntoElement)` slot. `account-menu-redesign` builds the element that goes in that slot; changing the API under it would create a merge conflict for no design reason. The asymmetry is deliberate and cheap: `NavLink` has two references in the workspace (`ui/src/lib.rs` and `main.rs`).

*Alternative considered — rename both.* Rejected on collision cost with the sibling change, for zero user-visible gain.

## Risks / Trade-offs

- **`hover-overlay` at 5 % and `surface-raise` at 8 % are close.** On a poor display or at a glancing angle the wash difference alone may not separate hover from active. Mitigated by the icon colour carrying half the signal (`text-secondary` vs `text-primary`), and the requirement is written as "must be distinguishable" so a verifier checks the outcome, not the token. If it fails the manual check, the fix is a token adjustment in `design-tokens-and-theme`, not a shell change.
- **Nothing here is verifiable by an automated test.** There is no pixel or snapshot infrastructure — `headless.rs` counts repaints and reads ViewModel state, which cannot see a fill or a rectangle. Geometry, colour and clipping are verified by reading the code and by named manual checks in `cargo run -p desktop`. Stated plainly rather than dressed up: `cargo test -p desktop` passing does not mean the shell looks right.
- **Promoting Settings changes muscle memory.** Anyone used to the two-item rail gets a third item that was previously two clicks away. This is the design's intent and the account-menu route is preserved, so the cost is one-time.
- **This change and `account-menu-redesign` both write an `account-menu` delta.** If both land independently their `## MODIFIED Requirements` sections could conflict at archive time. Split by surface — rail avatar here, popover contents there — but the parent must reconcile them before archiving.
- **`audio-waveform` is not in either icon list.** §9 names nine icons to add (`search`, `house`, `repeat`, `volume`, `list-music`, `chevron-down`, `user`, `sun-moon`, `audio-lines`) and §10 lists 17 already embedded; `audio-waveform` appears in neither, yet §2 requires it for the rail logo. If it turns out to be unavailable, the rail logo is the one shell element with no glyph. Raised as an Open Question and flagged to `design-tokens-and-theme`, which owns extraction.
- **Deleting the scroll container removes the only thing that would save a fourth destination.** Accepted: the spec forbids clipping, so a fourth item would show as an overrun rather than hide, and the rail has 564 px of room at the designed window size.
- **The logo shrinks from `ICON_SIZE` 35 to 28.** A smaller mark at the top of the rail is less prominent. It is the designed value and the rail is not a branding surface.

## Open Questions

- **Is `audio-waveform` extractable from the gravity-ui sprite?** §9's list of nine does not include it and §10's list of 17 does not either. If it is absent, is `music-logo` (already embedded) the intended stand-in, or does the sprite carry an equivalent under another name? Blocks nothing until `design-tokens-and-theme` runs the extraction, but it is the one asset this change needs that nobody has committed to producing.
- **Is `hover-overlay` the right fill for a hovered rail item?** The brief specifies it for TrackRow and popover items but says nothing about `NavRailItem`. Consistent, and small enough to be an inference rather than a decision — but it is an inference, and the `.pen` file wins if it disagrees.
- **Does a hovered *active* item change at all?** Three states are specified; the fourth cell of the matrix is not. Proposed reading: active wins and hover adds nothing, since stacking `hover-overlay` on `surface-raise` would produce a fill that reads as neither. Not written into the spec because the design does not say.
- **What does a single-word `display_name` render?** One initial, by the derivation above. The design only shows a two-word name. If a one-letter circle looks wrong in practice, the rule needs a second source, and `login` is the only candidate.
- **Should the rail get a non-colour active indicator for accessibility?** A `surface-raise` wash plus an icon-colour shift is two channels, both luminance-based, and neither is a shape. An edge bar or an outlined pill would survive low-contrast displays better. Out of scope — the design does not have one — but worth putting to the designer rather than deciding here.
- **Does the 42 px top inset still read correctly with a 28 px logo?** `NAVBAR_TOP_INSET` is 42 to clear the macOS traffic lights and §2 keeps it, but the logo it clears is now 7 px smaller. Verified by the manual check, not by arithmetic.
