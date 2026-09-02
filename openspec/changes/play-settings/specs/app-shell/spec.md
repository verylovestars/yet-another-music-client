## ADDED Requirements

### Requirement: Closing the last window follows the background-playback preference

The ViewModel graph SHALL be built once per process, before the first window, and SHALL be held
independently of any window. When the last window closes, the application SHALL consult a pure
rule of the `"Продолжать в фоне"` preference and the player's state: it SHALL keep running only
when the preference is on **and** the player is playing, and SHALL quit otherwise. While the
application runs with no window, the player ceasing to play — the queue ending, a fault, or a
sign-out — SHALL quit the application. Launching the running application again (the Dock icon on
macOS) while no window is open SHALL open a new window on the same ViewModels, so the transport
shows what is playing.

#### Scenario: Background on, playing, window closed

- **WHEN** `"Продолжать в фоне"` is on, a track is playing, and the user closes the window
- **THEN** the sound continues
- **AND** the process keeps running with no window
- **AND** the queue keeps advancing as tracks end

#### Scenario: Background off, window closed

- **WHEN** `"Продолжать в фоне"` is off and the user closes the window
- **THEN** the application quits
- **AND** the sound stops with it

#### Scenario: Background on, nothing playing, window closed

- **WHEN** `"Продолжать в фоне"` is on, the player is paused or holds no track, and the user
  closes the window
- **THEN** the application quits

#### Scenario: The music ends while no window is open

- **WHEN** the application runs with no window and the player stops playing for any reason
- **THEN** the application quits

#### Scenario: The Dock brings the window back

- **WHEN** the application runs with no window and the user activates it from the Dock
- **THEN** one window opens
- **AND** the player bar shows the track that is playing, at its current position
- **AND** the session, likes, library and preferences are the ones from before the close

#### Scenario: The rule is testable without a window

- **WHEN** the close rule is evaluated in a plain unit test
- **THEN** `(on, Playing)` keeps playing and every other combination quits
