## MODIFIED Requirements

### Requirement: Pending, results, empty and failure are four distinct observable states

The search state SHALL be representable on the ViewModel and SHALL distinguish work in progress, a non-empty result set, a successful search that matched nothing, and a failed search. A failure SHALL be recorded as a state; the task SHALL NOT unwrap or panic on the error path.

A fifth observable state SHALL join them: **idle**, the route's discovery body — the chip row, the search history and `"Часто ищут"`. Idle SHALL be distinguishable from every other state and SHALL NOT be presented as an empty result or as a failure: it is the state of a route nobody has typed into yet, not the state of a search that found nothing.

Emptying the query SHALL return to that idle body. Whitespace SHALL be treated as empty, and no request SHALL be issued for an empty query.

What changes here is the **rendering** of three of those states, not their number, their meaning or the state machine behind them:

- **Pending** SHALL render the shared skeleton track list in place of the status line `"Ищем…"`. The pending rendering SHALL occupy the place the results will land in, so the arrival of results does not move the page. The string `"Ищем…"` SHALL be removed rather than drawn beside the skeleton: the skeleton says the same thing in the shape of the answer.
- **Empty** SHALL render the shared empty state with the `search-x` icon, the title `"Ничего не нашлось"`, the detail `"Попробуйте другой запрос"`, and one secondary action that clears the query and returns the route to its idle body.
- **Failure** SHALL render the shared empty state with the `cloud-off` icon, the title `"Не удалось выполнить поиск"`, the detail `"Проверьте подключение и попробуйте ещё раз"`, and a primary action labelled `"Повторить"` that re-runs the same query.

The empty rendering and the failure rendering SHALL differ in icon and in action, not only in wording.

#### Scenario: Work in progress is visible

- **WHEN** the query has changed and no result has yet been applied
- **THEN** the skeleton track list is rendered under the chip row
- **AND** it covers the debounce wait as well as the request, so it does not flicker between keystrokes
- **AND** no status line is drawn beside it

#### Scenario: A search that matched nothing

- **WHEN** the search succeeds and returns no tracks
- **THEN** the empty state is shown with the `search-x` icon, reading `"Ничего не нашлось"` with the detail `"Попробуйте другой запрос"`
- **AND** its one action clears the query
- **AND** it is not presented as a failure

#### Scenario: A search that failed

- **WHEN** the request fails for any reason, including an unreachable network
- **THEN** the empty state is shown with the `cloud-off` icon, reading `"Не удалось выполнить поиск"` with the detail `"Проверьте подключение и попробуйте ещё раз"`
- **AND** its primary action, labelled `"Повторить"`, re-runs the same query
- **AND** the application does not panic, and the rest of the app remains usable

#### Scenario: Results reuse the designed track row

- **WHEN** results are shown
- **THEN** they are listed under a 15/700 heading reading `"Треки"`
- **AND** each result renders with the designed track row — cover 40, title 13/500, artist 12/normal and duration
- **AND** this capability defines no second track row of its own

#### Scenario: The idle body is a state of its own

- **WHEN** the route is open and no query has been entered
- **THEN** the chip row, the search history and `"Часто ищут"` are shown
- **AND** neither the empty state nor the failure state appears
- **AND** no request has been issued

#### Scenario: Emptying the query returns to the idle body

- **WHEN** the query is emptied, by deletion, by the empty state's clear action, or by any other clear
- **THEN** the idle body is shown again
- **AND** no request is issued for the empty query

#### Scenario: Whitespace is not a query

- **WHEN** the field contains only whitespace
- **THEN** it is treated as empty
- **AND** the idle body is shown

## ADDED Requirements

### Requirement: A page in flight below existing results is a footer, not a screen

While a further page of results is in flight, the windowed list's footer SHALL render the shared
spinner line — the rotating `accent` arc beside the label `"Загружаем ещё"` — and the rows already
fetched SHALL stay on screen untouched. The footer SHALL keep the height the list declares for it,
because a windowed list is told each item's height in advance.

A page that fails SHALL remain a footer as well: the label `"Не удалось загрузить ещё"` beside a
retry that asks for the same page again. It SHALL NOT be promoted to the full-screen empty state,
which would discard results the user already has.

#### Scenario: A page is in flight

- **WHEN** a further page has been requested and has not arrived
- **THEN** the list's last item is the spinner line reading `"Загружаем ещё"`
- **AND** every row already fetched is still rendered above it
- **AND** the item's height is the one the list declared

#### Scenario: A page failed

- **WHEN** a further page fails
- **THEN** the footer reads `"Не удалось загрузить ещё"` beside a retry for the same page
- **AND** the whole-screen failure rendering is not shown
