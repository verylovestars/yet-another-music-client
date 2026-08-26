## Context

Three facts about the current code set the starting point.

**The header is an overlay, and it has to be.** `packages/ui/src/page.rs` builds `PageContainer` as `div().relative().size_full()`, `PageHeader` as `.absolute().top_0().left_0().right_0().h(theme::STICKY_HEADER_HEIGHT)` with `STICKY_HEADER_HEIGHT = px(112.)`, and `PageContent` as an `overflow_y_scroll` column whose inner child carries `.pt(STICKY_HEADER_HEIGHT)` so the first item clears the overlay. `PageHeader::sticky(bool)` swaps `FONT_SIZE_HEADLINE_XL → FONT_SIZE_HEADLINE_XS` and applies `.bg(theme::content_background())`. The comment in the file already names the compromise: *"GPUI has no backdrop filter, so the blur behind the sticky bar is approximated with a flat fill of the page background."* `PageContent::is_scrolled(&ScrollHandle)` is `-scroll_handle.offset().y > theme::SPACE_L`, and `views/collection.rs` and `views/settings.rs` each hold a `ScrollHandle` whose only consumer is that call.

**The design deletes the whole mechanism rather than tuning it.** §9 of `design/ym-app-design.md`: *"The 112 px sticky header is replaced by a fixed 64 px row, title left, search right. GPUI has no backdrop-filter, so the sticky mode was painting a flat `content_background` substitute. A fixed row removes the substitution entirely; `STICKY_HEADER_HEIGHT` and `PageContent::is_scrolled` are then unnecessary."* A fixed row is not a weaker sticky header; it is the removal of the reason a sticky header needed a fake backdrop at all.

**The search half exists on the API side and nowhere else.** `packages/ymapi/src/client.rs` has `pub async fn search(&self, text: &str) -> Result<Vec<TrackSummary>, ApiError>`, documented in the crate as *"Succeeds without a token, so it is the anonymous content path."* It maps `results.tracks` into `TrackSummary { id, title, artists, cover_uri, duration }`. `runtime::run` puts the reqwest future on this crate's own tokio runtime and hands the answer back through a oneshot channel, so a GPUI task can await it with no reactor. There is no debounce anywhere, no query state, and no results surface. `packages/ui/assets/icons` holds 17 files and `search.svg` is not one of them — `design-tokens-and-theme` adds it.

The design was re-read from `ym-app-design.pen` while writing this document, because §3 of the extraction records the header as *"64 px tall on Home/Collection (54 on Settings)"*, which reads as though Settings might omit the field. It does not. All three `Header` frames carry identical properties — `padding [16,21]`, `gap 21`, `justifyContent space_between`, `alignItems center` — and all three contain the same `Search` frame at `260×32`. The 54 vs 64 difference is a measurement in the design file, not a property, and this change treats header height as a *consequence* of padding plus tallest child rather than as a constant to hard-code.

### GPUI constraints that shape this design

- **No `position: sticky`.** The only way to pin a row over a scroller is an absolutely positioned sibling driven by a `ScrollHandle`. Removing the pin removes the handle.
- **No backdrop filter.** A row that overlaps scrolling content can only hide it by painting an opaque fill. That substitution is the defect being removed, so no view may reintroduce it.
- **No z-index.** Later siblings paint over earlier ones. A search results *dropdown* would therefore have to be the last child of the root — the same slot the account popover already occupies (`account-menu-redesign`). Two things fighting for one slot is a design smell, and it is one reason results render in the body instead.
- **`svg()` rasterises to an alpha mask** tinted by the element's own computed `text_color`; colour inside the file is discarded and an `svg` with no `text_color` on itself paints nothing. The 15 px `search` glyph must set `text-tertiary` on itself, not inherit it from the field.
- **A flex child that must shrink needs `min_w_0`.** The header is `space_between` with a fixed-width field, so the title is the child that must be allowed to shrink.
- **`render` must not mutate or request a redraw.** Debounce scheduling therefore happens in the input event handler, never during render.
- **Views never await.** The ViewModel spawns; the task applies the result back onto the ViewModel and notifies.

