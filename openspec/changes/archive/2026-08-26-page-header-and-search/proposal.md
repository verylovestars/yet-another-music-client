## Why

Every route in the app is currently built out of `PageContainer` + `PageHeader` + `PageContent` from `packages/ui`. `PageHeader` is absolutely positioned over the scrolling body, occupies a 112 px band (`STICKY_HEADER_HEIGHT`), and swaps its title from `FONT_SIZE_HEADLINE_XL` to `FONT_SIZE_HEADLINE_XS` once `PageContent::is_scrolled` reports a scroll offset past `SPACE_L`. Because GPUI has no backdrop filter, the collapsed state cannot blur what passes underneath it, so it paints a flat `content_background()` fill instead — a substitute for translucency rather than translucency. `views/collection.rs` and `views/settings.rs` each own a `ScrollHandle` for no reason other than feeding `is_scrolled`.

The design retires all of it. §9 of `design/ym-app-design.md` states the reason in the designer's own words: *"GPUI has no backdrop-filter, so the sticky mode was painting a flat `content_background` substitute. A fixed row removes the substitution entirely; `STICKY_HEADER_HEIGHT` and `PageContent::is_scrolled` are then unnecessary."* The replacement is a fixed row inside the content card: page title on the left, a search field on the right.

That search field is the second half of this change. The app has no query state, no debounce and no results surface anywhere today, while `ymapi::YMApi::search` already exists and is anonymous-capable (`GET /search` needs no token). The design draws the field but no results screen, so this change defines the whole flow — typing, debounce, in-flight, results, empty, failure, clear — rather than shipping a text box that does nothing.

## What Changes

- `PageHeader` becomes a fixed row that is a **sibling** of the scroll area rather than an overlay on top of it: `h_flex gap 21, padding [16,21], justify space_between, items center`, page title 18/700 `text-primary`, trailing slot for the search field. Nothing scrolls underneath it, so nothing needs to be hidden by a painted background.
- The three page titles come straight from the design: `"Главное"`, `"Коллекция"`, `"Настройки"`.
- `PageContent` becomes the scroll area the design describes: `v_flex gap 19, padding [0,21,21,21], clip`. It no longer reserves a top inset for a header and no longer needs a `ScrollHandle` handed in from the view.
- `views/collection.rs` and `views/settings.rs` lose the `ScrollHandle` field they kept only to derive header state.
- New search field widget in `packages/ui`: `260×32`, radius-m 8, fill `bg-sunken`, `h_flex gap 8, padding [0,10]`, icon `search` 15×15 `text-tertiary`, placeholder 12/normal `text-tertiary` `"Трек, альбом, исполнитель"`. It is a real text input with focus handling; the placeholder disappears as soon as a query is present.
- New search flow in `packages/desktop`: a route-scoped ViewModel owns the query and the result state. Typing schedules a debounced call to `ymapi::YMApi::search`; the in-flight state is observable; results replace the screen body while a query is active and the body is restored when the query is cleared. Empty results and network failure are distinct visible states, and failure is a state rather than a panic.
- Search works for anonymous users. `GET /search` is token-less, so the flow is never gated on session state and never dead-ends a guest.
- Results render with the designed track row (cover 40, title 13/500, artist 12/normal, duration) and the 15/700 section title. This change **does not** define that row — it consumes the one `home-feed` / `collection-library` define.
- Keyboard: Escape clears the query and returns the body; the field is reachable without the mouse.

**BREAKING**: `packages/ui` removes `theme::STICKY_HEADER_HEIGHT`, `PageHeader::sticky`, `PageHeaderKind` and `PageContent::is_scrolled`, and `PageContent::new` no longer takes a `&ScrollHandle`. Every current call site in `packages/desktop` changes. These are deleted, not deprecated — a sticky mode left in the crate invites a caller to reintroduce the background substitution the design just removed.

## Capabilities

### New Capabilities

- `page-header`: what the fixed header row is, what it contains, how it relates to the scroll area, and the explicit prohibition on painting a background substitute for translucency.
- `search`: the search field's appearance and focus behaviour, and the full query flow — debounce, in-flight, results, empty, failure, clear, anonymous availability, and keyboard control.

### Modified Capabilities

None. The requirements this change adds are new surfaces; nothing in `app-state`, `account-session` or `guest-mode` is amended. This change is written to satisfy those specs rather than to alter them: query state is a ViewModel (`app-state`), the search request re-enters through that ViewModel, failure is a state not a panic, `packages/ui` stays free of ViewModels, and search uses only a token-less endpoint (`guest-mode`).

## Impact

**Packages touched:** `packages/ui`, `packages/desktop`. `packages/ymapi` is **not** touched — `YMApi::search(text) -> Result<Vec<TrackSummary>, ApiError>` already exists and already runs off `runtime::run`, so no endpoint is added and none is invented.

- `packages/ui` — `page.rs` is rewritten: `PageHeader` stops being absolute, `PageContent` stops reserving a header inset, and the sticky machinery is deleted. A new stateless search-field widget is added; it accepts a `gpui_component::input::InputState` entity and callbacks, never a ViewModel. `theme.rs` loses `STICKY_HEADER_HEIGHT`.
- `packages/desktop` — a search ViewModel per route, the header wired into `views/home.rs`, `views/collection.rs` and `views/settings.rs`, the results body, the focus shortcut, and the removal of two `ScrollHandle` fields. New headless tests in `headless.rs`.
- Depends on `design-tokens-and-theme` for the tokens (`bg-sunken`, `text-tertiary`, `text-primary`, `radius-m`), the type scale (18/700, 15/700, 13/500, 12/normal) and the `search` icon file — `packages/ui/assets/icons` has no `search.svg` today.
- Depends on `app-shell-redesign` for the content card the header and scroll area live inside. This change owns what is *inside* the card, not the card, the rail or the player bar.
- Depends on `home-feed` / `collection-library` for the track row visual used to render results, and on whichever of those lands first for the section-title style.
- Out of scope: the rail, the content card frame, the screen bodies themselves, the player bar.
