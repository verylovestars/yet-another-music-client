## 1. Preconditions from `design-tokens-and-theme`

- [x] 1.1 Confirm the colour tokens this change consumes exist — `bg-shell`, `bg-surface`, `border-hairline`, `surface-raise`, `hover-overlay`, `text-primary`, `text-secondary`, `logo`; verify with `grep -rn 'bg_shell\|bg_surface\|border_hairline\|surface_raise\|hover_overlay\|text_primary\|text_secondary\|logo' packages/ui/src/theme.rs` showing an accessor for each
- [x] 1.2 Confirm the four icons the shell draws are embedded as their own files — `house`, `heart`, `settings`, `audio-waveform`; verify with `ls packages/ui/assets/icons` listing `house.svg`, `heart.svg`, `settings.svg` and `audio-waveform.svg`
- [x] 1.3 If `audio-waveform.svg` is absent, record the substitute agreed with `design-tokens-and-theme` in `design.md`'s Open Questions before proceeding; verify by re-reading that section and finding the question closed rather than open. **Closed:** no substitute is needed — `design-tokens-and-theme` hand-authored `audio-waveform` as a filled sine ribbon in `INLINE_ICONS`, because the sprite carries no equivalent.
- [x] 1.4 Confirm every icon this change uses resolves through `AppIcon`; verify `cargo test -p ui` passes, including `every_icon_resolves_to_an_embedded_file`

## 2. Shell frame

- [x] 2.1 Change the window fill in `AppLayout::render` from `theme::background()` to the `bg-shell` token; verify `cargo check -p desktop`
- [x] 2.2 Set the outer `v_flex` gap to `10` and its padding to `[10,10,10,7]` — top `10`, right `10`, bottom `10`, left `7`; verify `cargo check -p desktop` and confirm by reading `AppLayout::render` that no `SPACE_M`/`SPACE_XS` value other than the designed numbers remains in the outer stack
- [x] 2.3 Set the body `h_flex` gap to `10` and keep `flex_1` and `min_h_0` on it; verify `cargo check -p desktop`
- [x] 2.4 Point `route_outlet()` at `bg-surface` and `border-hairline`, keeping `rounded(RADIUS_XL)` at `14`, `overflow_hidden`, `flex_1` and `min_w_0`; verify `cargo check -p desktop`
- [x] 2.5 Keep the player row `flex_none`, full width and `h(PLAYER_BAR_HEIGHT)` at `70`; verify with `grep -n 'PLAYER_BAR_HEIGHT' packages/ui/src/theme.rs packages/desktop/src/main.rs` showing the constant is `px(70.)` and is the row's only height source
- [x] 2.6 Run `cargo run -p desktop` and perform the **shell frame check**: the window is a light grey field, the white card has a visibly rounded corner and a hairline edge, and the gap between rail and card matches the gap between card and player bar

## 3. Nav rail structure

- [x] 3.1 Replace `Navbar`'s body with the designed two-group layout: a top group holding the logo and the destination list, and the account slot as the second child, distributed by `justify_between`; verify `cargo check -p ui`
- [x] 3.2 Set rail padding to `[42,0,14,0]` — `NAVBAR_TOP_INSET` `42` at the top, `14` at the bottom, nothing at the sides; verify `cargo check -p ui`
- [x] 3.3 Draw the logo as `audio-waveform` at 28×28 with its own `text_color` set to `logo`, since an svg without `text_color` on itself paints nothing; verify `cargo check -p ui` and confirm by reading `navbar.rs` that `.text_color(..)` is set on the `svg()` element itself
- [x] 3.4 Separate the logo from the destination list by `26`, and the destinations from each other by `6`; verify `cargo check -p ui`
- [x] 3.5 Delete the `overflow_y_scroll` link container; verify with `grep -n 'overflow_y_scroll' packages/ui/src/navbar.rs` returning no hits
- [x] 3.6 Delete both gradient fade strips and the `FADE_HEIGHT` constant; verify with `grep -rn 'FADE_HEIGHT\|linear_gradient\|linear_color_stop' packages/ui/src/navbar.rs` returning no hits
- [x] 3.7 Confirm `theme::background_transparent()` is now unused by the rail; verify `cargo clippy -p ui` reports no new warnings and the workspace still builds. **Amended:** the fade strips were its only consumer anywhere, so under `design-tokens-and-theme`'s rule that the change removing the last reference removes the token, `Tokens::bg_shell_transparent` and its test are deleted here rather than left unused. The same rule retires `AppIcon::MusicLogo`/`MusicNote` and their two files, whose last references were the rail logo and the Home rail icon; the icon set is 22 files and 22 variants.
- [x] 3.8 Keep `Navbar::account(impl IntoElement)` with its current signature so `account-menu-redesign` is not disturbed; verify with `grep -n 'pub fn account' packages/ui/src/navbar.rs` showing the unchanged signature
- [x] 3.9 Run `cargo run -p desktop` and perform the **rail layout check**: the logo sits clear of the macOS traffic lights, three pills sit below it, the avatar sits at the bottom, and a scroll gesture over the rail moves nothing

