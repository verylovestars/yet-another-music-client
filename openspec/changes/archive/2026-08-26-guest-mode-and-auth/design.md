## Context

`packages/ymapi` today is a stub: a `reqwest::Client`, a `base_url`, and one method — `get_token_data(username, password)` — that POSTs `grant_type=password` to `oauth.yandex.ru/token`. Nothing calls it. No token is stored. No view knows whether a user exists.

Research against the live API and the Rust ecosystem established the facts this design rests on. Each is verifiable:

- **`yandex-music` 0.7.0** (crates.io, repo `vyfor/yandex-music-rs`, MIT, published 2026-07-17) is the most adopted Rust client. It contains **no authentication code at all** — it is a pure bearer-token consumer. `YandexMusicClient::builder(token).build()` sets exactly two headers: `Authorization: OAuth <token>` and `X-Yandex-Music-Client`. It exposes ~69 async methods across account, album, artist, landing, playlist, queue, rotor, search and track.
- It declares `reqwest ^0.13.2`. Our workspace pins `reqwest 0.12.24`. Different semver-major lines.
- `tokio` and `dotenv` are **dev-dependencies only**, and no `tokio` symbol appears in its `src/`. The crate is executor-agnostic — it will not fight GPUI's executor.
- **Restriction is field-driven.** A token-less request for a Plus-gated track returns HTTP 200 with `preview: true`, `previewDurationMs: 30000`, `availableForPremiumUsers: true`, `availableFullWithoutPermission: false`, and a `download-info` payload resolving to a ~30s, 128 kbps slice. There is no distinguishing error code.
- **Anonymous access is partial.** `GET /account/status` succeeds with no token and reports `permissions: ["landing-play", "feed-play", "mix-play"]`. `GET /search` and `GET /tracks/{id}` succeed fully. But `GET /landing3?blocks=chart` returns **HTTP 400** (`eitherUserId: Parameter with custom binder is not bound`) — landing, feed and charts require a bound account.
- **`grant_type=password` is a dead end.** The reference Python library deprecated it in favour of device flow. It cannot satisfy the 2FA `auth_challenge` step, and Yandex gates unusual logins behind captcha that a bare form POST cannot answer. App Passwords do not apply — they scope to IMAP/SMTP/CalDAV, not the Music API.
- The whole ecosystem is unofficial. The crate's own README: *"Made exclusively for educational purposes only. Not affiliated with Yandex in any way."*

GPUI constraints that shape the UI half: there is **no z-index** — later siblings paint over earlier ones, so the account popover must be mounted through the `Root` overlay layer rather than by reordering navbar children. There is **no `position: sticky` and no backdrop filter**. `svg()` rasterises to an **alpha mask** tinted by the element's own computed `text_color`; an `svg` with no `text_color` set *on itself* paints nothing, and colour in the file is discarded. GPUI cannot resolve `<use href="sprite.svg#id">` — every menu icon must be its own file under `packages/ui/assets/icons`.

## Goals / Non-Goals

**Goals:**

- A first launch that is immediately useful with no account, and honest about what it cannot do.
- One authoritative session state that every view reads and none duplicates.
- A token acquisition path that survives 2FA.
- Token at rest in the OS keychain, never in the repo, never in a log.
- An account menu that is the single entry point for identity and app-level settings.

**Non-Goals:**

- Audio decoding and output. The API layer resolves a signed URL; nothing in this change plays it. `symphonia`/`rodio`/`cpal` selection is a separate change.
- Populating Collections or Home with real content. Sections stay structural.
- Functional Language and Appearance pickers. They render and open; they change nothing.
- Ynison (cross-device playback sync) and `POST /plays` reporting. Both are open upstream issues in `yandex-music`; neither is needed yet.
- Offline caching, download-for-offline, lossless tier handling.

## Decisions

### Adopt `yandex-music` 0.7.0; retire the hand-rolled client

`packages/ymapi` becomes a thin wrapper over `yandex-music` rather than a from-scratch HTTP client. We get ~69 endpoint methods, typed models, and — critically — both stream-URL signing schemes already implemented: the legacy MD5 `download-info` path and the newer HMAC-SHA256 `get-file-info` path. Reimplementing the signing dance is pure downside risk.

*Alternative considered — hand-roll everything.* Rejected: we would be reverse-engineering signing constants that the crate already tracks upstream.

