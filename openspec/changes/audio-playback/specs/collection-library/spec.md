## MODIFIED Requirements

### Requirement: Row activation and "Слушать всё" set player state from the current list order

Activating a row, and activating the `"Слушать всё"` pill, SHALL both invoke one named command on
the player ViewModel that takes the queue as the current list's ordered track ids together with the
index to start from — the row's own index, or 0 for the pill. The command SHALL establish that
queue on the player, set the player's current track and put the transport into its playing state,
and playback SHALL begin. The queue SHALL remain the list's order, so the transport's forward and
back controls and the automatic advance all follow the list the user activated. Neither action
SHALL be reachable while the list is empty or still loading.

#### Scenario: Activating a row

- **WHEN** the user activates the fourth row of a loaded list
- **THEN** the player command is called with the full list of track ids in list order and a start
  index of 3
- **AND** the player's current track becomes that row's track and the transport enters its playing
  state
- **AND** playback capability is evaluated for that track, so an anonymous preview constraint
  appears on the player surface
- **AND** audio starts for that track unless its capability or a fault prevents it

#### Scenario: Слушать всё

- **WHEN** the user activates `"Слушать всё"` on a loaded, non-empty list
- **THEN** the same player command is called with the same ordered ids and a start index of 0
- **AND** the queue order is the list order, including ids whose metadata has not yet arrived
- **AND** audio starts for the first entry

#### Scenario: The queue outlives the screen

- **WHEN** the user activates a row and then navigates to another route
- **THEN** the queue established by that activation is still the queue the transport advances
  through
- **AND** the list screen is not required to be open for the next track to play

#### Scenario: Nothing to play

- **WHEN** the list is empty, still loading, failed, or the session is anonymous
- **THEN** the Play-All pill is not rendered at all, so it cannot be activated
- **AND** no player command is issued
- **AND** no error is shown for the absence
