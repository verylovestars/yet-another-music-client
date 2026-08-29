## ADDED Requirements

### Requirement: A section fetching its content says so with the designed spinner

While a section's own fetch is in flight, its head SHALL render the design's spinner — the
rotating `accent` arc — beside the hint it already carries (`"Собираем подборку…"` for the
shelf, `"Смотрим историю прослушиваний…"` for recently played), and the section's content
SHALL keep rendering behind it.

Home SHALL NOT replace a section's content with a skeleton while it waits. This is not a new
rule but the existing one applied to a new component: Home has designed cards for every
section and renders a complete screen on first paint in every session state, so an outline
where content exists would be a regression, not a loading state. The wave hero SHALL keep its
plain in-flight line, because the spinner's `accent` does not read on the hero's own gradient.

A failure SHALL remain what it is today — the section's notice beside its retry, with the
designed placeholder cards still rendered — and SHALL NOT adopt the spinner or the empty
state.

#### Scenario: A shelf is fetching

- **WHEN** a shelf's fetch is in flight
- **THEN** the section head renders the spinner beside `"Собираем подборку…"`
- **AND** the cards that were already on screen are still rendered
- **AND** no skeleton replaces them

#### Scenario: A shelf fetch fails

- **WHEN** a shelf's fetch fails
- **THEN** the designed placeholder cards are still rendered, marked provisional, behind the existing notice and retry
- **AND** the spinner is not rendered, because nothing is in flight
- **AND** the empty state is not rendered in their place

#### Scenario: The wave hero is starting the wave

- **WHEN** the hero's own request is in flight
- **THEN** it renders its existing line and no spinner
