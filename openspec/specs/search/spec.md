# search Specification

## Purpose
TBD - created by archiving change page-header-and-search. Update Purpose after archive.
## Requirements
### Requirement: The search field is a real input matching the drawn chrome

The search field SHALL span the header's full width — `w_full()`, not a fixed width and not a `flex_1().min_w_0()` share of a row — on a line of its own beneath the page title, at height `36` with radius-m 8, filled `bg-sunken`, laid out as a horizontal row with gap 10 and padding [0,12], carrying the `search` icon at 16×16 in `text-secondary` followed by the text input and then a trailing keyboard-shortcut chip. That chrome is this widget's own, and it is what this requirement asserts. The field SHALL accept keyboard text entry, show a caret while focused, and show a placeholder reading exactly `"Трек, альбом, исполнитель"` while and only while it is empty.

The editing buffer's scale and colour are **not** this design's to state, and the requirement no longer claims them. `InputState` owns the buffer and the widget library draws it: the text run takes the library's own `foreground`, or its `muted_foreground` while the buffer is empty and the placeholder is what is showing, and the size comes from the library's `Size::Medium` rather than from the inherited text style. The app switches only that library's light/dark mode and never maps this design's tokens onto its palette, so nothing set on the field's row reaches either value. What the field therefore guarantees about the buffer is the one property the library does provide: the placeholder SHALL be drawn dimmer than typed text. The design's `Query` node is 13/normal `text-tertiary` because the drawn field is empty — that node holds the placeholder, not a query — so reading it as a statement about typed text was a mistake carried over from the old requirement. Forcing 13 px would take a multiplier constant no reader can check and would move the input's own padding and height; one pixel of fidelity justifies neither.

The old `260×32` form — gap 8, padding [0,10], a 15×15 glyph in `text-tertiary`, a 12/normal placeholder — is **replaced rather than kept as a variant**, because after this change the field has exactly one caller and a second geometry with no caller is dead weight. The header around it is a column: `v_flex` with gap 12 and padding [16,21], setting no `justify` and no `items` alignment of its own, with the route title at 18/700 `text-primary` as its first child and this field as its second. The design draws it that way (`Header` `g60Hz` carries `layout: vertical`, `gap: 12`), and the header's own capability states it (`openspec/changes/search-screen/specs/page-header/spec.md`, `### Requirement: The header is a column whose height its children derive`). `flex_1().min_w_0()` is gone with the row it belonged to: it existed so a long title could shrink instead of pushing the field off a shared line, and the field no longer shares a line with anything.

The trailing chip SHALL be `flex_none` at height 20, filled `chip-surface` with radius-s 6 and padding [0,6], its label at 11/normal in `text-tertiary`. Its label SHALL be derived from the running platform — `"⌘K"` on macOS and `"Ctrl+K"` elsewhere — and SHALL name a binding that is actually installed there. The design draws the mac glyph unconditionally because it was drawn on a Mac; a hint that names a key combination the platform does not have is worse than no hint. Because the chip is `flex_none`, the input column and not the hint SHALL be what shrinks when the header is narrow. The chip SHALL be drawn in every state including while the field owns focus: hiding it on focus would be a render-time branch that removes information at the moment the field is being used and would make the field's content width jump.

#### Scenario: Empty field shows the placeholder

- **WHEN** the field holds no text
- **THEN** the placeholder reads exactly `"Трек, альбом, исполнитель"`
- **AND** it is drawn dimmer than typed text, in the widget library's muted foreground rather than in a colour this design sets
- **AND** the `search` glyph is drawn at 16×16 with its own `text-secondary` colour set on the glyph itself

#### Scenario: Typing replaces the placeholder

- **WHEN** the user types any character into the field
- **THEN** the placeholder is no longer shown
- **AND** the typed text is shown in its place, drawn in the widget library's ordinary foreground rather than the muted one it uses for the placeholder

#### Scenario: Focus is visible and interactive

- **WHEN** the user clicks the field or focuses it from the keyboard
- **THEN** the field takes focus and shows a caret
- **AND** typed characters, deletion, selection and paste all edit the query

#### Scenario: The shortcut chip names a binding that fires

- **WHEN** the field renders on macOS
- **THEN** the chip reads `"⌘K"` and pressing that combination reaches the search route
- **AND** on any other platform the chip reads `"Ctrl+K"` and that combination is the one installed
- **AND** the chip never advertises a combination with no binding behind it

#### Scenario: The input column shrinks, not the hint

