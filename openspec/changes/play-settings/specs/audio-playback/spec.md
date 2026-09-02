## MODIFIED Requirements

### Requirement: Only the quality preference gains a consumer

All three playback preferences SHALL have a consumer. The stored high-quality preference SHALL
select the quality asked of the stream endpoint, and it SHALL be honoured only for a session that
may use it. The crossfade preference SHALL decide whether the queue advances with an overlapping
transition. The background-playback preference SHALL decide whether closing the last window quits
the application. The Settings screen SHALL NOT disclose that any playback preference is
unimplemented.

#### Scenario: Quality follows the preference and the entitlement

- **WHEN** a session that may use high quality has the preference set
- **THEN** the high tier is requested for the stream
- **WHEN** the session may not use high quality
- **THEN** the standard tier is requested regardless of the stored value

#### Scenario: The stored value is not trusted on its own

- **WHEN** the stored preference is set but the current session is not entitled
- **THEN** the standard tier is requested
- **AND** the stored value is left unchanged so it applies again when entitlement returns

#### Scenario: Crossfade and background playback reach their consumers

- **WHEN** either of those two toggles is activated
- **THEN** the preference is persisted
- **AND** the next queue transition or the next window close honours it
- **AND** audio already playing is not interrupted

### Requirement: Playback stops cleanly and leaves nothing running

Changing track SHALL stop the previous stream and cancel its download before the next one starts,
except during a crossfade, where the previous stream SHALL be stopped and its download cancelled
when the fade ends. Signing out SHALL stop playback. The audio thread, the download task and any
temporary storage SHALL NOT outlive the application, and abandoned downloads SHALL NOT continue
consuming network or disk.

#### Scenario: Track change cancels the previous stream

- **WHEN** the user activates a second track while the first is still playing or still downloading
- **THEN** the first stream's download is cancelled and its decoder is dropped
- **AND** at most one stream is being downloaded and decoded outside a crossfade
- **AND** no audio from the first track is heard after the second starts

#### Scenario: A crossfade holds two streams for the length of the fade only

- **WHEN** a transition is in progress
- **THEN** exactly two streams are live: the outgoing and the incoming
- **AND** when the fade elapses the outgoing decoder is dropped and its download cancelled

#### Scenario: Signing out stops the sound

- **WHEN** the session signs out during playback
- **THEN** playback stops
- **AND** the transport reflects the stopped state rather than claiming to play

#### Scenario: Exit leaves nothing behind

- **WHEN** the application exits
- **THEN** the audio thread and any download task terminate
- **AND** temporary storage created for streaming is released
- **AND** no orphan process or thread keeps the output device open

## ADDED Requirements

### Requirement: Tracks crossfade when the preference says so

When `"Плавный переход между треками"` is on, the player SHALL advance to the next queue entry
before the current one ends, so that the two overlap for a fixed fade length during which the
outgoing track's gain falls to silence and the incoming track's gain rises from silence to the
player's volume. The fade length SHALL be a single constant of 3 seconds. The transition SHALL be
requested through the engine port as an attribute of the play request, so a test double records
it. A transition SHALL start at most once per loaded stream, and SHALL start only for a track
whose limit is `Full` and whose duration is known. A track under a preview limit SHALL end as it
does today and SHALL NOT crossfade, because a preview does not walk the queue. When the queue has
no next entry the track SHALL play to its end and playback SHALL stop as it does today.

#### Scenario: The queue advances early and asks for a fade

- **WHEN** crossfade is on, a `Full` track with a known duration is playing, and the position
  reaches the duration minus the fade length
- **THEN** the next queue entry is resolved and the engine is asked to play it with the fade
  length as its crossfade
- **AND** the transport names the next track from that moment

#### Scenario: A cut when the preference is off

- **WHEN** crossfade is off and a track reaches its end
- **THEN** the engine reports the end and the next entry is played with no crossfade
- **AND** the request carries no fade length

#### Scenario: One fade per stream

- **WHEN** a transition has started for the current stream
- **THEN** no second transition starts for the same stream
- **AND** the next loaded stream may start its own

#### Scenario: Previews never crossfade

- **WHEN** crossfade is on and the current track is under a preview limit
- **THEN** no transition is requested
- **AND** the preview stops at its bound as it does today

#### Scenario: A track with no known duration plays to its end

- **WHEN** crossfade is on and the current track's duration is unknown
- **THEN** no transition is requested
- **AND** the queue advances at the engine's end-of-track event

#### Scenario: A volume change during the fade lands

- **WHEN** the volume is changed while a fade is in progress
- **THEN** the fade continues towards the new level
- **AND** the incoming track ends the fade at the new level

#### Scenario: Pausing, stopping or activating another track ends the fade

- **WHEN** the user pauses, stops, or activates a track while a fade is in progress
- **THEN** the outgoing track is dropped immediately
- **AND** only the track the transport names is left in the engine

#### Scenario: A failed incoming stream does not leave the outgoing playing

- **WHEN** the incoming stream cannot be opened or decoded during a transition
- **THEN** the outgoing track is dropped
- **AND** the fault is reported as it is for any failed activation