## Goals / Non-Goals

**Goals:**

- A header row that is a sibling of the scroll area, identical on all three routes, with no scroll-derived state anywhere in the app.
- Delete `STICKY_HEADER_HEIGHT`, `PageHeader::sticky`, `PageHeaderKind` and `PageContent::is_scrolled` outright, along with the two `ScrollHandle` fields that existed only to feed them.
- A real, focusable text input that looks exactly like the drawn field.
- A complete search flow against the real `ymapi::YMApi::search`: debounce, cancel-on-supersede, observable in-flight, distinct empty and failure states, restore-on-clear.
- Search that works for a guest, because the endpoint is token-less.
- Keyboard control: Escape clears, and the field is reachable without a mouse.

**Non-Goals:**

- The rail, the content card frame, the screen bodies, the player bar. Other changes own those.
- The track row visual and the section-title style. Defined by `home-feed` / `collection-library`; consumed here.
- Searching anything other than tracks. `SearchOptions` returns albums, artists and playlists too, but `YMApi::search` maps only `results.tracks`, and this change does not widen it.
- Search history, suggestions, autocomplete, "did you mean", filters and tabs over result types. None are drawn.
- Playing a result. Activating a row routes to whatever `player-bar-redesign` exposes; audio decode/output remains a workspace non-goal.
- Persisting a query across launches.

## Decisions

### The header is a sibling of the scroll area, not an overlay

`PageContainer` becomes a `v_flex` whose two children are the header row and the scroll area. The header keeps its natural height; the scroll area takes the rest. Content is clipped by the scroll area's own bounds, so it never passes under the header, so there is nothing to hide.

Concretely: header `h_flex gap 21, padding [16,21], justify space_between, items center, w_full`; scroll area `v_flex gap 19, padding [0,21,21,21], clip`. Note the scroll area's zero top padding — the header's 16 px bottom padding is the whole gap between the two.

*Alternative considered — keep the absolute header and simply stop collapsing it.* Rejected: the overlay is what forces `PageContent` to reserve `pt(STICKY_HEADER_HEIGHT)`, and a reserved inset that must stay in sync with a header height constant is exactly the coupling being removed. It would also leave content visibly sliding under a transparent row.

*Alternative considered — keep `sticky` behind a feature flag or a deprecation window.* Rejected: `packages/ui` has three call sites, all in this repo, all changed by this proposal. A retained sticky mode is an invitation to paint the `content_background` substitute again.

### `PageContent` keeps its scroll offset in element state, not in a view-owned handle

Once nothing reads the offset, nothing needs a handle. The scroll container keeps `.id(..)` — GPUI requires a stable id for scrolling — and each route passes its **own** id so two routes cannot share one offset. `track_scroll` is dropped.

*Alternative considered — keep the `&ScrollHandle` parameter "in case someone needs the offset later".* Rejected: it is the API shape that made two views carry dead state. A future feature that genuinely needs the offset can add the parameter back with a caller that reads it.

**Risk accepted and scheduled for verification:** whether a scroll offset survives a route switch is an element-state question, not something to assert from a document. Task 2.5 verifies it in the running app rather than claiming it here.

### The search field is a stateless `packages/ui` widget over a `gpui_component` `InputState`

`gpui_component::input` provides `InputState` (`placeholder`, `value()`, `focus()`, `clean_on_escape()`) and `Input`/`TextInput` (`prefix`, `suffix`, `appearance`) with `InputEvent::{Change, PressEnter, Focus, Blur}`. Building a text editor by hand — caret, selection, IME, clipboard — is not work worth repeating.