- **WHEN** the window is narrow enough that the field cannot hold its content at full width
- **THEN** the shortcut chip keeps its size and stays fully drawn
- **AND** the input column takes the reduction
- **AND** the glyph, the gaps and the padding are unchanged
- **AND** the field's own width is set by the header rather than by the title, so the title's length never causes this case

### Requirement: Typing schedules one debounced search, and superseded requests are cancelled

The query SHALL be owned by a ViewModel, and a search request SHALL be issued only after typing pauses, never once per keystroke. A request made obsolete by further typing SHALL be cancelled, and its result SHALL NOT be rendered.

The selected chip SHALL be part of the request, not a filter applied afterwards. Changing the chip while a query is active SHALL re-issue through the **same** debounce path the query change uses, so the two knobs cannot race: there SHALL be one scheduled search at a time describing the current pair of query and scope, and a result computed for a superseded pair SHALL NOT be rendered. Selecting a chip whose scope the wrapper cannot answer SHALL issue no request at all and SHALL set the provisional state instead.

Pressing Enter SHALL issue no additional request. The debounced search for that exact text has already run or is already scheduled, and `SearchVm::query_changed` early-returns on an identical query (`viewmodel/search_vm.rs:120`); Enter's only effect is the history commit.

#### Scenario: A burst of keystrokes issues one request

- **WHEN** the user types several characters faster than the debounce interval
- **THEN** at most one search request is issued
- **AND** it carries the query as it stood after the last keystroke, with the selected scope

#### Scenario: A superseded result never reaches the screen

- **WHEN** a request is in flight and the user types again
- **THEN** the in-flight request is cancelled
- **AND** its result cannot replace the results of the newer query, whichever order they would have completed in

#### Scenario: The query lives on a ViewModel

- **WHEN** the query changes
- **THEN** the change is applied by a named command on the ViewModel that also notifies
- **AND** the view neither assigns the query directly nor awaits the request itself

#### Scenario: Changing the chip re-issues the active query

- **WHEN** a query is active and the user selects a different wired chip
- **THEN** the search is re-issued for the same text at the new scope
- **AND** it travels the same debounce path a typed change travels
- **AND** the previous request is cancelled and its result is not rendered

#### Scenario: A scope change cannot race a query change

- **WHEN** the user changes the chip and the query within one debounce interval, in either order
- **THEN** exactly one request is issued
- **AND** it carries the query and the scope as they stood after the last of the two changes
- **AND** no result computed for the earlier pair is rendered

#### Scenario: Enter issues nothing new

- **WHEN** the field holds a query whose debounced search has run or is scheduled, and the user presses Enter
- **THEN** no additional request is issued
- **AND** the state on screen is left as the debounced search produced it

### Requirement: Pending, results, empty and failure are four distinct observable states

The search state SHALL be representable on the ViewModel and SHALL distinguish work in progress, a non-empty result set, a successful search that matched nothing, and a failed search. A failure SHALL be recorded as a state; the task SHALL NOT unwrap or panic on the error path.

A fifth observable state SHALL join them: **idle**, the route's discovery body — the chip row, the search history and `"Часто ищут"`. Idle SHALL be distinguishable from every other state and SHALL NOT be presented as an empty result or as a failure: it is the state of a route nobody has typed into yet, not the state of a search that found nothing. Idle SHALL NOT be an empty `Vec` of children the way it was before this change (`features/search/search_bar.rs:102`).

Emptying the query SHALL return to that idle body. It SHALL NOT return another route's content, because search no longer borrows one. Whitespace SHALL be treated as empty (`model/search.rs:51`), and no request SHALL be issued for an empty query.

#### Scenario: Work in progress is visible

- **WHEN** the query has changed and no result has yet been applied
- **THEN** the pending state is shown, reading `"Ищем…"`
- **AND** the pending state covers the debounce wait as well as the request, so it does not flicker between keystrokes

#### Scenario: A search that matched nothing

- **WHEN** the search succeeds and returns no tracks
- **THEN** the empty state is shown, reading `"Ничего не нашлось"` with the detail `"Попробуйте другой запрос"`
- **AND** it is not presented as a failure

#### Scenario: A search that failed

- **WHEN** the request fails for any reason, including an unreachable network
- **THEN** the failure state is shown, reading `"Не удалось выполнить поиск"` with the detail `"Проверьте подключение и попробуйте ещё раз"`
- **AND** a control labelled `"Повторить"` re-runs the same query
- **AND** the application does not panic, and the rest of the app remains usable

#### Scenario: Results reuse the designed track row

