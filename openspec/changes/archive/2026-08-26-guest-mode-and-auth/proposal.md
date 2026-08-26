## Why

The app has no concept of a user. `ymapi` exposes a single `get_token_data(username, password)` call that nothing invokes, no token is ever stored, and every view renders as if content were freely available. A first-run user currently sees an empty shell with no way to sign in and no explanation of why nothing plays.

We want a first launch that is useful without an account: the app opens straight to the main screen, browsable, with playback degraded to whatever the Yandex Music API grants an unauthenticated client. Signing in is offered, never forced. This also gives us a real auth boundary to hang the rest of the feature work on — Favorites, playlists and full-length playback all depend on knowing who the user is.

## What Changes

- Introduce an explicit session state (`Anonymous` / `Authenticating` / `Authenticated` / `Failed`) owned at the app root and readable by every view. It is the single source of truth for "is there a user".
- App launches into the main screen as `Anonymous`. No sign-in wall, no modal on startup.
- Playback is capability-gated by session state rather than assumed. An anonymous user gets whatever the API returns for a token-less client; the UI states the limit plainly instead of failing silently.
- Collections renders the same layout for anonymous and authenticated users, minus the Favorites section. Neither state ships real content in this change — sections are structural placeholders.
- The navbar avatar becomes an interactive account entry point. Anonymous renders the placeholder avatar (`images/default-avatar.webp`, already embedded) with no Plus ring.
- Clicking the avatar opens a popover containing: a "Please sign in in account" prompt with a **Login** button, plus **Settings**, **Language** and **Appearance** entries. Language and Appearance are dummy entries in this change — they render and open, but the pickers are non-functional stubs.
- Add token acquisition and persistence. The token is written to the OS keychain, never to a file in the repo, and never logged.
- Sign-out clears the token and returns the session to `Anonymous`.

**BREAKING**: `ymapi::YMApi` gains a token-carrying client mode; `get_token_data` is replaced by a login flow chosen in `design.md`. The current `grant_type=password` call is not a viable production path (2FA and captcha break it) and is superseded.

## Capabilities

### New Capabilities

- `account-session`: session state machine, token acquisition, secure token persistence, restore-on-launch, sign-out. Owns the answer to "who is the user and what may they do".
- `guest-mode`: what an unauthenticated user sees and can do — main screen access, browsable Collections without Favorites, degraded playback with an explicit reason, and the upgrade path into sign-in.
- `account-menu`: the avatar entry point and its popover — sign-in prompt, Login action, Settings, Language picker, Appearance picker, and the authenticated variant of the same menu.

### Modified Capabilities

None. `openspec/specs/` is empty; this is the first change to define behavior.

## Impact

**Packages touched:** `packages/ymapi`, `packages/ui`, `packages/desktop`.

- `packages/ymapi` — token-aware client, login flow, error taxonomy that distinguishes "unauthenticated", "needs Plus" and "network failure". New dependency for the chosen login mechanism (decided in `design.md`).
- `packages/ui` — `Avatar` gains an anonymous/placeholder state and click handling; new account-menu popover component; new icons for the menu entries (each icon is its own SVG file — GPUI cannot resolve sprite `<use href>`).
- `packages/desktop` — session entity at the root, capability gating in `Collection` and `Player`, popover wiring in the navbar.
- New dependency for keychain access. **No credential may be added to the repo** — `.env` is git-ignored and holds local development values only.
- Depends on the `app-state-mvvm` change for where session state lives. If that change lands first, session is a ViewModel; if not, it is a root entity. Requirements here are written to be independent of that choice.