The widget in `packages/ui` is a `RenderOnce` that takes `&Entity<InputState>` plus geometry and renders the drawn chrome: `260×32`, radius-m 8, fill `bg-sunken`, `h_flex gap 8, padding [0,10]`, the 15 px `search` icon in `text-tertiary` as a prefix, the input with `appearance(false)` so gpui-component paints no border of its own, placeholder text 12/normal `text-tertiary` reading `"Трек, альбом, исполнитель"`. `InputState` is a gpui-component entity, not a ViewModel, so this respects `app-state`'s rule that `packages/ui` never accepts a ViewModel.

*Alternative considered — put the input entity in `packages/ui`.* Rejected: it would make the widget stateful and drag ownership of the editing buffer into a crate whose contract is stateless widgets and tokens.

*Alternative considered — render a fake field with no real input and open a modal to type in.* Rejected: the design draws an inline field, and a modal for a search box is a worse interaction than the one being replaced.

### The editing buffer and the query are separate, with a one-way sync

`InputState` holds the characters the user is typing; it is render-local, like a focus handle, and lives on the view. The ViewModel holds the query it has acted on plus the result state. The view forwards `InputEvent::Change` into a ViewModel command; the ViewModel never writes back into `InputState` **except** for one explicit clear command.

This is the only place two representations of the same text exist, so it is stated plainly rather than hidden: the buffer is the source of truth for what is displayed, the ViewModel is the source of truth for what was searched.

*Alternative considered — hold the query only in the ViewModel and rebuild `InputState` from it each frame.* Rejected: setting the value on every keystroke fights the caret and the IME.

### Debounce interval: **250 ms**, implemented as a single replaceable task

On each `Change`, the ViewModel stores the new query, sets the pending state, notifies, and assigns a fresh task to one field:

```
self.task = Some(cx.spawn(async move |this, cx| {
    cx.background_executor().timer(DEBOUNCE).await;   // 250 ms
    let result = api.search(&query).await;            // ymapi::run bridges back
    this.update(cx, |this, cx| { this.apply(result); cx.notify(); }).ok();
}));
```

Assigning the field drops the previous task, and **dropping a GPUI task cancels it**. One field therefore buys three things at once: the debounce, latest-wins cancellation of a superseded request, and the guarantee that a stale response can never overwrite a newer one. No sequence numbers, no comparing the response's query against the current one.

Why 250 ms: a competent typist emits a character every 120–200 ms, so 250 ms fires once per pause rather than once per keystroke, while still landing inside the ~300 ms window where a response still feels like a direct consequence of typing.

*Alternative considered — no debounce.* Rejected: one HTTP request per keystroke against an unofficial, undocumented, rate-limit-unknown API.

*Alternative considered — 100–150 ms.* Rejected: short enough that a mid-word pause fires a request for a prefix the user never meant to search.

*Alternative considered — 500 ms.* Rejected: reads as lag. Yandex's own client responds well inside half a second of a pause.

*Alternative considered — search only on Enter.* Rejected: the design draws no submit affordance of any kind, so an Enter-only field would look identical to a live one while behaving differently.

*Alternative considered — a separate debounce timer entity, or comparing sequence numbers on the response.* Rejected as strictly more machinery for the same guarantee that one task field already gives.

### The pending state covers the debounce window as well as the request

If pending began only when the HTTP call started, the indicator would blink on and off between keystrokes. It begins the moment the query changes and ends when a result, an empty result or a failure lands. The user perceives one continuous "working" state.

### Results replace the body of the current page; they are not a dropdown and not a route

While a query is active, the scroll area renders the results instead of the page's own children. The header — and therefore the field, the caret and the query — stays exactly where it is. Clearing the query restores the body unchanged.

Three reasons: GPUI has no z-index, so a dropdown must be a root-level overlay competing with the account popover; a full route would put search into navigation history and destroy the page's state; and replacing the body keeps the answer in the same visual container as the question, one gap below it.

*Alternative considered — a dropdown panel under the field.* Rejected on the z-index/overlay conflict above, and because a 260 px-wide panel is too narrow for a track row that carries cover, title, artist and duration.