- **WHEN** results are shown
- **THEN** they are listed under a 15/700 heading reading `"Треки"`
- **AND** each result renders with the designed track row — cover 40, title 13/500, artist 12/normal and duration
- **AND** this capability defines no second track row of its own

#### Scenario: The idle body is a state of its own

- **WHEN** the route is open and no query has been entered
- **THEN** the chip row, the search history and `"Часто ищут"` are shown
- **AND** neither `"Ничего не нашлось"` nor a failure message appears
- **AND** no request has been issued

#### Scenario: Emptying the query returns to the idle body

- **WHEN** the query is emptied, by deletion or by any clear action
- **THEN** the idle body is shown again
- **AND** no request is issued for the empty query
- **AND** no other route's content is shown, because the route has a body of its own

#### Scenario: Whitespace is not a query

- **WHEN** the field contains only whitespace
- **THEN** it is treated as empty
- **AND** the idle body is shown

### Requirement: Search is available to anonymous users

Search SHALL use only the token-less search endpoint and SHALL NOT be gated on session state. The search flow SHALL NOT read the session, SHALL NOT branch on whether a user is signed in, and SHALL NOT render a sign-in prompt in place of results.

#### Scenario: A guest searches and gets real results

- **WHEN** an anonymous user types a query
- **THEN** the request is issued without a token
- **AND** matching tracks are shown exactly as they are for a signed-in user
- **AND** no sign-in prompt replaces or overlays the results

#### Scenario: A guest's results are not a dead end

- **WHEN** an anonymous user activates a result
- **THEN** the track is handed to the player
- **AND** any playback limit is explained by the player with a route into sign-in, rather than by the search surface refusing the interaction

#### Scenario: Search does not consult the session

- **WHEN** the search flow runs in any session state
- **THEN** it performs no account check before issuing the request
- **AND** the request is never refused for lack of an account

### Requirement: The query is controllable from the keyboard

Escape SHALL clear the query and return the route to its idle body, and SHALL do so only while the search field owns focus. The field SHALL be reachable without a mouse.

A single application-level shortcut SHALL open the Search route from anywhere and focus its field: `cmd-k` on macOS and `ctrl-k` elsewhere, the binding the field's own chip advertises. It SHALL work whether or not a text input currently owns focus. The previous per-route dispatch — an action that hunted for the showing route's field across three routes (`main.rs:33-39`, `:189-201`, `views/home.rs:110-112`, `views/collection.rs:201-203`, `views/settings.rs:105-107`) — is **gone**, together with its `cmd-f` and `ctrl-f` bindings; it had no meaning once one field lives on one route, and no alias is kept, because a second undocumented binding is a thing that silently rots while the chip advertises the other one.

Focus on arrival SHALL be applied on the navigate path, which is an event handler, and SHALL NOT be requested during render: `render` may not mutate or request a redraw (`openspec/specs/app-state/spec.md:129-132`), so a focus request issued from the route outlet would be discarded. Every entry point SHALL get it — the rail item, the shortcut, and any other caller that navigates to the route.

#### Scenario: Escape clears an active query

- **WHEN** the search field has focus and holds a query
- **AND** the user presses Escape
- **THEN** the field is emptied
- **AND** the route shows its idle body
- **AND** the user stays on the Search route
- **AND** the emptied query travels the same path as a query emptied by deletion

#### Scenario: Escape belonging to another surface does not clear the query

- **WHEN** the account popover is open and the user presses Escape to dismiss it
- **THEN** the popover closes
- **AND** the query and the results are left untouched, because search does not own focus
- **AND** this holds even though dismissing the popover does not return focus to the avatar

#### Scenario: The field is reachable without a mouse

- **WHEN** a user navigating by keyboard alone wants to search
- **THEN** the field can be given focus without pointing at it
- **AND** typing then edits the query

#### Scenario: The shortcut opens the route from anywhere

- **WHEN** the user presses the advertised combination on any route
- **THEN** the application navigates to the Search route
- **AND** the field owns focus, so the next keystroke edits the query
- **AND** this holds whether the previously focused element was a text input or not

#### Scenario: Focus on arrival is not requested during render

- **WHEN** the Search route is reached from the rail, from the shortcut, or from any other navigation
- **THEN** the focus request is made on the navigate path
- **AND** no focus request or redraw request is issued from the route's render
- **AND** arriving at the route never leaves the field unfocused because a draw-phase request was discarded

### Requirement: Search is a route with its own rail destination, and the app contains exactly one search field

