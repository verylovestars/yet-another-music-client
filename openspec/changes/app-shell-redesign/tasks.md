## 1. Preconditions from `design-tokens-and-theme`

- [ ] 1.1 Confirm the colour tokens this change consumes exist — `bg-shell`, `bg-surface`, `border-hairline`, `surface-raise`, `hover-overlay`, `text-primary`, `text-secondary`, `logo`; verify with `grep -rn 'bg_shell\|bg_surface\|border_hairline\|surface_raise\|hover_overlay\|text_primary\|text_secondary\|logo' packages/ui/src/theme.rs` showing an accessor for each
- [ ] 1.2 Confirm the four icons the shell draws are embedded as their own files — `house`, `heart`, `settings`, `audio-waveform`; verify with `ls packages/ui/assets/icons` listing `house.svg`, `heart.svg`, `settings.svg` and `audio-waveform.svg`
- [ ] 1.3 If `audio-waveform.svg` is absent, record the substitute agreed with `design-tokens-and-theme` in `design.md`'s Open Questions before proceeding; verify by re-reading that section and finding the question closed rather than open
- [ ] 1.4 Confirm every icon this change uses resolves through `AppIcon`; verify `cargo test -p ui` passes, including `every_icon_resolves_to_an_embedded_file`

## 2. Shell frame

- [ ] 2.1 Change the window fill in `AppLayout::render` from `theme::background()` to the `bg-shell` token; verify `cargo check -p desktop`
- [ ] 2.2 Set the outer `v_flex` gap to `10` and its padding to `[10,10,10,7]` — top `10`, right `10`, bottom `10`, left `7`; verify `cargo check -p desktop` and confirm by reading `AppLayout::render` that no `SPACE_M`/`SPACE_XS` value other than the designed numbers remains in the outer stack
- [ ] 2.3 Set the body `h_flex` gap to `10` and keep `flex_1` and `min_h_0` on it; verify `cargo check -p desktop`
- [ ] 2.4 Point `route_outlet()` at `bg-surface` and `border-hairline`, keeping `rounded(RADIUS_XL)` at `14`, `overflow_hidden`, `flex_1` and `min_w_0`; verify `cargo check -p desktop`
- [ ] 2.5 Keep the player row `flex_none`, full width and `h(PLAYER_BAR_HEIGHT)` at `70`; verify with `grep -n 'PLAYER_BAR_HEIGHT' packages/ui/src/theme.rs packages/desktop/src/main.rs` showing the constant is `px(70.)` and is the row's only height source
- [ ] 2.6 Run `cargo run -p desktop` and perform the **shell frame check**: the window is a light grey field, the white card has a visibly rounded corner and a hairline edge, and the gap between rail and card matches the gap between card and player bar

## 3. Nav rail structure

- [ ] 3.1 Replace `Navbar`'s body with the designed two-group layout: a top group holding the logo and the destination list, and the account slot as the second child, distributed by `justify_between`; verify `cargo check -p ui`
- [ ] 3.2 Set rail padding to `[42,0,14,0]` — `NAVBAR_TOP_INSET` `42` at the top, `14` at the bottom, nothing at the sides; verify `cargo check -p ui`
- [ ] 3.3 Draw the logo as `audio-waveform` at 28×28 with its own `text_color` set to `logo`, since an svg without `text_color` on itself paints nothing; verify `cargo check -p ui` and confirm by reading `navbar.rs` that `.text_color(..)` is set on the `svg()` element itself
- [ ] 3.4 Separate the logo from the destination list by `26`, and the destinations from each other by `6`; verify `cargo check -p ui`
- [ ] 3.5 Delete the `overflow_y_scroll` link container; verify with `grep -n 'overflow_y_scroll' packages/ui/src/navbar.rs` returning no hits
- [ ] 3.6 Delete both gradient fade strips and the `FADE_HEIGHT` constant; verify with `grep -rn 'FADE_HEIGHT\|linear_gradient\|linear_color_stop' packages/ui/src/navbar.rs` returning no hits
- [ ] 3.7 Confirm `theme::background_transparent()` is now unused by the rail; verify `cargo clippy -p ui` reports no new warnings and the workspace still builds
- [ ] 3.8 Keep `Navbar::account(impl IntoElement)` with its current signature so `account-menu-redesign` is not disturbed; verify with `grep -n 'pub fn account' packages/ui/src/navbar.rs` showing the unchanged signature
- [ ] 3.9 Run `cargo run -p desktop` and perform the **rail layout check**: the logo sits clear of the macOS traffic lights, three pills sit below it, the avatar sits at the bottom, and a scroll gesture over the rail moves nothing