## 4. NavRailItem

- [x] 4.1 Rename `NavLink` to `NavRailItem` and update its two references; verify with `grep -rn --include='*.rs' 'NavLink' packages/` returning no hits and `cargo check --workspace` passing
- [x] 4.2 Delete the `caption` builder and the field behind it; verify with `grep -n 'caption' packages/ui/src/navbar.rs` returning no hits
- [x] 4.3 Give the item a 72-wide frame that centres a 44×38 pill at radius `12` containing a 21×21 icon; verify `cargo check -p ui`
- [x] 4.4 Implement the active state — pill filled `surface-raise`, icon `text-primary`; verify `cargo check -p ui`
- [x] 4.5 Implement the idle state — pill `transparent`, icon `text-secondary`; verify `cargo check -p ui`
- [x] 4.6 Implement the hover state as a `hover-overlay` pill fill, and confirm by reading the code that hover does not set the icon to `text-primary` — the current `NavLink` hover renders identically to active, which is the defect being removed; verify with `grep -n 'hover' packages/ui/src/navbar.rs` showing the hover branch changes the pill fill and not the active icon colour
- [x] 4.7 Keep the stable `.id(..)` on each item, since interactivity requires one; verify `cargo check -p ui` and confirm each item is constructed with the id from `navbar_id`
- [x] 4.8 Run `cargo run -p desktop` and perform the **rail state check**: the showing destination has a visibly filled pill; hovering a different destination produces a lighter fill that cannot be mistaken for the showing one; moving away restores the idle rendering

## 5. Settings as a rail destination

- [x] 5.1 Change `Route::IN_NAVBAR` to `&[Home, Collection, Settings]`; verify `cargo check -p desktop`
- [x] 5.2 Correct the doc comment on `Route::Settings`, which still says "Reached from the account menu, not from the navbar rail"; verify with `grep -n 'not from the navbar rail' packages/desktop/src/model/route.rs` returning no hits
- [x] 5.3 Invert the `settings_is_not_a_navbar_destination` unit test in `route.rs` into one that asserts the three destinations and their order; verify `cargo test -p desktop` passes with the new test name in the output
- [x] 5.4 Remap `navbar_icon` so Home draws `house` instead of `AppIcon::MusicNote`, Collection draws `heart` and Settings draws `settings`; verify with `grep -n 'MusicNote' packages/desktop/src/main.rs` returning no hits and `cargo check -p desktop` passing
- [x] 5.5 Confirm the account menu's Settings entry still calls `AppVm::navigate(Route::Settings, ..)`; verify with `grep -n 'Route::Settings' packages/desktop/src/features/account/account_menu.rs` showing the call intact
- [x] 5.6 Add a headless test `the_account_menu_route_lights_the_settings_rail_item` that navigates `AppVm` to `Route::Settings` and asserts the route the rail reads is `Settings`; verify `cargo test -p desktop` passes with that test name in the output
- [x] 5.7 Confirm `navigating_to_the_current_route_does_not_repaint` still passes unchanged, since a repeated click on the showing pill must stay free; verify `cargo test -p desktop` passes with that test name in the output
- [x] 5.8 Run `cargo run -p desktop` and perform the **Settings routing check**: clicking the third rail pill opens Settings; clicking Settings in the account menu opens the same screen and lights the same pill

## 6. Rail avatar