Search SHALL be a destination the user navigates to rather than a parameter of every route. `Route` (`packages/desktop/src/model/route.rs:6-13`) SHALL carry a `Search` variant, `IN_NAVBAR` (`:17`) SHALL place it second — between Home and Collection — its rail id SHALL be `"search"` and its glyph `search` (`main.rs:238-244`, `:247-253`), and its header title SHALL read `"Поиск"`. The view SHALL be owned by `AppLayout` and constructed once beside `home`, `collection` and `settings` (`main.rs:88-118`), so navigating away does not drop it.

The application SHALL contain exactly one search field, one `SearchVm`, one debounce timer and one search client. No other route's header SHALL carry a search field, and no route view SHALL construct a search surface of its own. Before this change three routes each built their own (`views/home.rs:103`, `views/collection.rs:171`, `views/settings.rs:99`), so the same query typed on two routes produced two requests and two independent answers; that SHALL NOT be possible.

#### Scenario: Search is reachable from the rail

- **WHEN** the navigation rail is rendered
- **THEN** it offers four destinations in the order Home, Search, Collection, Settings
- **AND** the Search item carries the id `"search"` and the `search` glyph
- **AND** activating it shows the Search route with the header title `"Поиск"`

#### Scenario: No other route's header carries a field

- **WHEN** Home, Collection or Settings is rendered
- **THEN** its header holds its page title and no search field
- **AND** the route's body is its own content in every state of the search, because search has no claim on it
- **AND** no `SearchVm`, `InputState` or search client is constructed by that route

#### Scenario: The query, the results and the chip survive navigation

- **WHEN** the user searches on the Search route, navigates to another route, and returns
- **THEN** the field still holds the query, the results are still shown, and the selected chip is unchanged
- **AND** no request is issued by the return itself

#### Scenario: One field means one answer

- **WHEN** the same text is entered and the route is left and re-entered
- **THEN** exactly one search state exists in the application to describe it
- **AND** there is no second query, second debounce timer or second client that could disagree with it

### Requirement: The type chips declare exactly what the wrapper can answer

The chip row SHALL be an `h_flex` with gap 8 carrying six chips in the order `"Всё"`, `"Треки"`, `"Исполнители"`, `"Альбомы"`, `"Плейлисты"`, `"Подкасты"`. A chip SHALL be height 28, radius 14, padding [0,14]; the active chip SHALL be filled `accent` with its label at 12/600 coloured `theme::Tokens::light().text_primary`, and an idle chip SHALL be filled `bg-sunken` with its label at 12/normal `text-secondary`.

`"Всё"`, `"Треки"`, `"Альбомы"` and `"Плейлисты"` SHALL issue real requests. `"Исполнители"` and `"Подкасты"` SHALL be selectable, SHALL issue no request, and SHALL render an explicitly provisional body naming the chip: a title stating what search can currently answer and a detail that interpolates the chip's own label, for example `"Фильтр «Исполнители» ещё не готов"`. No chip SHALL be disabled, hidden or silently inert.

The honesty rule SHALL continue to be enforced at the type level rather than by a branch. The
wrapper's scope enum SHALL carry only the wired values, and `YMApi::search` SHALL take it, so an
unwired chip is **not expressible** at the API boundary; a request for a scope the wrapper cannot
project SHALL be a compile error rather than a runtime surprise. A chip SHALL become wired only in
the same change that teaches the wrapper to answer it, so the enum and the chip row are never
momentarily out of agreement.

`"Альбомы"` and `"Плейлисты"` become answerable by this change, and the recorded reason they
previously could not be is now the recorded reason the request is built differently. The vendored
crate's `SearchType` (`yandex-music-0.7.0/src/model/search/mod.rs:39-56`) is exactly
`Artists | Albums | Tracks | Podcasts | All` and has **no `Playlists` variant**, and reading its
album or playlist branches means deserialising `BestResult`, whose hand-written `Deserialize`
hard-errors on an unrecognised `type`, and `Playlist`, which has ten non-`Option` fields — either can
fail the *whole* response and turn a working track search into a failed one. The wrapper SHALL
therefore issue and decode the search request itself, with its own tolerant wire types, in the same
way it already issues and decodes the landing feed and an entity's detail. It SHALL NOT ask the
vendored client for a section it cannot safely decode.

An item the wrapper cannot read SHALL be skipped rather than failing the response.

#### Scenario: The four wired chips issue real requests

- **WHEN** the user selects `"Всё"`, `"Треки"`, `"Альбомы"` or `"Плейлисты"` with a query active
- **THEN** a request is issued carrying that scope
- **AND** the ordinary pending, results, empty and failure states describe the outcome