## 4. NavRailItem

- [ ] 4.1 Rename `NavLink` to `NavRailItem` and update its two references; verify with `grep -rn --include='*.rs' 'NavLink' packages/` returning no hits and `cargo check --workspace` passing
- [ ] 4.2 Delete the `caption` builder and the field behind it; verify with `grep -n 'caption' packages/ui/src/navbar.rs` returning no hits
- [ ] 4.3 Give the item a 72-wide frame that centres a 44×38 pill at radius `12` containing a 21×21 icon; verify `cargo check -p ui`
- [ ] 4.4 Implement the active state — pill filled `surface-raise`, icon `text-primary`; verify `cargo check -p ui`
- [ ] 4.5 Implement the idle state — pill `transparent`, icon `text-secondary`; verify `cargo check -p ui`
- [ ] 4.6 Implement the hover state as a `hover-overlay` pill fill, and confirm by reading the code that hover does not set the icon to `text-primary` — the current `NavLink` hover renders identically to active, which is the defect being removed; verify with `grep -n 'hover' packages/ui/src/navbar.rs` showing the hover branch changes the pill fill and not the active icon colour
- [ ] 4.7 Keep the stable `.id(..)` on each item, since interactivity requires one; verify `cargo check -p ui` and confirm each item is constructed with the id from `navbar_id`
- [ ] 4.8 Run `cargo run -p desktop` and perform the **rail state check**: the showing destination has a visibly filled pill; hovering a different destination produces a lighter fill that cannot be mistaken for the showing one; moving away restores the idle rendering

## 5. Settings as a rail destination

- [ ] 5.1 Change `Route::IN_NAVBAR` to `&[Home, Collection, Settings]`; verify `cargo check -p desktop`
- [ ] 5.2 Correct the doc comment on `Route::Settings`, which still says "Reached from the account menu, not from the navbar rail"; verify with `grep -n 'not from the navbar rail' packages/desktop/src/model/route.rs` returning no hits
- [ ] 5.3 Invert the `settings_is_not_a_navbar_destination` unit test in `route.rs` into one that asserts the three destinations and their order; verify `cargo test -p desktop` passes with the new test name in the output
- [ ] 5.4 Remap `navbar_icon` so Home draws `house` instead of `AppIcon::MusicNote`, Collection draws `heart` and Settings draws `settings`; verify with `grep -n 'MusicNote' packages/desktop/src/main.rs` returning no hits and `cargo check -p desktop` passing
- [ ] 5.5 Confirm the account menu's Settings entry still calls `AppVm::navigate(Route::Settings, ..)`; verify with `grep -n 'Route::Settings' packages/desktop/src/features/account/account_menu.rs` showing the call intact
- [ ] 5.6 Add a headless test `the_account_menu_route_lights_the_settings_rail_item` that navigates `AppVm` to `Route::Settings` and asserts the route the rail reads is `Settings`; verify `cargo test -p desktop` passes with that test name in the output
- [ ] 5.7 Confirm `navigating_to_the_current_route_does_not_repaint` still passes unchanged, since a repeated click on the showing pill must stay free; verify `cargo test -p desktop` passes with that test name in the output
- [ ] 5.8 Run `cargo run -p desktop` and perform the **Settings routing check**: clicking the third rail pill opens Settings; clicking Settings in the account menu opens the same screen and lights the same pill

