## MODIFIED Requirements

### Requirement: Playback rows record preferences and claim nothing about audio

The group titled `"Воспроизведение"` SHALL contain three toggle rows —
`"Высокое качество звука"` / `"320 kbps, требует Плюс"`, `"Плавный переход между треками"`, and
`"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"` — with a toggle of
38×22 at radius 11 holding a 16×16 knob at radius 8; on, the track is `accent`, the knob is
`#FFFFFF` and the knob sits right; off, the track is `toggle-off` and the knob sits left.

`"Высокое качество звука"` now has a consumer: it selects the quality the player asks for when it
resolves a stream, subject to the Plus gate specified below. Activating it SHALL record the
persisted preference and SHALL take effect on the next stream resolved; it SHALL NOT interrupt,
restart or re-fetch audio that is already playing.

`"Плавный переход между треками"` and `"Продолжать в фоне"` still have no consumer. Activating
either SHALL do exactly one thing: record a persisted preference. Because both secondary lines read
as promises about playback behaviour, the group SHALL carry an additional row stating that **those
two** settings are recorded and take effect when they are implemented. That row SHALL name only
those two, SHALL NOT claim that audio quality is unimplemented, and SHALL be removed by the changes
that implement crossfade and background playback.

#### Scenario: The quality toggle now reaches something

- **WHEN** an entitled session flips `"Высокое качество звука"`
- **THEN** the preference is flipped and persisted
- **AND** the next stream the player resolves asks for the matching quality
- **AND** audio already playing is not interrupted or re-fetched

#### Scenario: The other two toggles record a preference and nothing else

- **WHEN** the user activates `"Плавный переход между треками"` or `"Продолжать в фоне"`
- **THEN** the corresponding preference is flipped and persisted
- **AND** the toggle's knob moves to the matching side
- **AND** playback is unaffected: no crossfade occurs and no playback survives the window closing

#### Scenario: The knob is placed, not animated

- **WHEN** a toggle changes state
- **THEN** the knob is drawn at the opposite edge of its track on the next frame
- **AND** no transition or animation runs between the two positions

#### Scenario: The group discloses exactly what is still unimplemented

- **WHEN** the `"Воспроизведение"` group renders
- **THEN** it contains a row stating that crossfade and background playback are recorded and take
  effect when they are implemented
- **AND** that row does not name audio quality, which now has a consumer
- **AND** that row carries a 1 px top `divider` like any row after the first
- **AND** it reads as information rather than as a failure

#### Scenario: The disclosure does not outlive its reason

- **WHEN** a later change implements crossfade or background playback
- **THEN** that change removes the corresponding half of the disclosure
- **AND** the row disappears entirely once neither preference is inert
