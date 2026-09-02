## ADDED Requirements

### Requirement: The hero's More control is drawn only once it has something to do

The Liked hero's actions row SHALL draw the designed More control — a 34 px round button filled
`bg-sunken` holding the `ellipsis` glyph at 16 px in `text-secondary` — after the Shuffle button when
Shuffle is drawn and after `Слушать` when it is not. Activating it SHALL open the hero's action menu.

The control SHALL be absent whenever the menu it would open would hold no items: while the liked
list has produced no track ids to queue *and* there is no account whose link could be copied. A
trigger that opens an empty popup SHALL NOT be drawn, which is the same rule the row's own `⋯`
follows.

The control SHALL NOT change the hero's height, and its absence SHALL NOT move `Слушать` or Shuffle.

#### Scenario: The control in its designed place

- **WHEN** the Liked hero renders for a signed-in account whose liked ids have loaded
- **THEN** the actions row draws `Слушать`, then Shuffle, then a 34 px round `bg-sunken` button with
  the `ellipsis` glyph at 16 px in `text-secondary`
- **AND** activating it opens the hero's action menu

#### Scenario: Nothing to offer

- **WHEN** the screen is anonymous, or the liked ids have not loaded and no account login is known
- **THEN** no `⋯` is drawn on the hero
- **AND** `Слушать` and Shuffle keep the positions they have when it is drawn

#### Scenario: One item is enough

- **WHEN** exactly one of the two actions is available
- **THEN** the `⋯` is drawn
- **AND** its menu holds that one item and no divider

### Requirement: The hero's menu is the shared action menu, anchored to its own trigger

The hero SHALL open `ui::ContextMenu` — the same widget every `⋯` in the app opens, whose chrome,
item shape, group dividers, deferred painting and dismissal the `design-system` capability specifies.
The Liked screen SHALL contribute only which items exist and where the popup hangs: anchored below
the trigger with its right edge aligned to the trigger's right edge.

The hero's menu SHALL share the screen's single menu state under a key of its own, so at most one
menu is open on the Liked screen at a time: opening the hero's menu SHALL close any open row menu,
and opening a row's menu SHALL close the hero's.

The popup SHALL be painted above the filter row and every track row below it, and a menu opened with
the screen scrolled SHALL be fully visible.

#### Scenario: The popup's place

- **WHEN** the hero's `⋯` is activated
- **THEN** the popup is drawn below the trigger with its right edge aligned to the trigger's right
  edge
- **AND** it is painted over the filter row and the track list rather than under them

#### Scenario: One menu on the surface

- **WHEN** a track row's menu is open and the user activates the hero's `⋯`
- **THEN** the row's menu closes and the hero's opens from that one press
- **AND** the row leaves `MenuOpen`

#### Scenario: The hero's menu closes

- **WHEN** the user clicks outside the open hero menu, presses Esc, or activates an item
- **THEN** the menu closes
- **AND** focus returns to where it was before the menu opened
- **AND** a click that dismissed the menu does not activate whatever was under it

### Requirement: `Слушать далее` queues the whole liked list after what is playing

The menu SHALL offer `Слушать далее` with the `play-next` glyph. Activating it SHALL insert every
track of the list the hero's `Слушать` would play, in that same order, immediately after the entry
now playing, and SHALL NOT change what is playing, the playback position or the play state. The two
hero actions SHALL never disagree about which tracks the screen represents.

When the queue is empty — nothing is playing, so there is no entry to follow — activating it SHALL
start that same list at its first track instead, because a menu item that reports success and
changes nothing is not an action.

The queue panel's cached metadata SHALL be dropped and refetched rather than patched, since an
insertion invalidates every cached entry after it.

The item SHALL be absent while the screen holds no track ids to queue — the liked list still
loading, failed, empty, or anonymous.

#### Scenario: Queued after the current track

- **WHEN** a track is playing and the user activates `Слушать далее`
- **THEN** the queue holds, immediately after the playing entry, every track the hero's `Слушать`
  would play, in the shown order
- **AND** the playing track, its position and the play state are unchanged
- **AND** advancing to the next track plays the first of the inserted tracks

#### Scenario: Nothing is playing

- **WHEN** the queue is empty and the user activates `Слушать далее`
- **THEN** the queue becomes that same ordered list
- **AND** playback starts at its first track

#### Scenario: The queue panel after an insertion

- **WHEN** the insertion lands and the queue panel is opened
- **THEN** the panel lists the queue as it now is
- **AND** no entry it shows is a title from before the insertion

#### Scenario: Nothing to queue

- **WHEN** the liked ids are loading, failed, or empty
- **THEN** `Слушать далее` is absent from the menu
- **AND** no drawn item does nothing when activated

### Requirement: `Копировать ссылку` copies the liked playlist's public address

The menu SHALL offer `Копировать ссылку` with the `link` glyph. Activating it SHALL write
`https://music.yandex.ru/users/{login}/playlists/3` to the system clipboard, where `login` is the
signed-in account's login and `3` is the kind the service gives every account's liked-tracks
playlist. It SHALL issue no request.

The item SHALL be absent when there is no signed-in account, and when the account's login is missing
or blank — the address cannot be composed, and a link to `users//playlists/3` is not a link.

The app has no notification surface, so activating the item SHALL close the menu and SHALL NOT
invent a confirmation banner, toast or dialog.

#### Scenario: The copied address

- **WHEN** a signed-in account whose login is `kovaleva` activates `Копировать ссылку`
- **THEN** the system clipboard holds `https://music.yandex.ru/users/kovaleva/playlists/3`
- **AND** no network request was issued
- **AND** the menu closes

#### Scenario: No login to address

- **WHEN** the screen is anonymous, or the account reports no login or a blank one
- **THEN** `Копировать ссылку` is absent from the menu

#### Scenario: No confirmation is invented

- **WHEN** the address is copied
- **THEN** the only visible change is that the menu closed
- **AND** no banner, toast or dialog appears

### Requirement: The hero's menu draws only what the app can perform

The hero's menu SHALL hold exactly the items above and no others. `Поделиться`,
`Добавить в плейлист`, `Скачать`, `Переименовать`, `Удалить` and anything else a reference client
puts on a playlist menu SHALL be absent: none has a wrapped endpoint or a surface behind it, and the
link copy is what sharing means here. An action SHALL NOT be drawn inert merely because a reference
client draws it.

#### Scenario: The full menu

- **WHEN** both actions are available and the menu opens
- **THEN** it lists `Слушать далее` then `Копировать ссылку` and nothing else
- **AND** a divider separates them, because they are different groups of action

#### Scenario: An action with no implementation

- **WHEN** an action a reference client offers on a playlist menu has no behaviour in this app
- **THEN** it is absent from the menu rather than drawn inert
- **AND** nothing on the hero advertises an action the app will not perform