#### Scenario: An unwired chip is selectable and honest

- **WHEN** the user selects `"Исполнители"` or `"Подкасты"`
- **THEN** the chip becomes the active chip and is drawn as such
- **AND** no request is issued
- **AND** the body says what search can answer, with a detail naming that chip
- **AND** it is not presented as an empty result or as a failure

#### Scenario: No chip is disabled or hidden

- **WHEN** the chip row is rendered in any state
- **THEN** all six chips are present in the designed order
- **AND** none is greyed out, non-interactive, or omitted because it is not wired

#### Scenario: An unwired scope cannot reach the network

- **WHEN** the code that issues a request is inspected
- **THEN** the value it passes can only be one of the wired scopes
- **AND** there is no code path in which an unwired chip reaches `YMApi::search`

#### Scenario: One unreadable item does not fail the search

- **WHEN** a response carries an item whose shape the wrapper cannot read
- **THEN** that item is skipped
- **AND** the rest of the results are returned
- **AND** the search does not enter its failure state

### Requirement: The query is percent-encoded before it reaches the URL

The wrapper SHALL percent-encode the query text before it becomes part of a request URL. `SearchOptions::path` interpolates the raw text into `search/?text={}&page={}&type={}&nocorrect={}` with no escaping (`yandex-music-0.7.0/src/api/search/get_search.rs:46-50`), so `&` and `#` in a query terminate the parameter today — a live defect, not a hypothetical one, and one this change makes worse because the chip scope now appends `&type=` after the interpolated text, allowing an unescaped `&` to inject a parameter the caller did not choose. Encoding SHALL cover the query-component set — `&`, `#`, `=`, `+`, `%`, space and everything non-ASCII. It SHALL happen in the wrapper, which is the only layer that knows a URL is involved; `SearchVm` SHALL keep dealing in the string a human typed.

#### Scenario: An ampersand stays inside the text parameter

- **WHEN** a search is issued for a query containing `&`
- **THEN** the built request carries the `&` encoded inside the `text` parameter
- **AND** the `type`, `page` and `nocorrect` parameters are exactly the ones the caller chose
- **AND** the text the service receives is the whole query, not the part before the `&`

#### Scenario: A hash does not truncate the request

- **WHEN** a search is issued for a query containing `#`
- **THEN** the built request carries the `#` encoded inside the `text` parameter
- **AND** no part of the query is lost to a URL fragment

#### Scenario: The encoding is proved offline

- **WHEN** the encoding is tested
- **THEN** the assertion is made against the request the wrapper builds
- **AND** it needs no live service and no network, so it runs in the ordinary test suite

### Requirement: History records a committed query or an activated track, and nothing else

A history entry SHALL be written only when the user *commits*. There SHALL be exactly two triggers, because exactly two are reachable:

1. **Enter in the field** — `InputEvent::PressEnter` — records the trimmed query as a query entry. Enter SHALL be a commit, not a submit: it SHALL issue no additional request, because the debounced search for that exact text has already run or is already scheduled and `SearchVm::query_changed` early-returns on an identical query (`viewmodel/search_vm.rs:120`).
2. **Activating a result row** — records the track *and* the query that produced it, because an activation is the strongest available evidence that the query was the one the user meant.

A debounced search SHALL NOT write history. The debounce (`search_vm.rs:18`) issues requests with no user gesture, so recording what was searched would record prefixes: typing `кино` would leave `к`, `ки`, `кин`, `кино`, and de-duplication cannot repair that because the prefixes are genuinely different strings.

De-duplication SHALL be move-to-top, keyed by trimmed case-insensitive text for a query and by track id for a track, so re-running an old search reorders the list rather than growing it. The list SHALL be capped at 20 entries with the oldest dropped, a bound chosen so the section stays a design-length list rather than a service-length one.

#### Scenario: Prefixes are impossible

- **WHEN** the user types `кино` and the debounced search runs
- **THEN** the history contains no entry for `к`, `ки` or `кин`
- **AND** it contains no entry for `кино` either, because typing is not a commit

#### Scenario: Enter commits the query without issuing a request

- **WHEN** the field holds `кино` and the user presses Enter
- **THEN** a query entry for `кино` is recorded at the top of the history
- **AND** no additional search request is issued
- **AND** the results already on screen are undisturbed

#### Scenario: Activating a result records both the track and its query

- **WHEN** the user activates a result row for a query
- **THEN** a track entry for that track is recorded
- **AND** a query entry for the query that produced it is recorded
- **AND** the track is handed to the player exactly as it is today

