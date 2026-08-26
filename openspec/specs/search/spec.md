# search Specification

## Purpose
TBD - created by archiving change page-header-and-search. Update Purpose after archive.
## Requirements
### Requirement: The search field is a real input matching the drawn chrome

The search field SHALL be `260×32` with radius-m 8, filled `bg-sunken`, laid out as a horizontal row with gap 8 and padding [0,10], carrying the `search` icon at 15×15 in `text-tertiary` followed by the text input. It SHALL accept keyboard text entry, show a caret while focused, and show the placeholder 12/normal in `text-tertiary` reading `"Трек, альбом, исполнитель"` only while it is empty.

#### Scenario: Empty field shows the placeholder

- **WHEN** the field holds no text
- **THEN** the placeholder reads exactly `"Трек, альбом, исполнитель"` at 12/normal in `text-tertiary`
- **AND** the `search` glyph is drawn at 15×15 with its own `text-tertiary` colour set on the glyph itself

#### Scenario: Typing replaces the placeholder

- **WHEN** the user types any character into the field
- **THEN** the placeholder is no longer shown
- **AND** the typed text is shown in its place

#### Scenario: Focus is visible and interactive

- **WHEN** the user clicks the field or focuses it from the keyboard
- **THEN** the field takes focus and shows a caret
- **AND** typed characters, deletion, selection and paste all edit the query

### Requirement: Typing schedules one debounced search, and superseded requests are cancelled

The query SHALL be owned by a ViewModel, and a search request SHALL be issued only after typing pauses, never once per keystroke. A request made obsolete by further typing SHALL be cancelled, and its result SHALL NOT be rendered.

#### Scenario: A burst of keystrokes issues one request

- **WHEN** the user types several characters faster than the debounce interval
- **THEN** at most one search request is issued
- **AND** it carries the query as it stood after the last keystroke

#### Scenario: A superseded result never reaches the screen

- **WHEN** a request is in flight and the user types again
- **THEN** the in-flight request is cancelled
- **AND** its result cannot replace the results of the newer query, whichever order they would have completed in

#### Scenario: The query lives on a ViewModel

- **WHEN** the query changes
- **THEN** the change is applied by a named command on the ViewModel that also notifies
- **AND** the view neither assigns the query directly nor awaits the request itself

### Requirement: Pending, results, empty and failure are four distinct observable states

The search state SHALL be representable on the ViewModel and SHALL distinguish work in progress, a non-empty result set, a successful search that matched nothing, and a failed search. A failure SHALL be recorded as a state; the task SHALL NOT unwrap or panic on the error path.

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

### Requirement: Results replace the page body while a query is active and the body is restored when it is cleared

While the query is non-empty, the route's scroll area SHALL render the search state in place of the route's own children. When the query becomes empty, the route's own body SHALL be restored. The header, the field and the caret SHALL remain in place throughout.

#### Scenario: Body is replaced, not pushed down

- **WHEN** a query is active
- **THEN** the scroll area shows the search state and none of the route's own content
- **AND** the header keeps its position, and the field keeps its text and its focus

#### Scenario: Clearing restores the original body

- **WHEN** the query is emptied, by deletion or by any clear action
- **THEN** the route's own body is shown again, unchanged
- **AND** no request is issued for the empty query

#### Scenario: Whitespace is not a query

- **WHEN** the field contains only whitespace
- **THEN** it is treated as empty
- **AND** the route's own body is shown

#### Scenario: Results reuse the designed track row

- **WHEN** results are shown
- **THEN** they are listed under a 15/700 heading reading `"Треки"`
- **AND** each result renders with the designed track row — cover 40, title 13/500, artist 12/normal and duration
- **AND** this capability defines no second track row of its own

#### Scenario: Leaving the route discards the search

- **WHEN** the user navigates to another route
- **THEN** the query and its results are discarded with that route
- **AND** the destination route shows its own body and an empty field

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

Escape SHALL clear the query and restore the route's body, and SHALL do so only while the search field owns focus. The field SHALL be reachable without a mouse.

#### Scenario: Escape clears an active query

- **WHEN** the search field has focus and holds a query
- **AND** the user presses Escape
- **THEN** the field is emptied
- **AND** the route's own body is restored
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

