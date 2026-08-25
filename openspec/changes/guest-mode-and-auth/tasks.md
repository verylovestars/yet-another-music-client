## 1. API client foundation

- [ ] 1.1 Add `yandex-music` 0.7.0 to `packages/ymapi`; verify `cargo check -p ymapi`
- [ ] 1.2 Remove the direct `reqwest` 0.12 pin from `packages/ymapi/Cargo.toml` so one reqwest line remains in the graph; verify with `cargo tree -p ymapi -i reqwest` showing a single version
- [ ] 1.3 Delete `YMApi::get_token_data` and the `grant_type=password` path entirely — do not deprecate it; verify `cargo check -p ymapi`
- [ ] 1.4 Keep `Config::from_env` as the source of the OAuth client id and secret; confirm no credential is compiled into the binary
- [ ] 1.5 Wrap `YandexMusicClient` behind a `ymapi` type so no other package imports `yandex_music` directly; verify by grepping `packages/desktop` and `packages/ui` for `yandex_music` and finding zero hits
- [ ] 1.6 Add a typed error enum distinguishing at minimum bad credentials, second factor required, network failure, service error and expired token; verify `cargo check -p ymapi`

## 2. Token acquisition

- [ ] 2.1 Define a trait for token acquisition so the mechanism can be swapped without touching callers
- [ ] 2.2 Implement the device-code request against `oauth.yandex.ru/device/code`, returning user code, verification URL, poll interval and expiry
- [ ] 2.3 Implement token polling against `oauth.yandex.ru/token` with `grant_type=device_code`, treating `authorization_pending` as "keep waiting" rather than an error
- [ ] 2.4 Honour the server-supplied poll interval; confirm by review that no code polls faster than the returned value
- [ ] 2.5 Stop polling at the returned expiry and surface expiry as a distinct retryable outcome
- [ ] 2.6 Implement the manual token-paste fallback, validating a pasted token by calling account status
- [ ] 2.7 Add a manual verification note recording that the refresh-token path is unverified until exercised against a live account

## 3. Token storage

- [ ] 3.1 Add the keychain dependency and store the token under an app-specific service name
- [ ] 3.2 Implement load-on-launch and delete-on-sign-out
- [ ] 3.3 Handle keychain unavailability by completing sign-in for the session and reporting that persistence is unavailable
- [ ] 3.4 Write a manual `Debug` implementation for every credential-bearing type that redacts the secret; verify no derived `Debug` remains on any type holding a token
- [ ] 3.5 Grep the working tree for any token value and confirm zero hits outside the git-ignored `.env`

## 4. Session state

- [ ] 4.1 Define the session enum with `Anonymous`, `Authenticating`, `Authenticated` and `Failed`, where `Failed` carries a typed reason
- [ ] 4.2 Confirm by review that an authenticated state cannot be constructed without a token, and that no other transition than the specified five is expressible
- [ ] 4.3 Add the session ViewModel with commands for sign-in, sign-out and restore
- [ ] 4.4 Root the session so the navbar, Collections and the player can all reach it without intermediate views forwarding it as a constructor parameter
- [ ] 4.5 Implement restore-on-launch that paints the main screen first and validates the stored token afterwards; verify by running the app with a stored token and confirming first paint does not wait
- [ ] 4.6 Discard a rejected stored token, settle in `Anonymous`, and show no error dialog for the unprompted failure
- [ ] 4.7 Run the app with networking disabled and confirm the session settles rather than hanging in `Authenticating`

## 5. Account menu

- [ ] 5.1 Extract each menu icon into its own SVG file under `packages/ui/assets/icons` — no sprite sheet references, since `<use href>` cannot be resolved
- [ ] 5.2 Confirm each icon element sets its own `text_color`, since an SVG without one paints nothing
- [ ] 5.3 Add an anonymous state and a click callback to `Avatar`, keeping it a stateless `RenderOnce` that accepts no entity; verify `cargo check -p ui`
- [ ] 5.4 Build the account popover in `packages/desktop` using `Popover`, anchored to the avatar and opening upward from the bottom of the navbar rail
- [ ] 5.5 Confirm the popover renders through the existing `Root` overlay layer rather than relying on sibling paint order, since there is no z-index
- [ ] 5.6 Add the anonymous contents: the text "Please sign in in account" and a **Login** button above the remaining entries
- [ ] 5.7 Add **Settings**, **Language** and **Appearance** entries, available in both session states
- [ ] 5.8 Add the authenticated contents: account identity in place of the prompt, sign-out in place of **Login**
- [ ] 5.9 Wire **Login** to the sign-in command and sign-out to the sign-out command
- [ ] 5.10 Run the app and confirm the popover opens on avatar click, closes on outside click and on Escape, returns focus to the avatar, and is not clipped by the navbar or player bar

## 6. Settings, Language and Appearance stubs

- [ ] 6.1 Build the Settings surface using the `setting` module's page and group types
- [ ] 6.2 Add the Language picker as a stub that opens and lists options but does not call `set_locale`
- [ ] 6.3 Add the Appearance picker as a stub that opens and lists options but does not call `Theme::change`
- [ ] 6.4 List only Light and Dark in the Appearance stub — there is no system-follow theme mode, so do not offer one we cannot deliver
- [ ] 6.5 Add a visible provisional indication to both stubs that does not read as a failure
- [ ] 6.6 Run the app and confirm selecting an option in either picker changes nothing and raises no error

## 7. Guest-mode gating

- [ ] 7.1 Make the client refuse account-bound requests while the session is `Anonymous`, returning a typed "requires account" outcome instead of issuing a request that will fail
- [ ] 7.2 Confirm no landing, feed, chart, rotor or library request is issued while anonymous
- [ ] 7.3 Leave `Home` as a placeholder in this change, since landing cannot be fetched anonymously
- [ ] 7.4 Remove the Favorites section from the Collections layout when anonymous — remove it, do not disable or empty-state it
- [ ] 7.5 Confirm no gap or placeholder remains where Favorites would be
- [ ] 7.6 Render every other Collections section identically in both session states, as structural placeholders with no content request
- [ ] 7.7 Run the app anonymously, confirm Collections has no Favorites section, then sign in and confirm Favorites appears without re-navigating

## 8. Playback capability

- [ ] 8.1 Derive playback capability from the track availability fields and the account tier, not from HTTP status or the absence of an error
- [ ] 8.2 Read preview duration from the response; confirm by grep that no duration is hard-coded
- [ ] 8.3 Show the constraint on the player surface before the preview runs out, with a reason
- [ ] 8.4 Offer a route into sign-in from the constraint notice
- [ ] 8.5 Re-evaluate capability when the session becomes `Authenticated` and clear the notice if it no longer applies
- [ ] 8.6 Confirm reaching the end of a preview is presented as an expected limit, not an error, and that transport controls stay interactive
- [ ] 8.7 Record explicitly that audio output is out of scope for this change, so capability is verified by the UI state reached and not by audio being produced

## 9. Verification

- [ ] 9.1 `cargo check --workspace` passes
- [ ] 9.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 9.3 `cargo test --workspace` passes
- [ ] 9.4 Run the app with no stored token and confirm it opens on the main screen with no sign-in wall and no startup dialog
- [ ] 9.5 Complete a full device-flow sign-in against a real account and confirm the session reaches `Authenticated`
- [ ] 9.6 Restart and confirm the session restores from the keychain without blocking first paint
- [ ] 9.7 Sign out and confirm the token is removed, the avatar returns to the placeholder, and every view reverts to its anonymous form
- [ ] 9.8 Confirm no token appears in any log output, error message or user-visible surface