#### Scenario: Re-committing moves an entry rather than duplicating it

- **WHEN** a query already in the history is committed again, in any letter case and with any surrounding whitespace
- **THEN** the existing entry moves to the top
- **AND** the list is no longer than it was

#### Scenario: The cap drops the oldest entry

- **WHEN** a commit would make the history longer than 20 entries
- **THEN** the new entry is at the top and the oldest entry is gone
- **AND** the list holds exactly 20 entries

### Requirement: History rows are the designed track row with a remove control

The history section SHALL be a `v_flex` with gap 10 whose head is an `h_flex` with `justify space_between` and `items center` carrying the title `"История поиска"` at the app's `TEXT_SECTION_TITLE` 15/700 and a clear control labelled `"Очистить"`, and whose list is a `v_flex` with gap 2 of full-width rows.

A row SHALL be `ui::TrackRow` (`packages/ui/src/track_row.rs`) with its trailing control chosen as a remove control drawing the `x` glyph instead of the like control the row hard-codes today (`track_row.rs:296-316`). The choice SHALL be a named trailing control rather than a free-form element slot, so a caller cannot put content taller than `TRACK_ROW_HEIGHT` (`track_row.rs:35`) into a row whose declared height the render-performance rules depend on (`openspec/changes/render-performance/specs/render-performance/spec.md:159-161`). The glyph SHALL set its own colour, because `svg()` rasterises to an alpha mask and paints nothing otherwise (`packages/ui/src/navbar.rs:76-82`).

The second line SHALL carry the entry **kind**, not an artist: `"Запрос"` for a query entry and `"Трек"` for a track entry. A query row's title SHALL be the query text and it SHALL carry **no** duration — `TrackRow::duration` already takes an `Option`, so the column is simply empty; the design draws a duration beside a `"Запрос"` row and that is mock-up filler, which rendering would mean inventing a duration for a string. A track row's title SHALL name the track and its artist and SHALL carry the stored duration.

Activating a query row SHALL write the text into the field and let the ordinary change path run the search, so there is one code path for "the query became X" whatever caused it. Activating a track row SHALL hand the stored summary to `PlayerVm::play_track` with **no network round trip**, which is why a track entry persists id, title, artist, cover and duration rather than an id alone. This capability SHALL define no second track row of its own.

#### Scenario: A query row

- **WHEN** the history holds a committed query
- **THEN** its row shows the query text as the title and `"Запрос"` as the second line
- **AND** the duration column is empty
- **AND** the trailing control is the remove control, not a like control

#### Scenario: A track row

- **WHEN** the history holds an activated track
- **THEN** its row shows the track and its artist as the title and `"Трек"` as the second line
- **AND** it shows the stored duration
- **AND** the trailing control is the remove control

#### Scenario: Activating a query row re-runs it through the ordinary path

- **WHEN** the user activates a query row
- **THEN** the field holds that text
- **AND** the search runs through the same debounced change path a typed query uses
- **AND** no second, separate search command exists for history

#### Scenario: Activating a track row plays it offline

- **WHEN** the user activates a track row
- **THEN** the stored summary is handed to the player
- **AND** no request is issued to fetch the track before playing it

#### Scenario: A row's remove control does not activate the row

- **WHEN** the user activates the remove control on a history row
- **THEN** that entry is removed
- **AND** the row's own activation does not fire, so nothing is searched and nothing is played

### Requirement: History persists in its own file beside the preferences and a bad file costs only the history

The history SHALL be persisted as its own JSON file in the same application directory as `preferences.json` (`packages/desktop/src/model/preferences.rs:26`, `:34`). This is a deliberate exception to the one-file rationale recorded at `preferences.rs:21-25`, and that comment SHALL be amended to say why rather than left standing as an unqualified rule with a counter-example next door: the history grows where preferences are four scalars, its corruption must cost only the history where a truncated write in one shared file would take the theme and the playback preferences with it, and the two files share no field so the "two files that disagree" failure the comment warns about cannot arise between them.

The store SHALL follow `PreferencesStore` (`preferences.rs:78-158`): one blocking load at construction, `load()` yielding an **empty history** on any failure — missing file, unreadable file, malformed JSON — and `save()` best-effort in the background, each save writing the whole file so that a newer save superseding an older one is correct (`viewmodel/preferences_vm.rs:110-120`). Persistence SHALL tolerate a store that cannot read or write anything, on the same rule the settings capability already states (`openspec/specs/settings/spec.md:242`).