*Alternative considered — `yamuse` or `yamu`.* Both are newer, both ship device-flow auth built in, and `yamuse` has Ynison. Both are also weeks old with near-zero adoption (0★ and 2★ respectively, one self-labelled "experimental"). Rejected for now on maturity. Worth revisiting if our own device-flow implementation proves burdensome — the auth module is deliberately isolated so swapping is cheap.

**Resolve the reqwest split by aligning on the dependency's line.** `ymapi` drops its direct `reqwest 0.12.24` pin and uses `yandex-music`'s client. Keeping both compiles fine but yields two reqwest copies in the graph and makes a shared `reqwest::Client` impossible — `from_client()` would reject a 0.12 client on type grounds. One TLS stack, one client.

### Device Authorization Grant as the primary sign-in

RFC 8628. No embedded browser, no password ever touching our process, and it survives 2FA because the challenge happens in Yandex's own web UI:

```
POST https://oauth.yandex.ru/device/code
  client_id=<public Yandex Music client id>&device_id=<random>&device_name=<app name>
  → { device_code, user_code, verification_url, interval, expires_in }

# show user_code + verification_url; open verification_url in the system browser; then poll:
POST https://oauth.yandex.ru/token
  grant_type=device_code&code=<device_code>&client_id=...&client_secret=...
  → 400 "authorization_pending" until the user confirms
  → { access_token, refresh_token, expires_in, token_type }
```

Poll at the server-supplied `interval`; never faster. Stop at `expires_in` and report expiry as a distinct, retryable state.

*Alternative considered — implicit flow in an embedded webview.* `gpui-component` ships a `webview` module behind a `wry` feature flag, so this is available. Rejected as primary: it drags in a full browser engine, and scraping the token out of a URL fragment is brittle. Device flow needs no webview at all.

*Alternative considered — QR login via `passport.yandex.ru`.* Closest to the official client's UX, but requires scraping a CSRF token out of HTML and a five-request choreography through undocumented passport endpoints. Highest breakage surface. Rejected.

*Alternative considered — keep `grant_type=password`.* Rejected on evidence: cannot satisfy 2FA, captcha-gated, deprecated upstream.

**Manual token paste as a documented fallback.** A field that accepts a pasted `OAuth` token, validated by calling `/account/status`. This is the entire onboarding of `yamusic`, a real TUI player built on this same crate. It costs one text input and rescues every user for whom device flow breaks.

### The OAuth client credentials are configuration, not secrets

The `client_id`/`client_secret` device flow needs is the public Yandex Music Android pair, reused by every third-party client in this ecosystem. It is not a secret — but it is also not something to compile into the binary, because it may need rotating when Yandex changes it. It stays in the environment, loaded via `.env` in development, exactly as `Config::from_env()` already does.

The user's account password is a different matter entirely: with device flow, **we never receive it**. That is the strongest argument for this decision.

### Session state is a state machine, and it is not a boolean

`Anonymous | Authenticating | Authenticated { .. } | Failed { reason }`. Modelled as a Rust enum so illegal states are unrepresentable — there is no way to be authenticated without a token, or authenticating without an in-flight request.

`Failed` carries a typed reason: `BadCredentials`, `SecondFactorRequired`, `Network`, `Service`, `Expired`. The UI branches on this. "Network is down" and "your token was rejected" must not render the same message.

Restoration on launch is `Anonymous` first, paint, *then* validate the stored token in the background. First paint never waits on the network.

### Capability is derived, not stored

The player asks the session for a capability rather than checking `is_authenticated` at each call site. Capability comes from two sources: `AccountStatus.plus.has_plus` and `skips_per_hour` for the account tier, and the per-track `preview` / `previewDurationMs` / `availableFullWithoutPermission` fields for the specific track.

Preview duration is **read from the response**, never hard-coded to 30s. The 30s figure was observed for the anonymous case only; a signed-in free-tier account may differ, and that was not independently verified.

### Anonymous surfaces call only token-less endpoints

Since `landing3` hard-fails without a bound account, the anonymous main screen cannot be a landing feed. `Home` stays a placeholder in this change. Search and track/album/artist metadata are the endpoints that work anonymously — they are the anonymous content path when content work begins.

Guarding this at the client layer rather than per-call-site: the wrapper refuses account-bound requests while the session is `Anonymous`, returning a typed "requires account" outcome instead of issuing a request that will 400.

### Token at rest in the OS keychain

