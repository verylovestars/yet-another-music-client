## MODIFIED Requirements

### Requirement: Playback rows record preferences and claim nothing about audio

The group titled `"Воспроизведение"` SHALL contain exactly three toggle rows —
`"Высокое качество звука"` / `"320 kbps, требует Плюс"`, `"Плавный переход между треками"`, and
`"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"` — with a toggle of
38×22 at radius 11 holding a 16×16 knob at radius 8; on, the track is `accent`, the knob is
`#FFFFFF` and the knob sits right; off, the track is `toggle-off` and the knob sits left.

Every one of the three preferences SHALL have a consumer. Activating a toggle SHALL record the
persisted preference and SHALL NOT interrupt, restart or re-fetch audio that is already playing:
quality applies to the next stream resolved, crossfade applies to the next transition, and
background playback applies to the next window close. The group SHALL NOT carry a disclosure row,
because nothing in it is unimplemented.

#### Scenario: A toggle records a preference and takes effect at its next boundary

- **WHEN** the user activates any of the three toggles
- **THEN** the corresponding preference is flipped and persisted
- **AND** the toggle's knob moves to the matching side
- **AND** audio already playing is not interrupted or re-fetched

#### Scenario: The knob is placed, not animated

- **WHEN** a toggle changes state
- **THEN** the knob is drawn at the opposite edge of its track on the next frame
- **AND** no transition or animation runs between the two positions

#### Scenario: The disclosure row is gone

- **WHEN** the `"Воспроизведение"` group renders
- **THEN** it contains the three toggle rows and no other row
- **AND** no string in the workspace states that playback settings are recorded and not yet in effect
