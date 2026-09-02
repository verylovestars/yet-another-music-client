## ADDED Requirements

### Requirement: Shuffle is a mode the queue can be taken out of

The player SHALL hold an observable shuffle mode, off by default, toggled only by a named command
that notifies. While the mode is on, every queue the player adopts SHALL have the entries *after*
the current one placed in a random order, and the entry the caller asked to start SHALL still be
the one that starts. Turning the mode on SHALL reorder the queue that is already playing without
interrupting it; turning it off SHALL restore the order that queue was adopted in, still positioned
at the track that is playing. The effective order SHALL be the queue itself — the same ordered ids
and index the transport, repeat's wrap, the end-of-track advance and the queue panel already read —
so nothing downstream learns a second concept. The permutation SHALL be a pure model function
taking its randomness as a seed argument, so a test can pin it. The mode SHALL NOT be persisted:
it is off again after a restart.

This requirement supersedes the declared non-goal of the pending change `player-shuffle`, whose
requirement *A list can be started in a random order* carried the sentence "Shuffling SHALL NOT be
a persistent mode…" and the scenario *Shuffle is not a mode*. Both have been struck from that
change's delta, so the two merge in any archive order. Everything else in that requirement stands:
the one-shot command still always begins a new order and starts playback, and still never pauses a
track it happens to hold.

#### Scenario: The mode starts off and is toggled by one command

- **WHEN** the player is created
- **THEN** the shuffle mode is off
- **WHEN** the shuffle command is activated
- **THEN** the mode is on and observers of the player are notified
- **WHEN** it is activated again
- **THEN** the mode is off and observers are notified again
- **AND** no other command changes the mode

#### Scenario: Turning shuffle on randomises what is coming, not what is playing

- **WHEN** a list is playing at some entry and the shuffle command is activated
- **THEN** the track that is playing keeps playing, from the position it had
- **AND** the entries after it are in an order the command chose
- **AND** the entries before it are untouched, so the back arrow still walks the history the user
  actually heard
- **AND** the current index is unchanged
- **AND** no track is resolved, activated, sought or stopped

#### Scenario: Turning shuffle off restores the order the queue was adopted in

- **WHEN** the queue has been shuffled by the mode and the shuffle command is activated again
- **THEN** the queue holds its entries in the order it was adopted in
- **AND** the track that is playing is still the current entry and keeps playing
- **AND** that holds however the current entry moved while the mode was on — the forward arrow, the
  end-of-track advance, a wrap under repeat, the back arrow, a click in the queue panel, a track
  queued to play next — because the queue tracks where each of its entries sits in the order it was
  adopted in rather than assuming the index means the same thing in both
- **AND** the entries after it are the adopted order's own entries after it
- **AND** the round trip loses, duplicates and invents no id, even when the list holds the same id
  more than once, where the current entry is the occurrence that was playing and not an earlier one
  carrying the same id
- **AND** turning the mode on again afterwards randomises what is coming again, and can be turned
  off again in its turn

#### Scenario: A new list started while the mode is on

- **WHEN** the mode is on and the user activates a row of a list
- **THEN** that row's track is the current entry and starts playing
- **AND** the entries after it are in a random order rather than the list's order
- **AND** turning the mode off afterwards restores the list's order, positioned at whatever is
  playing then

#### Scenario: The transport and the panel read the shuffled order

- **WHEN** the mode is on and the current entry finishes, or the forward arrow is activated
- **THEN** the next entry of the shuffled order becomes current
- **AND** with repeat on, the last entry wraps to the first entry of the shuffled order and the
  order is not shuffled again
- **AND** the queue panel lists the entries after the current one in the shuffled order, having
  discarded and refetched any metadata it held for the order that was

#### Scenario: A track queued to play next survives the round trip

- **WHEN** a track is queued to play next while the mode is on, and the mode is then turned off
- **THEN** that track is still the entry immediately after the current one
- **AND** it is not lost, duplicated, or moved to the end

#### Scenario: The one-shot shuffle command is unaffected by the mode

- **WHEN** the command that starts a list in a random order is used
- **THEN** it behaves exactly as it does with the mode off: a fresh random order, started at its
  first entry, never a pause of a held track
- **AND** because the order it adopted is the only order that queue has ever had, turning the mode
  off afterwards leaves that order in place rather than producing a list order the queue was never
  given

#### Scenario: The mode is armed without a queue

- **WHEN** the shuffle command is activated while nothing is playing and the queue is empty
- **THEN** the mode is on
- **AND** nothing is started, no request is issued and no fault is raised
- **AND** the next list activated has its upcoming entries randomised

#### Scenario: The mode does not survive a restart

- **WHEN** the mode is on and the application is restarted
- **THEN** the mode is off
- **AND** nothing was written to the preferences store to record it

#### Scenario: The permutation is a seeded model function

- **WHEN** the model's shuffle of the upcoming entries is given the same queue and the same seed
  twice
- **THEN** it yields the same order both times
- **AND** the entries at and before the current index are byte-for-byte the ones it was given
- **AND** the result is a permutation of the input — the same ids and the same count
- **AND** the function imports no UI framework and runs under an ordinary `cargo test`
