## ADDED Requirements

### Requirement: A list can be started in a random order

The player SHALL expose a command that takes an ordered list of track ids, places every id in a
random order and starts playing the first entry of that order. The shuffled order SHALL be the
queue itself — the same ordered ids and index the transport, repeat and the queue panel already
read — so that what plays next, what the arrows reach and what the panel lists all agree without a
second concept. The command SHALL always begin a new order and start playback; it SHALL NOT pause
or resume a track that happens to be held. Shuffling SHALL NOT be a persistent mode: no state
records that a queue was shuffled, nothing displays one, and a later ordinary activation plays in
the order it was handed. The permutation SHALL be produced by a pure model function that takes its
randomness as an argument, so a test can seed it.

#### Scenario: Shuffle starts the list in a new order

- **WHEN** the shuffle command is given a list of more than one id
- **THEN** the queue holds every id of that list exactly once, in an order the command chose
- **AND** the current index is the first entry of that order
- **AND** that entry is resolved and starts playing, with the transport showing its playing state
- **AND** no id is dropped, duplicated or invented

#### Scenario: The transport walks the shuffled order

- **WHEN** the shuffled entry finishes, or the forward arrow is activated
- **THEN** the next entry of the shuffled order becomes current
- **AND** the back arrow returns to the previous entry of the shuffled order
- **AND** with repeat on, the last shuffled entry wraps to the first shuffled entry, not to the
  first entry of the original list, and the order is not shuffled again

#### Scenario: The queue panel lists the shuffled order

- **WHEN** the queue panel is opened after a shuffle
- **THEN** it lists the entries after the current one in the shuffled order
- **AND** any metadata it held for an earlier order is discarded and fetched again for this one

#### Scenario: Shuffle is a fresh start, never a toggle

- **WHEN** the shuffle command is given a list whose chosen first entry is the track the player is
  already holding, whether playing or paused
- **THEN** a new order is adopted and that entry starts from the beginning
- **AND** the transport is playing afterwards
- **AND** the command does not pause the held track, which is what a repeated ordinary activation
  of the held track does

#### Scenario: Shuffle is not a mode

- **WHEN** a list has been started shuffled and the user later activates a track from a list in
  the ordinary way
- **THEN** that list is queued in the order it was handed
- **AND** no control, state or copy reports that shuffle is on or off

#### Scenario: An empty list does nothing

- **WHEN** the shuffle command is given an empty list
- **THEN** the queue, the held track and the transport state are unchanged
- **AND** no request is issued

#### Scenario: A list of one plays that one track

- **WHEN** the shuffle command is given a list of exactly one id
- **THEN** that track starts and the queue holds only it

#### Scenario: The permutation is testable

- **WHEN** the model's shuffle is given the same list and the same seed twice
- **THEN** it yields the same order both times
- **AND** for a list of more than one id it yields a permutation of the list — the same ids, the
  same count, and not, for every seed, the original order
- **AND** the function imports no UI framework and runs under an ordinary `cargo test`
