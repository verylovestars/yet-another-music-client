## 1. Header row in `packages/ui`

- [x] 1.1 Rewrite `PageContainer` as a vertical column whose children are the header row and the scroll area, dropping `.relative()`; verify `cargo check -p ui`
- [x] 1.2 Rewrite `PageHeader` as a non-absolute row — `h_flex gap 21, padding [16,21], justify space_between, items center, w_full` — taking a title string and a trailing element; verify `cargo check -p ui`
- [x] 1.3 Render the title at 18/700 in `text-primary` with `min_w_0` so it is the child that shrinks; verify `cargo check -p ui`
- [x] 1.4 Confirm the header sets no background of its own, since with no content passing underneath there is nothing to conceal and GPUI has no backdrop filter; verify by grep that `content_background` appears nowhere in `packages/ui/src/page.rs`
- [x] 1.5 Confirm no header height constant is introduced and the row's height comes from its padding plus its tallest child; verify by grep that `page.rs` contains no `.h(` call on the header

## 2. Removing the sticky machinery (BREAKING)

- [x] 2.1 Delete `PageHeader::sticky`, `PageHeaderKind` and `PageContent::is_scrolled`; verify `cargo check -p ui`
- [x] 2.2 Delete `theme::STICKY_HEADER_HEIGHT`; verify with `grep -rn "STICKY_HEADER_HEIGHT\|is_scrolled\|PageHeaderKind\|\.sticky(" packages/` returning zero hits
- [x] 2.3 Change `PageContent::new` to take an element id instead of a `&ScrollHandle`, keep `overflow_y_scroll`, drop `track_scroll`, and lay it out as `v_flex gap 19, padding [0,21,21,21]` with clipping; verify `cargo check -p ui`. **Amended after task 2.5:** it takes the id *and* the handle, and keeps `track_scroll`. The handle is what persists the offset; nothing derives a visual state from it.
- [x] 2.4 Pass a distinct id per route so two routes cannot share one offset; verify `cargo check -p desktop` and `cargo clippy -p desktop` with no new warnings. **Amended after task 2.5:** the `scroll_handle` field is *kept* on all three route views, Home included. It is no longer dead — it is the only thing that survives a route switch. `app-state` names scroll handles as render-local view state, which is why it stays on the view.
- [x] 2.5 Manual check: **the offset was lost.** With no handle, GPUI drops the element state of an element it did not render last frame, so returning to a route reset its scroll to the top — observed on Home with a long results list. Fixed by giving each route view its own `ScrollHandle` and passing it to `PageContent`; re-checked and the offset is now identical before and after switching to Collection and back. Not moved onto a ViewModel: the route views survive navigation, and `app-state` lists scroll handles as render-local. `is_scrolled` stays deleted.
- [x] 2.6 Manual check in `cargo run -p desktop`: on every route, scroll the body and confirm no content is drawn under the header and the title never changes size

## 3. Search field widget

- [x] 3.1 Confirm `design-tokens-and-theme` has landed the `search` icon as its own file and an `AppIcon` variant; verify `cargo test -p ui every_icon_resolves_to_an_embedded_file`
- [x] 3.2 Add the search field as a `RenderOnce` in `packages/ui` taking a `gpui_component::input::InputState` entity and no ViewModel: `260×32`, radius-m 8, fill `bg-sunken`, `h_flex gap 8, padding [0,10]`; verify `cargo check -p ui`
- [x] 3.3 Render the 15×15 `search` glyph with `text-tertiary` set on the glyph element itself, since an `svg` that inherits no `text_color` paints nothing; verify by manual run that the icon is visible
- [x] 3.4 Set the placeholder to `"Трек, альбом, исполнитель"` at 12/normal in `text-tertiary` and disable gpui-component's own field chrome so only the drawn chrome shows; verify `cargo check -p ui`
- [x] 3.5 Confirm `packages/ui` still imports no ViewModel type; verify with `grep -rn "Vm\b" packages/ui/src` returning zero hits
- [x] 3.6 Manual check in `cargo run -p desktop`: click the field, type, delete, select and paste, and confirm the placeholder disappears on the first character and returns when the field is emptied

## 4. Search ViewModel and the API call

- [x] 4.1 Add a route-scoped search ViewModel in `packages/desktop/src/viewmodel/` that does not implement `Render` and holds the query, the state and one task handle; verify `cargo check -p desktop`
- [x] 4.2 Model the state so pending, non-empty results, empty results and failure are four distinct variants and failure carries the `ApiError`; verify `cargo check -p desktop`
- [x] 4.3 Add the query-changed command: store the query, enter pending, `cx.notify()`, then assign a fresh task to the single task field so the previous one is dropped and cancelled; verify `cargo check -p desktop`
- [x] 4.4 Have the task await a 250 ms timer before calling `ymapi::YMApi::search`, apply the result to the ViewModel and notify; verify `cargo check -p desktop`
- [x] 4.5 Confirm no new endpoint is added to `packages/ymapi` and no account check guards the search path; verify with `git diff --stat packages/ymapi` showing no changes
- [x] 4.6 Treat an empty or whitespace-only query as no query: no request, state returns to idle; verify with a headless test `a_whitespace_query_issues_no_request` in `cargo test -p desktop`
- [x] 4.7 Add a headless test `typing_debounces_into_a_single_request` that advances the test clock across a burst of query changes and asserts one request; verify `cargo test -p desktop`
- [x] 4.8 Add a headless test `a_superseded_search_result_never_renders` asserting a cancelled request cannot overwrite a newer query's state; verify `cargo test -p desktop`
- [x] 4.9 Add a headless test `a_failed_search_is_a_state_not_a_panic` asserting the failure variant is reached and no unwrap occurs on the error path; verify `cargo test -p desktop`
- [x] 4.10 Confirm by review that no view awaits and no view assigns to the ViewModel's fields; verify `cargo clippy -p desktop` with no new warnings

