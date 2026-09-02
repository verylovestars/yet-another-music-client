## MODIFIED Requirements

### Requirement: The track menu's like pair agrees with the row's heart

Both items in a `TrackRow`'s context menu SHALL require a real service track id and an
`Authenticated` session, and each SHALL additionally require the set **it writes** to have loaded.
`Нравится` is therefore offered under exactly the conditions the row's heart is, including the
loaded liked set; `Не нравится` is offered under the loaded *disliked* set, which `track-dislikes`
guards independently. A row that draws no heart SHALL draw no `Нравится`, and a surface whose
disliked set has not answered SHALL draw no `Не нравится` — an item that records nothing and, on the
loaded track, would skip it anyway is the defect the second condition removes. In practice the two
conditions hold at the same moment, because one command starts both fetches.

The two items are two named outcomes, not one toggle drawn twice, and they name **different
operations**. `Нравится` SHALL route to the same liked-set command the row's heart routes to and
make the track liked. `Не нравится` SHALL route to the `track-dislikes` command and make the track
disliked — the reference app's meaning for that label — which by mutual exclusion also leaves the
track not liked. Neither item SHALL undo the state it names: activating `Нравится` on an
already-liked track leaves it liked, and activating `Не нравится` on an already-disliked track
leaves it disliked.

Both items SHALL leave the row's heart showing the resulting state without a second request:
`Нравится` liked, `Не нравится` unliked. `Не нравится` SHALL go through the same command the player
bar's dislike control goes through, so the two surfaces record identical operations and the
transport's skip rule is decided once.

#### Scenario: The menu and the heart agree

- **WHEN** the user activates `Нравится` in a row's menu
- **THEN** the same command the heart uses records the like
- **AND** the row's heart renders in the liked form once the command has notified

#### Scenario: `Не нравится` records a dislike, not an un-like

- **WHEN** the user activates `Не нравится` in the menu of a liked track
- **THEN** the track id is in the disliked set
- **AND** the row's heart renders in the unliked form, because the two opinions are exclusive
- **AND** no separate un-like request was issued in addition to the dislike

#### Scenario: The pair is absent where the heart is

- **WHEN** the session is `Anonymous`, or the row stands in for content the service does not know
- **THEN** the row draws no heart
- **AND** its menu, if it has one, draws neither `Нравится` nor `Не нравится`

#### Scenario: Each item follows the set it writes

- **WHEN** the liked set has loaded and the disliked set has not
- **THEN** the menu lists `Нравится`
- **AND** it does not list `Не нравится`

#### Scenario: The two items are outcomes, not a toggle

- **WHEN** a menu opens on a track that is already liked
- **THEN** `Нравится` and `Не нравится` are both listed
- **AND** activating `Нравится` leaves the track liked rather than unliking it
- **AND** activating `Не нравится` a second time on an already-disliked track leaves it disliked
  rather than clearing the dislike

#### Scenario: A menu dislike from a list does not move the music

- **WHEN** the user activates `Не нравится` on a row that is not the track the player holds
- **THEN** the dislike is recorded
- **AND** the loaded track and the play state are unchanged