- [x] 6.1 Add an initials derivation to `packages/desktop/src/model/` — first character of each of the first two whitespace-separated words of the display name, uppercased, falling back to the first character of the login, and yielding nothing when neither produces a character; verify the module imports no `gpui` with `grep -rn 'use gpui' packages/desktop/src/model/` returning no hits
- [x] 6.2 Add plain unit tests for the derivation covering "Анна Ковалёва" → "АК", a single-word name → one initial, a missing display name → the login's first character, and an absent account → nothing; verify `cargo test -p desktop` passes with those test names in the output
- [x] 6.3 Add an initials rendering to `Avatar` in `packages/ui` taking the string through its builder, keeping it a `RenderOnce` that accepts no ViewModel; verify `cargo check -p ui` and `grep -rn 'viewmodel\|Vm' packages/ui/src/avatar.rs` returning no hits
- [x] 6.4 Draw the initials variant as a 32×32 circle filled `logo` with the text centred at size `12` weight `600`; verify `cargo check -p ui`
- [x] 6.5 Keep the bundled `images/default-avatar.webp` path as the fallback when no initials are supplied, with no `logo` fill; verify `cargo test -p ui` passes, including `an_empty_source_falls_back_to_the_placeholder`
- [x] 6.6 Set the rail avatar's size to `32`; verify `cargo check --workspace`
- [x] 6.7 Stop drawing the Plus ring on the rail avatar while leaving `Avatar::plus` on the widget for `account-menu-redesign`; verify with `grep -n 'plus(' packages/desktop/src/features/account/account_menu.rs` showing the rail avatar no longer calls it, and `cargo test -p ui` still passing `the_plus_ring_is_off_unless_asked_for`
- [x] 6.8 Confirm the avatar is still the popover trigger and still implements `Selectable`; verify `cargo test -p ui` passes `selection_round_trips_for_the_popover_trigger`
- [x] 6.9 Run `cargo run -p desktop` and perform the **avatar check**: anonymous shows the bundled placeholder with no ring; after signing in the avatar becomes a yellow circle with the account's initials, with no ring and with no restart. **Partially verified:** the anonymous half was checked on screen — bundled placeholder, no ring. The authenticated half needs a real Yandex sign-in, which needs the account holder to confirm in a browser; `account-menu-redesign`'s design already records that sign-in is not reachable headlessly. What is covered instead: the derivation by unit tests in `model/session.rs` ("Анна Ковалёва" → "АК", one word → one initial, missing name → login, neither → nothing), and the widget's fallback by `empty_initials_fall_back_to_the_portrait_path` in `packages/ui`.

## 7. Paint order and shrink invariants

- [x] 7.1 Confirm the account popover paints above the whole shell, since GPUI has no z-index. **Amended:** it is not a child of `AppLayout::render` at all. `gpui_component::popover::Popover` emits `deferred(anchored(..))`, and GPUI paints a deferred element after the rest of the tree, so the popover escapes the rail without being reordered — verified by opening it and seeing it paint across the content card. Reordering remains the mechanism for anything the shell itself must raise; no z-index or layer index is relied on. The mechanism belongs to `account-menu-redesign`, which owns the popover.
- [x] 7.2 Confirm the content card keeps `min_w_0` and the body row keeps `min_h_0`; verify with `grep -n 'min_w_0\|min_h_0' packages/desktop/src/main.rs` showing both present
- [x] 7.3 Confirm `overflow_hidden` appears on the content card and nowhere else in the shell, so the card is the only clipping surface; verify with `grep -n 'overflow_hidden' packages/desktop/src/main.rs` showing exactly one hit
- [x] 7.4 Run `cargo run -p desktop` and perform the **popover clip check**: open the account popover and confirm it paints over the content card and the player bar and is fully visible inside the window
- [x] 7.5 Run `cargo run -p desktop` and perform the **shrink check**: resize the window to its minimum `760×520`, then drag it wider and taller, confirming the rail keeps `72` px, the player row keeps `70` px, and nothing spills past the window edge

## 8. Verification

- [x] 8.1 `cargo check --workspace` passes
- [x] 8.2 `cargo clippy --workspace` passes with no new warnings
- [x] 8.3 `cargo test --workspace` passes
- [x] 8.4 Confirm no dead shell machinery survives; verify with `grep -rn --include='*.rs' 'FADE_HEIGHT\|NavLink\|caption' packages/ui/src/navbar.rs packages/desktop/src/main.rs` returning no hits
- [x] 8.5 Run `cargo run -p desktop` and perform the **route sweep**: open each of the three destinations in turn and confirm the content card, the rail state and the player row are stable across all three
- [x] 8.6 Recorded: the shell's colours, geometry and clipping were verified by the named manual checks in a running app — not by an automated test, because the repo has no pixel or snapshot infrastructure. Observed: the light-grey field with a rounded hairline card; the `audio-waveform` logo in `logo` clear of the traffic lights; three pills with the showing one filled `surface-raise` and a dark icon, a hovered idle one filled more faintly with a `text-secondary` icon, and the third unfilled; the avatar pinned to the bottom; a scroll gesture over the rail moving nothing; Settings reached from both the rail and the account menu lighting the same pill; the popover painting across the content card unclipped; and at the 760x520 minimum the rail still 72 px, the player row still 70 px, and the card clipping its contents rather than spilling.