*Alternative considered — a dedicated `/search` route.* Rejected: navigation would have to be synthesised on the first keystroke and unwound on clear, and the rail's active item would have to represent a route the rail does not draw.

*Alternative considered — render results below the page body rather than instead of it.* Rejected: it puts the answer off-screen behind whatever the page already shows.

### Search state is route-scoped, not rooted

`app-state` already rules on this: *"State that is meaningful only while one route is open is owned by that route's ViewModel"* and *"Route-scoped state is not rooted."* Each route view constructs its own search ViewModel, so navigating away discards the query and the results, and a route can never display another route's results.

*Alternative considered — one rooted search ViewModel shared by all three headers.* Rejected: it would need an explicit clear-on-navigation rule to avoid leaking Collection's results into Settings' body, which is the same behaviour with extra lifetime.

### Any non-empty trimmed query searches; there is no minimum length

Whitespace-only input is treated as empty — body restored, no request. Otherwise a single character searches.

*Alternative considered — require two or three characters.* Rejected: a one-character field that silently does nothing is indistinguishable from a broken one, and there is nowhere in the drawn design to explain a minimum.

### The failure state distinguishes nothing beyond "it did not work"

`ApiError` already distinguishes network, service and configuration failures, and `account-session` requires sign-in failures to be told apart. Search is different: every failure mode has the same remedy — try again — so one failure state with one message and a retry control is the honest UI. The underlying `ApiError` is still what the ViewModel stores, so a future change can split the message without changing the shape.

### Search never consults session state

`YMApi::search` calls `client.search(..)` directly with no `require_account()` guard, unlike `liked_track_ids` and `landing_block_count`. That is deliberate upstream, and this change preserves it: the search flow never reads `SessionVm`, never branches on `is_authenticated()`, and never renders a sign-in prompt in place of results. `guest-mode` requires that anonymous browsing use token-less endpoints and that an anonymous state is never a dead end — a guest who searches gets real tracks, and activating one hands off to the player, which applies its own preview limit and its own sign-in route as `guest-mode` already specifies.

### Copy the design does not draw

The design draws the field and no results screen, so these strings are deliberate extensions. Each is recorded here with its exact Russian text, and each reuses a scale the design already defines:

| surface | string | style |
| --- | --- | --- |
| Results section title | `"Треки"` | 15/700 `text-primary` (section-title scale, §4.2) |
| Pending | `"Ищем…"` | 13/normal `text-secondary` |
| Empty — title | `"Ничего не нашлось"` | 15/700 `text-primary` |
| Empty — detail | `"Попробуйте другой запрос"` | 12/normal `text-tertiary` |
| Failure — title | `"Не удалось выполнить поиск"` | 15/700 `text-primary` |
| Failure — detail | `"Проверьте подключение и попробуйте ещё раз"` | 12/normal `text-tertiary` |
| Failure — retry control | `"Повторить"` | 13/normal, padding [8,14], radius-m, 1px `border-hairline` |

`"Треки"` is the word the design already uses for the tracks tab in the Collection toolbar (§5), so the results heading introduces no new vocabulary. The retry control copies the geometry of the `"Выйти"` button drawn in the Settings account row (§6) rather than inventing a button style. `"Ищем…"` uses U+2026, and `"ещё"` keeps its ё, matching the design's rule that copy is reproduced verbatim including ё.

### Keyboard: Escape clears, `cmd-f` / `ctrl-f` focuses

Escape is handled by giving `InputState` `clean_on_escape()`. Clearing the buffer emits `InputEvent::Change` with an empty value, so Escape travels the same code path as deleting the last character by hand — one definition of "the query became empty", not two.