## 6. Rail avatar

- [ ] 6.1 Add an initials derivation to `packages/desktop/src/model/` — first character of each of the first two whitespace-separated words of the display name, uppercased, falling back to the first character of the login, and yielding nothing when neither produces a character; verify the module imports no `gpui` with `grep -rn 'use gpui' packages/desktop/src/model/` returning no hits
- [ ] 6.2 Add plain unit tests for the derivation covering "Анна Ковалёва" → "АК", a single-word name → one initial, a missing display name → the login's first character, and an absent account → nothing; verify `cargo test -p desktop` passes with those test names in the output
- [ ] 6.3 Add an initials rendering to `Avatar` in `packages/ui` taking the string through its builder, keeping it a `RenderOnce` that accepts no ViewModel; verify `cargo check -p ui` and `grep -rn 'viewmodel\|Vm' packages/ui/src/avatar.rs` returning no hits
- [ ] 6.4 Draw the initials variant as a 32×32 circle filled `logo` with the text centred at size `12` weight `600`; verify `cargo check -p ui`
- [ ] 6.5 Keep the bundled `images/default-avatar.webp` path as the fallback when no initials are supplied, with no `logo` fill; verify `cargo test -p ui` passes, including `an_empty_source_falls_back_to_the_placeholder`
- [ ] 6.6 Set the rail avatar's size to `32`; verify `cargo check --workspace`
- [ ] 6.7 Stop drawing the Plus ring on the rail avatar while leaving `Avatar::plus` on the widget for `account-menu-redesign`; verify with `grep -n 'plus(' packages/desktop/src/features/account/account_menu.rs` showing the rail avatar no longer calls it, and `cargo test -p ui` still passing `the_plus_ring_is_off_unless_asked_for`
- [ ] 6.8 Confirm the avatar is still the popover trigger and still implements `Selectable`; verify `cargo test -p ui` passes `selection_round_trips_for_the_popover_trigger`
- [ ] 6.9 Run `cargo run -p desktop` and perform the **avatar check**: anonymous shows the bundled placeholder with no ring; after signing in the avatar becomes a yellow circle with the account's initials, with no ring and with no restart

## 7. Paint order and shrink invariants

- [ ] 7.1 Confirm the account popover is mounted as the last child of the window's root rather than inside the rail or the body, since GPUI has no z-index; verify by reading `AppLayout::render` and finding the popover after both the body row and the player row
- [ ] 7.2 Confirm the content card keeps `min_w_0` and the body row keeps `min_h_0`; verify with `grep -n 'min_w_0\|min_h_0' packages/desktop/src/main.rs` showing both present
- [ ] 7.3 Confirm `overflow_hidden` appears on the content card and nowhere else in the shell, so the card is the only clipping surface; verify with `grep -n 'overflow_hidden' packages/desktop/src/main.rs` showing exactly one hit
- [ ] 7.4 Run `cargo run -p desktop` and perform the **popover clip check**: open the account popover and confirm it paints over the content card and the player bar and is fully visible inside the window
- [ ] 7.5 Run `cargo run -p desktop` and perform the **shrink check**: resize the window to its minimum `760×520`, then drag it wider and taller, confirming the rail keeps `72` px, the player row keeps `70` px, and nothing spills past the window edge

## 8. Verification

- [ ] 8.1 `cargo check --workspace` passes
- [ ] 8.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 8.3 `cargo test --workspace` passes
- [ ] 8.4 Confirm no dead shell machinery survives; verify with `grep -rn --include='*.rs' 'FADE_HEIGHT\|NavLink\|caption' packages/ui/src/navbar.rs packages/desktop/src/main.rs` returning no hits
- [ ] 8.5 Run `cargo run -p desktop` and perform the **route sweep**: open each of the three destinations in turn and confirm the content card, the rail state and the player row are stable across all three
- [ ] 8.6 Record in this file that the shell's colours, geometry and clipping were verified by the named manual checks and not by an automated test, because the repo has no pixel or snapshot infrastructure
