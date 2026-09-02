## ADDED Requirements

### Requirement: The hero offers the actions the screen can perform

The hero SHALL draw a 34 px circular «⋯» control beside its play-all, filled with `bg-sunken` and
carrying the `ellipsis` glyph in `text-secondary`. On hover, and while its menu is open, the fill
SHALL be `surface-raise`; while its menu is open the glyph SHALL be `text-primary`.

Its menu SHALL be `ui::ContextMenu`, anchored by its top-right corner below the control, and SHALL
offer «Слушать далее», «Перемешать» and «Поделиться». It SHALL NOT offer «Скачать», «Добавить в
плейлист» or «Не рекомендовать», which nothing backs, and SHALL NOT offer a library action: the
entity's detail never states whether this account likes it, and the screen SHALL NOT draw a like
state it does not know.

«Поделиться» SHALL put the entity's public address on the clipboard and SHALL say so beside the
hero's controls. The hero's height is declared rather than measured, so the message SHALL NOT be
placed where it would change that height.

#### Scenario: Opening the hero's menu

- **WHEN** the hero's «⋯» is activated
- **THEN** the popup is painted below the control and does not cover it
- **AND** it offers exactly «Слушать далее», «Перемешать» and «Поделиться»

#### Scenario: Closing it again

- **WHEN** a press lands outside the open popup, or Escape is pressed
- **THEN** the menu closes
- **AND** a press on the «⋯» itself leaves it closed rather than reopening it

#### Scenario: Sharing the entity

- **WHEN** «Поделиться» is activated
- **THEN** the entity's public address is on the clipboard
- **AND** the hero says the link was copied
- **AND** the hero's height is unchanged

#### Scenario: Queueing the entity next

- **WHEN** «Слушать далее» is activated
- **THEN** the entity's whole ordered track list is queued after the current track
- **AND** nothing starts playing