## 5. Results body

- [x] 5.1 Render the search state in place of the route's own children while the query is non-empty, and restore the route's children when it is empty; verify with a headless test `clearing_the_query_restores_the_page_body` in `cargo test -p desktop`
- [x] 5.2 Render results with the designed track row — cover 40, title 13/500, artist 12/normal, duration — and define no second row; verify by grep that exactly one track-row type exists in the workspace. **Amended:** this change lands *before* `home-feed`, so the row did not exist to consume. `ui::TrackRow` is added here in the shape `home-feed`'s `design.md` specifies — including the two-callback split — and `home-feed` and `collection-library` consume it. There is one row type, not two.
- [x] 5.3 Render the results heading `"Треки"` at 15/700; verify `cargo check -p desktop`
- [x] 5.4 Render the pending state as `"Ищем…"` at 13/normal in `text-secondary`; verify `cargo check -p desktop`
- [x] 5.5 Render the empty state as `"Ничего не нашлось"` at 15/700 with `"Попробуйте другой запрос"` at 12/normal in `text-tertiary`; verify `cargo check -p desktop`
- [x] 5.6 Render the failure state as `"Не удалось выполнить поиск"` at 15/700 with `"Проверьте подключение и попробуйте ещё раз"` at 12/normal in `text-tertiary`, plus a `"Повторить"` control at padding [8,14], radius-m, 1px `border-hairline`, label 13/normal; verify `cargo check -p desktop`
- [x] 5.7 Wire `"Повторить"` to re-run the current query through the same ViewModel command; verify `cargo check -p desktop`
- [x] 5.8 Confirm every visible Russian string in this change matches `design/ym-app-design.md` or the extension table in `design.md` character for character, including ё and the `…` in `"Ищем…"`; verify by grepping each string against both documents
- [x] 5.9 Manual check: three visibly different states confirmed. Many hits (`Мукка`) rendered the `"Треки"` heading and a scrollable list of rows; a nonsense term rendered `"Ничего не нашлось"` with `"Попробуйте другой запрос"`; and a run with `HTTPS_PROXY` pointed at a closed port rendered `"Не удалось выполнить поиск"`, `"Проверьте подключение и попробуйте ещё раз"` and the `"Повторить"` control, with no panic. The proxy was used instead of taking the machine's network down.

## 6. Keyboard

- [x] 6.1 Enable `clean_on_escape` on the input state so Escape empties the buffer and the resulting change event drives the same clear path as manual deletion; verify with a headless test `escape_clears_the_query_through_the_change_path` in `cargo test -p desktop`
- [x] 6.2 Bind `cmd-f` / `ctrl-f` to focus the field, and record that `gpui_component::input` binds the same chords to its own `Search` action inside the `Input` context; verify by manual check that the chord focuses the field when the field is not focused. **Amended:** bound in the *shell's* key context, not the page's. An action travels from the focused element up to the root, and with focus outside the page nothing in the page is on that path; the shell always is. Verified: with focus in the body, `cmd-f` focused the field and typing went to the query.
- [x] 6.3 Confirm the field is reachable by keyboard alone even if the chord is unusable; verify by manual check in `cargo run -p desktop` using tab traversal only
- [x] 6.4 Manual check in `cargo run -p desktop`: type a query, open the account popover, press Escape to dismiss it, and confirm the query and results survive — the known defect that focus does not return to the avatar must not turn a second Escape into a silent query loss

## 7. Verification

- [x] 7.1 `cargo check --workspace` passes
- [x] 7.2 `cargo clippy --workspace` passes with no new warnings
- [x] 7.3 `cargo test --workspace` passes
- [x] 7.4 `grep -rn "STICKY_HEADER_HEIGHT" .` over the working tree returns hits only in `openspec/` and `design/`, never in `packages/`
- [x] 7.5 Manual check in `cargo run -p desktop`: all three routes show the correct title — `"Главное"`, `"Коллекция"`, `"Настройки"` — with the same header layout and the same field
- [x] 7.6 Manual check while signed out: search returns real tracks, and activating one reaches the player rather than a sign-in wall. **Observed:** searching `Скриптонит`, `Лауд` and `Мукка` anonymously returned real tracks; activating one put its title and artist in the player bar, flipped the glyph to pause, and left the guest notice in place with its sign-in route. The notice became the per-track preview limit read from the response — `PlaybackLimit::Preview` — rather than the standing session notice, which is the first time `guest-mode`'s response-fields requirement has had real content to exercise. This needed one small addition beyond the header and the field: `PlayerVm::play_track`, taking the `TrackSummary` field shape `player-bar-redesign` was already going to move to.
