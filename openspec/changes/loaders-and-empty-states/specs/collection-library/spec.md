## MODIFIED Requirements

### Requirement: Loading, empty and failure are distinct and recoverable states

The Tracks tab SHALL represent in-flight work, a genuinely empty collection, and a failed fetch as three distinct states, each with its own rendering. A failed fetch SHALL leave the rest of the screen usable and SHALL offer a retry that re-runs the load. An empty collection SHALL NOT render like a failure, and a failure SHALL NOT render like an empty collection.

The three renderings SHALL be the shared components rather than status lines written at this view:

- **Loading** SHALL render the shared skeleton track list where the rows will land. The status line `"Загружаем треки"` SHALL be removed rather than drawn beside it.
- **Empty** SHALL render the shared empty state with the `heart` icon, the title `"В коллекции пока нет треков"` and the detail `"Отмечайте треки сердечком, чтобы они появились здесь"`, with **no** action, because there is nothing to retry.
- **Failure** SHALL render the shared empty state with the `cloud-off` icon, the title `"Не удалось загрузить коллекцию"` and a primary action labelled `"Повторить"`.

#### Scenario: In-flight work is visible

- **WHEN** the liked tracks are being fetched
- **THEN** the skeleton track list is rendered in the body
- **AND** the toolbar's tab row still renders and every tab is still selectable
- **AND** no count and no Play-All pill are rendered

#### Scenario: A genuinely empty collection

- **WHEN** the fetch succeeds and the account has liked no tracks
- **THEN** the empty state renders with the `heart` icon, reading `"В коллекции пока нет треков"` with the detail `"Отмечайте треки сердечком, чтобы они появились здесь"`
- **AND** nothing on screen suggests that a request failed
- **AND** no retry action is offered, because there is nothing to retry

#### Scenario: A failed fetch stays usable and offers retry

- **WHEN** the fetch fails for any reason
- **THEN** the empty state renders with the `cloud-off` icon, reading `"Не удалось загрузить коллекцию"`, with a primary action labelled `"Повторить"`
- **AND** the tab row, the other tabs and the rest of the app remain usable
- **AND** the failure is recorded as a state on the ViewModel rather than raised as a panic
- **AND** the wording does not claim the collection is empty

#### Scenario: Retry re-runs the load

- **WHEN** the user activates `"Повторить"`
- **THEN** the load command runs again from the account read
- **AND** the view returns to its loading state, which is the skeleton list
- **AND** a success replaces the failure rendering with the list
