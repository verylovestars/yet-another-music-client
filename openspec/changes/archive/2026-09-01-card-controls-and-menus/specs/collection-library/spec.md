## ADDED Requirements

### Requirement: A card in the library tabs offers the four actions Collection can perform

Every card in `Альбомы` and `Плейлисты` SHALL wire the play intent, the menu intent and the like
intent. Its heart SHALL be drawn filled, because an entry is in the tab precisely because it is in
the account's library.

Its menu SHALL offer exactly the actions this application can perform, in the design's order and
groups: «Слушать далее», «Перемешать», «Убрать из любимых», «Поделиться». The design's «Закрепить»,
«Редактировать плейлист», «Добавить в плейлист», «Скачать» and «Не рекомендовать» SHALL NOT be drawn,
because nothing backs them; «Удалить плейлист» SHALL NOT be drawn while the application has no
confirmation surface to put in front of an irreversible deletion.

- «Слушать далее» SHALL queue the entity's whole ordered track list after the track playing, and
  SHALL start nothing.
- «Перемешать» SHALL start the entity's whole track list in an order the account did not choose.
- «Убрать из любимых» SHALL ask the service to remove the entity and SHALL then reload the tab.
- «Поделиться» SHALL put the entity's public address on the clipboard and SHALL say so.

#### Scenario: Queueing an entity next

- **WHEN** «Слушать далее» is activated while something is playing
- **THEN** the entity's tracks are inserted after the current track in the entity's own order
- **AND** what is playing keeps playing

#### Scenario: Shuffling an entity

- **WHEN** «Перемешать» is activated
- **THEN** every track of the entity is handed to the player
- **AND** none is dropped or repeated

#### Scenario: Removing an entity from the library

- **WHEN** the heart or «Убрать из любимых» is activated
- **THEN** the service is asked to remove that entity
- **AND** the tab reloads, so the card leaves only because the service agreed

#### Scenario: A refused removal

- **WHEN** the service refuses the removal
- **THEN** the card is still there
- **AND** the tab says the removal failed, and offers no retry of its own

#### Scenario: Sharing an entity

- **WHEN** «Поделиться» is activated
- **THEN** the entity's public address is on the clipboard
- **AND** the tab says the link was copied

#### Scenario: Only one menu is open

- **WHEN** a card's «⋯» is activated while another card's menu is open
- **THEN** the first menu closes
- **AND** exactly one menu is open

### Requirement: Home and Search draw no card menu and no card heart

The cards on Home and in Search SHALL keep the play intent alone. They SHALL NOT draw a «⋯» or a
heart.

Neither surface learns whether the account likes what it is drawing, and neither owns the commands
the menu's actions route to. The design boards that specify the cluster and the menus describe the
library tabs and the playlist hero; extending either to a surface that cannot answer the question is
how a heart comes to report the wrong library state.

#### Scenario: A Home or Search card

- **WHEN** a card is drawn on Home or in Search results
- **THEN** hovering it shows the play control and nothing else
- **AND** no «⋯» and no heart are painted