The file SHALL hold only queries and track metadata and SHALL NEVER hold a credential. `"Очистить"` and per-row removal SHALL both reach the file, not only the in-memory list, so a cleared history stays cleared across a restart.

#### Scenario: The history survives a restart

- **WHEN** the user commits a query and the application is restarted
- **THEN** the history section shows that entry
- **AND** its order and its kind are as they were

#### Scenario: A missing file is an empty history, not an error

- **WHEN** the application starts and no history file exists
- **THEN** the history is empty
- **AND** no error is surfaced to the user
- **AND** the first commit creates the file

#### Scenario: A corrupt history file leaves the rest of the user's state intact

- **WHEN** the history file exists but cannot be parsed
- **THEN** the history is empty and the route renders normally
- **AND** the selected theme and the three playback preferences are still the ones the user chose
- **AND** the application does not panic

#### Scenario: Clearing and removing reach the file

- **WHEN** the user activates `"Очистить"`, or removes a single row through its remove control
- **THEN** the in-memory list is updated and the file is rewritten to match
- **AND** restarting the application does not bring the removed entries back

#### Scenario: The file holds no credential

- **WHEN** the history file is inspected after any amount of use
- **THEN** it holds query text and track metadata only
- **AND** it holds no token, password or other credential

### Requirement: An empty history renders no section at all

When the history holds no entries the whole `"История поиска"` section — its title, its `"Очистить"` control and its list — SHALL be absent from the body. It SHALL NOT be rendered as an empty state, a placeholder row or a title with nothing under it, because there is no action the user could take inside it and a clear control over an empty list is a dead affordance.

#### Scenario: An empty history is absent

- **WHEN** the Search route's idle body renders with no history entries
- **THEN** no `"История поиска"` title, no `"Очистить"` control and no row is drawn
- **AND** the chip row is followed directly by `"Часто ищут"`

#### Scenario: The first commit brings the section into existence

- **WHEN** the user commits a query with an empty history
- **THEN** the section appears with that one row
- **AND** clearing it with `"Очистить"` removes the section again rather than leaving an empty one

### Requirement: `"Часто ищут"` is designed placeholder content in this change

The `"Часто ищут"` section SHALL render the six designed cards, visibly marked as provisional, and SHALL issue no request. The cards SHALL be `Скриптонит`/`Исполнитель`, `Хиты 2020-х`/`Плейлист`, `Земфира`/`Исполнитель`, `Инди-волна`/`Плейлист`, `Aigel`/`Исполнитель`, `Новинки недели`/`Плейлист`, laid out as an `h_flex` with gap 19 and `justify space_between` of six `ui::ShelfCard`s at width 140 — Home's value, kept because `ShelfCard`'s text column is laid out at an absolute width on purpose to avoid a taffy aspect-ratio collapse that `w_full()` triggers (`packages/ui/src/shelf_card.rs:200-245`). Each card SHALL carry the existing provisional treatment, which dims the cover and shows `ui::PROVISIONAL_NOTE` `"Пример данных"`, exactly as `"Недавно прослушанное"` does (`openspec/specs/home-feed/spec.md:134-136`). The cards SHALL NOT be activatable, because there is nothing to activate.

The reason is that no source exists: the vendored crate's search API is `get_search` and `get_search_suggestion` and nothing else (`yandex-music-0.7.0/src/api/search/mod.rs:1-2`) — there is no trending, popular-queries or top-searches endpoint anywhere in it.

The `"Все"` affordance the design draws in this section's head SHALL NOT be rendered. Home's `"Все"` is specified as always present (`openspec/specs/home-feed/spec.md:100-102`) and heads a shelf with a real source behind it; this section has no source in any session state, so a second inert affordance above six provisional cards would add a dead end and no information.

#### Scenario: Six named provisional cards

- **WHEN** the Search route's idle body renders
- **THEN** the section titled `"Часто ищут"` shows exactly the six designed cards in the designed order
- **AND** each is drawn with the existing provisional treatment and reads `"Пример данных"`
- **AND** no request was issued to produce them

#### Scenario: The cards are not activatable

- **WHEN** the user clicks a `"Часто ищут"` card
- **THEN** nothing is searched and nothing is played
- **AND** the card shows no affordance that promises otherwise

#### Scenario: The section head carries no `"Все"`

- **WHEN** the `"Часто ищут"` head renders
- **THEN** it carries the section title and nothing else
- **AND** Home's own `"Все"` links are unaffected, because they head shelves that have a source

### Requirement: The route's body is one scrolling column and the results list is neither paged nor windowed