The `keyring` crate, under an app-specific service name. Never a file in the repo, never `.env` (which holds development configuration, not user tokens), never a log line. Credential-bearing types get a manual `Debug` implementation that redacts — a derived `Debug` on a token struct is how tokens end up in logs.

Keychain failure is not fatal: sign-in completes for the session and the user is told persistence is unavailable.

### Account menu uses `gpui-component`'s `Popover`

Verified present in 0.5.1: `popover::Popover` (`new(id)`, `.anchor(Corner)`, `.trigger(..)`, `.content(..)`, `.overlay_closable(..)`) with a `PopoverState` entity exposing `is_open()`, `show()`, `dismiss()` and emitting `DismissEvent`. `menu::PopupMenu` covers the item list — `.label()`, `.icon()`, `.on_click()`, `.submenu()`, `.separator()`.

The popover anchors to the avatar at the bottom of the navbar rail, so it must open upward and to the right. Because GPUI has no z-index, it renders through the `Root` overlay layer that `gpui_component::Root` already provides — the app's outermost view is already a `Root`.

`Avatar` in `packages/ui` gains an anonymous state and a click callback. It must stay a stateless `RenderOnce` taking data and a callback; the popover state lives in `packages/desktop`.

### Language and Appearance are stubs with their real backing already identified

Both render and open; neither applies. The wiring exists for when they stop being stubs: `gpui_component::set_locale(&str)` wraps `rust_i18n::set_locale`, and `Theme::change(mode, window, cx)` switches themes. Note `ThemeMode` has exactly two variants — `Light` and `Dark`. **There is no `System`/`Auto` variant**, so a three-option Appearance picker would need us to implement "follow system" ourselves against `WindowAppearance`. The stub should list only what we can eventually deliver.

## Risks / Trade-offs

- **The entire API is unofficial and undocumented** → Isolate every Yandex-specific call behind `ymapi`. When an endpoint changes shape, one crate changes. Accept that this app can be broken by a vendor decision at any time; do not design as though there is a stability contract.
- **The public `client_id` could be revoked or rotated** → Keep it in configuration, not compiled in. A rotation becomes an `.env` edit, not a release.
- **Device flow requires the user to leave the app** → Mitigated by showing `user_code` and `verification_url` prominently, opening the browser for them, and polling automatically so returning to the app completes sign-in with no further action.
- **Two reqwest versions if the split is not resolved** → Resolved by decision: drop our 0.12 pin. Risk if a future workspace crate needs 0.12 — revisit then, do not pre-solve.
- **`yandex-music` declares no MSRV and targets edition 2021** → Edition is per-crate, so it composes with our 2024 crates. No declared MSRV means a toolchain bump upstream could surprise us; pin the version and review on upgrade.
- **Preview duration assumed constant** → Explicitly read the field. The spec forbids hard-coding it.
- **Keychain access may prompt or fail per-platform** → Degrade to session-only persistence with an explicit message rather than failing sign-in.
- **Stub pickers can read as broken** → Requirement mandates a visible provisional indication that does not read as a failure.
- **This change has no audio output**, so "playback" is untestable end-to-end → Verify the capability *decision* (correct fields read, correct UI state) independent of whether audio is produced. State this plainly rather than claiming playback works.

## Migration Plan

1. `ymapi` gains `yandex-music` and drops its direct `reqwest` pin. `get_token_data` and its `grant_type=password` path are deleted, not deprecated — leaving it invites use.
2. Add the auth module (device flow + paste fallback) behind a small trait so the mechanism can be swapped without touching callers.
3. Add keychain persistence and restore-on-launch.
4. Introduce session state at the app root; wire the avatar and popover.
5. Gate Collections' Favorites section and the player's capability display on session state.

Rollback is per-step: nothing before step 4 is user-visible, and step 5 is a conditional render that can be reverted independently.

## Open Questions

- Does the device-flow `refresh_token` actually work against this client id, and what is the real `expires_in`? The response shape is confirmed from a reference implementation; **the refresh path was not exercised live.** If refresh fails, sign-in becomes periodic rather than durable, which changes how aggressively we should keep the session alive.
- Signed-in free tier versus Plus: whether a non-Plus authenticated account gets full tracks or previews is **community consensus, not independently verified**. The capability code must read the fields either way, so this does not block — but it does change what the constraint notice should say for a signed-in free user.
- Ordering against `app-state-mvvm`. Session is the first real ViewModel. Landing MVVM first avoids writing it twice.
- Does anything else in the workspace need `reqwest 0.12`? Nothing does today.