Escape only reaches the field when the field owns focus, which is what keeps it from colliding with the account popover. That collision matters because of a **known unfixed defect recorded in the archived `guest-mode-and-auth` change**: Escape dismisses the account popover but focus does **not** return to the avatar afterwards, because `PopoverState::toggle_open` focuses `tracked_focus_handle` when one is set and wiring `Popover::track_focus` to the avatar would stop Escape reaching the popover's key context at all. The consequence for this change is a hard requirement: clearing the query on Escape must be conditional on search owning focus, so that a user who presses Escape to close the popover — and lands with focus nowhere in particular — cannot silently lose a query they were typing.

For reaching the field without a mouse, the page binds `cmd-f` (macOS) / `ctrl-f` in its own key context and focuses the field. One caveat is on record: `gpui_component::input` binds those same chords to its own `Search` action inside the `Input` key context (`input/state.rs:216-218`). Once focus is *in* the field the Input context sees the chord first, so the page binding is only expected to fire when the field is not focused — which is the only time it is useful. Task 6.2 verifies this in the running app rather than assuming it.

## Risks / Trade-offs

- **A change to `packages/ui` breaks every route at once.** All three views are edited in the same change; there is no half-migrated state where one route is sticky and another is fixed. Mitigated by the removal being mechanical and `cargo check -p desktop` catching every call site.
- **Scroll position may not survive a route switch once the view-owned handle is gone.** Verified in the app (task 2.5), not assumed. If it does not survive, the remedy is a handle owned by the *route's ViewModel* — route-scoped state, not view-local — and not a return of `is_scrolled`.
- **Two representations of the query text** (`InputState` buffer, ViewModel query). Bounded by the one-way sync rule: only the explicit clear command writes back.
- **250 ms is a judgement, not a measurement.** Cheap to change: one constant. If the API proves slow or rate-limited, raising it is a one-line edit and the cancellation behaviour is unaffected.
- **The search endpoint is unofficial and undocumented, like everything else in `ymapi`.** It can change shape or start rate-limiting without notice. The failure state is the whole mitigation: the UI degrades to a message and a retry, never to a panic.
- **Results are tracks only**, while the field's own placeholder says `"Трек, альбом, исполнитель"`. The placeholder is verbatim from the design and is not changed; the gap is real and is listed as an open question rather than papered over.
- **`cmd-f` may be swallowed by the `Input` key context.** Recorded above with the exact source location; verified by manual run. If it is unusable, the fallback is that the field is still reachable by tab order, which the spec requires independently of any shortcut.
- **Replacing the body is a large visual jump** on the first keystroke that produces a result. Accepted: the design forbids transitions and animations (`MOTION_INTENSITY 2`, hover and active states only), so a fade is not available and would not be wanted.
- **An empty results state and a failure state can be confused** if written vaguely. Mitigated by fixing both strings in this document rather than leaving them to implementation.

## Open Questions

- Should the results heading count what it found — `"Треки"` versus something carrying a count, in the style of the Collection toolbar's `"128 треков"`? The design draws a count in the toolbar but no count for search. Shipping the bare heading is the conservative reading; a count is a one-line addition if wanted.
- The placeholder promises albums and artists, and `YMApi::search` maps only `results.tracks`. Widening it means changing `ymapi` (out of scope here) and defining album and artist row visuals (drawn only as `ShelfCard`, which is a different shape). Left open deliberately: this change ships tracks and does not alter the drawn placeholder.
- Does the field belong in the Settings header at all? The `.pen` file says yes — all three headers are identical, and Settings carries the same `260×32` field. It is nonetheless the one place where searching a track from a settings screen is odd. Implemented as drawn; flagged for the designer.
- Whether the 54 px measured height of the Settings header in `ym-app-design.pen` is intentional. Its properties are identical to Home's and Collection's, which measure 64, so this change treats height as derived from padding plus tallest child. If the designer meant a shorter Settings header, that is a property that is missing from the file.
- Should activating a result push the track to the player immediately, or select it? `player-bar-redesign` owns the answer; this change only requires that a result is activatable and that activation is not a dead end for a guest.