The Search route SHALL render every state — idle, pending, results, empty, failure and the provisional-chip body — inside the scrolling-column form of the page body, `PageContent::new(id, handle)` (`packages/ui/src/page.rs:148`), at the body spacing the page already defines: gap 19 and padding [0,21,21,21].

The results list SHALL remain **un-paged and un-windowed**. The response is a single un-paged page — measured at roughly 20 tracks against the live service — so its cost is already bounded; at ~20 rows the list builds on the order of 180 layout nodes, fewer than the Home route builds from its own design-fixed content. If the search response ever gains paging, or its page grows past the bound the `render-performance` capability sets, the results list SHALL be windowed on the same rule as any other service-length list; the condition is the page size, not the presence of a service call.

The route SHALL introduce **no scroll container of its own** inside that scrolling body. A self-scrolling list inside a scrolling ancestor is the bubble-phase double-scroll the `render-performance` capability forbids (`openspec/changes/render-performance/specs/render-performance/spec.md:57-68`), and bounding 180 nodes is not worth introducing it. Activating a result from any scroll position SHALL hand the player the track that row represents.

The chip row SHALL scroll with the body rather than being pinned above it. GPUI has no sticky positioning and no backdrop filter, so pinning it would mean an absolutely positioned element with an opaque fill drawn over scrolling content — the exact substitute the `page-header` capability was created to delete (`openspec/specs/page-header/spec.md:24-38`).

#### Scenario: The results list is bounded by the response, not by a window

- **WHEN** a query returns a full page of results
- **THEN** every result is built directly, with no windowing machinery
- **AND** the row count is bounded because the response is a single un-paged page
- **AND** the measured page size is recorded so the decision can be revisited if it changes

#### Scenario: The route introduces no nested scroll container

- **WHEN** any state of the Search route renders
- **THEN** its chips, sections, rows and cards are ordinary children of the route's one scrolling body
- **AND** none of them scrolls itself
- **AND** one scroll gesture over the body moves it by one gesture's worth

#### Scenario: The chip row scrolls with the content

- **WHEN** the user scrolls the Search route
- **THEN** the chip row moves with the body
- **AND** no absolutely positioned overlay is drawn over the scrolling content to keep it visible

#### Scenario: A larger page would change the decision

- **WHEN** the search response is observed to paginate, or to return a page beyond the per-frame element budget
- **THEN** the results list is windowed on the same rule as any other service-length list
- **AND** the change is justified by the new measurement rather than by the presence of a service call

#### Scenario: The non-result states are built directly too

- **WHEN** the search state is idle, pending, empty or failed
- **THEN** that rendering is built directly
- **AND** the results heading, the chip row, the history list and the card row are likewise built directly, because each is a design-length list

#### Scenario: Activating a row from any scroll position starts that row's track

- **WHEN** the user scrolls the results and activates a row part-way down the list
- **THEN** the track handed to the player is the one that row displays
- **AND** it is not the track at the same offset within any subrange

### Requirement: Album and playlist results render as cards and open what they are

Results for `"Альбомы"` and `"Плейлисты"` SHALL render as `ui::ShelfCard`s — whose anatomy, states
and intents are the `entity-card` capability's and SHALL NOT be restated here — laid out as rows of
cards inside the route's one scrolling body, introducing no scroll container of its own.

Each result SHALL carry the identity of the entity it stands for, and activating a card SHALL
navigate to that entity's route carrying that identity. The rail SHALL gain no destination, and the
back control SHALL return to Search with the query and the active chip intact.

Each card's element id SHALL be derived from the entity's identity with a Search-specific prefix.

These results SHALL NOT carry the provisional treatment: they are the user's real search results,
not designed placeholder content.

#### Scenario: Opening an album from search

- **WHEN** a card in the `"Альбомы"` results is activated
- **THEN** the route becomes that album's route carrying its identity
- **AND** the album's screen renders in the content card

#### Scenario: Back returns to the same search

- **WHEN** an entity opened from a search result is closed with the back control
- **THEN** the route returns to Search
- **AND** the query and the active chip are the ones that produced the result
- **AND** while the entity was showing, the `Поиск` rail pill carried the showing rendering

#### Scenario: Real results are not marked provisional

- **WHEN** album or playlist results render
- **THEN** no card is dimmed and no `"Пример данных"` note is shown for them
- **AND** the `"Часто ищут"` section keeps its own provisional treatment, unchanged

#### Scenario: An empty album search

- **WHEN** a query returns no albums
- **THEN** the empty state renders, distinct from the pending state and from a failure
- **AND** it does not read as a not-implemented chip
