## ADDED Requirements

### Requirement: Activating a recently played card opens it

A card in `"Недавно прослушанное"` that stands for a real entity SHALL be activatable, and activating
it SHALL open that entity's own route, carrying the identity the card holds. It SHALL NOT start
playback, SHALL NOT alter the queue and SHALL NOT change the transport. A designed placeholder row
SHALL NOT gain this behaviour, because there is no entity behind it to open.

#### Scenario: A real card is activated

- **WHEN** a user activates a card standing for a recently played playlist or album
- **THEN** that entity's route opens
- **AND** the player's current track, queue and transport state are unchanged
- **AND** the identity opened is the one the card carried, not one re-derived from its title

#### Scenario: A placeholder row

- **WHEN** the section is showing the designed placeholder rows
- **THEN** none of them opens an entity route
- **AND** they keep whatever behaviour they already had

#### Scenario: Home is intact on return

- **WHEN** the user returns to Home from an entity opened this way
- **THEN** Home shows the shelf and the rail it was showing
- **AND** the rail's horizontal scroll position is preserved
