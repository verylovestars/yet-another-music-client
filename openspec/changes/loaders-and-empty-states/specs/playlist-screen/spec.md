## ADDED Requirements

### Requirement: The screen's loading and failure states render the designed forms

While the entity's detail is in flight the screen SHALL render the shared skeleton track list where
the tracks will land, in place of a notice line. When the fetch fails the screen SHALL render the
shared empty state with the `cloud-off` icon, the title `"Не удалось загрузить"` and a primary
action labelled `"Повторить"` that re-runs the same fetch. A loaded entity with no tracks SHALL
render the shared empty state with the `list-music` icon and the title `"Здесь пока нет треков"`,
and SHALL offer no action, because nothing failed.

In every one of those states the hero and the back control SHALL remain rendered and usable, which
is the behaviour this screen already has; only the body's form changes.

#### Scenario: The detail is in flight

- **WHEN** the screen is opened and the detail has not arrived
- **THEN** the body is the skeleton track list
- **AND** the back control still returns to the route the screen was opened from

#### Scenario: The fetch failed

- **WHEN** the detail fetch fails
- **THEN** the body is the empty state with the `cloud-off` icon and the title `"Не удалось загрузить"`
- **AND** its primary action, labelled `"Повторить"`, re-runs the fetch
- **AND** the screen stays laid out and the back control stays usable

#### Scenario: The entity is loaded and holds no tracks

- **WHEN** the detail arrives with no tracks
- **THEN** the body is the empty state with the `list-music` icon and the title `"Здесь пока нет треков"`
- **AND** no retry is offered, because nothing failed
