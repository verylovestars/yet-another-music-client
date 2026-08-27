## ADDED Requirements

### Requirement: Activating a track produces sound from a real decoder and a real output device

Activating a track SHALL resolve a stream, decode it and play it through the operating system's
audio output. The application SHALL therefore contain a decoder and an output device, and the
transport's playing state SHALL mean that audio is being produced. Silence while the transport
reports playing SHALL be a defect, not an accepted condition.

#### Scenario: A track plays

- **WHEN** the user activates a track the session may play
- **THEN** a stream URL is resolved for that track
- **AND** the stream is decoded and audible through the default output device
- **AND** the transport's state is playing while sound is produced

#### Scenario: Pause silences the output and resume restores it

- **WHEN** the user pauses a playing track
- **THEN** the output goes silent and the decoder holds its position
- **WHEN** the user resumes
- **THEN** audio continues from the position it held, not from the start

#### Scenario: The output device is opened when it is first needed

- **WHEN** the application starts
- **THEN** no output device is opened
- **WHEN** the first track is activated
- **THEN** the device is opened at that point
- **AND** a machine with no usable output device still starts, renders and navigates

### Requirement: The audio engine is a port with a test double, not a hard dependency of the app

The decoder, the output device and the audio thread SHALL live in a workspace package that
depends on neither `gpui` nor the Yandex API client. That package SHALL expose its capability
through a trait, and the application SHALL receive an implementation by injection at its single
construction site. The headless test suite SHALL run against a test double and SHALL NOT open an
audio output device.

#### Scenario: The audio package knows nothing about the app or the service

- **WHEN** the audio package is compiled
- **THEN** it imports neither `gpui` nor `gpui_component`
- **AND** it references no track id, no access token and no playback-limit type
- **AND** its entry point takes a stream URL, an optional byte length, an optional media-type
  hint and an optional end bound

#### Scenario: Tests use a double

- **WHEN** the headless test suite runs
- **THEN** the player receives a test double rather than the real engine
- **AND** no output device is opened by any test
- **AND** the suite passes on a machine with no audio hardware

#### Scenario: The engine is injected, not global

- **WHEN** the player's ViewModel is constructed
- **THEN** it receives the engine as a constructor argument
- **AND** the engine is not stored as an application global
- **AND** exactly one engine is constructed per application run

### Requirement: The stream URL comes from the API and is never constructed by guesswork

The stream URL SHALL be obtained from an endpoint the API client wraps. The client SHALL prefer
the endpoint that returns a direct URL and SHALL fall back to the download-info endpoint together
with its own link resolver when the preferred endpoint does not answer. No URL, signature, salt
or host SHALL be assembled by code in this project, and no endpoint SHALL be invented. A resolved
URL SHALL NOT be written to a log, an error message or any user-visible surface.

#### Scenario: The preferred endpoint answers

- **WHEN** a stream is resolved for a track
- **THEN** the file-info endpoint is asked first, with an explicit quality and codec set
- **AND** the URL it returns is used directly, with no second request and no signing step
- **AND** the reported byte length is carried alongside the URL

#### Scenario: The fallback path

- **WHEN** the file-info endpoint does not answer for a track
- **THEN** the download-info endpoint is used and its own direct-link resolver produces the URL
- **AND** the signing scheme is the client library's, not this project's
- **AND** the fallback is not reported to the user, because the outcome is the same

#### Scenario: Neither path answers

- **WHEN** both stream-resolution paths fail for a track
- **THEN** no audio is started
- **AND** the failure surfaces as a playback fault
- **AND** no partially built or guessed URL is requested

#### Scenario: A resolved URL is not disclosed

- **WHEN** stream resolution succeeds or fails
- **THEN** no signed URL, host or signature appears in any log line, fault message or rendered
  string

### Requirement: One activation issues one resolution pass

Activating a track SHALL NOT ask the service for the same answer twice. The metadata, the
playback limit and the stream source SHALL be produced by a single resolution pass that shares
the responses it already has, and the number of requests per activation SHALL NOT increase
relative to the behaviour before audio existed.

#### Scenario: Requests per activation

- **WHEN** the user activates one track
- **THEN** the track metadata, the playback limit and the stream source are all derived from that
  one pass
- **AND** the download-info response is used both for preview detection and for the fallback URL
- **AND** no endpoint is called twice for one activation

#### Scenario: The limit derivation is not duplicated

- **WHEN** the stream response reports that every offered stream is a preview
- **THEN** the existing limit-refinement rule is applied to reach the final limit
- **AND** no second, parallel implementation of that rule exists

### Requirement: The elapsed position is read from the decoder, never integrated from a wall clock

The elapsed position the application renders SHALL be the position the decoder reports. While
audio is running, the player's ViewModel SHALL poll that position through exactly one retained
task and write it through a command that notifies. That task SHALL exist only while audio is
running, and the application SHALL NOT advance the position by adding elapsed real time.

#### Scenario: The position advances while playing

- **WHEN** a track has been playing for several seconds
- **THEN** the elapsed label and the progress fill both reflect the decoder's position
- **AND** the value was read from the decoder rather than computed from the time play was pressed

#### Scenario: The tick stops when audio stops

- **WHEN** playback is paused, stopped, or the track is changed
- **THEN** the polling task is cancelled by being dropped or replaced
- **AND** no polling task remains running while nothing is playing
- **AND** at most one polling task exists at any moment

#### Scenario: The tick is coarser than the display, not finer

- **WHEN** the position is polled
- **THEN** the interval is fine enough that the `m:ss` label never skips a second
- **AND** it is not one poll per frame
- **AND** each poll results in at most one notification

#### Scenario: No wall-clock integration

- **WHEN** the audio output stalls, the device changes, or decoding falls behind
- **THEN** the rendered position follows the decoder and does not run ahead of the sound
- **AND** the position is never derived from a timer's own accumulated elapsed time

### Requirement: Seeking moves the decoder within the permitted window

A seek SHALL move the decoder's playback position, not only the rendered label. The target SHALL
be clamped to the range the current playback limit permits before it reaches the decoder, so the
decoder is never asked to move outside that range. A seek that the decoder refuses SHALL leave
the rendered position where the decoder actually is.

#### Scenario: Seeking a playable track

- **WHEN** the user clicks the progress track at a point inside the permitted range
- **THEN** the decoder moves to that position and audio continues from there
- **AND** the rendered position matches the decoder's new position

#### Scenario: Seeking is clamped before it reaches the decoder

- **WHEN** the user clicks beyond the end of a preview window
- **THEN** the clamped position is what the decoder is asked for
- **AND** the decoder is never asked for a position outside the permitted range

#### Scenario: A refused seek does not desynchronise the display

- **WHEN** the decoder cannot perform the requested seek
- **THEN** the rendered position remains the decoder's actual position
- **AND** the refusal is not silently rendered as a successful move

#### Scenario: Seeking while paused

- **WHEN** the user seeks while the transport is paused
- **THEN** the decoder's position moves and no sound starts
- **AND** resuming continues from the sought position

### Requirement: Volume changes reach the output

The volume level the player owns SHALL be applied as the output's gain. Setting the volume SHALL
take effect on audio that is already playing, without restarting or reloading it, and the level
in force at the start of playback SHALL be the level the player currently holds.

#### Scenario: Volume applies while playing

- **WHEN** the user drags the volume track during playback
- **THEN** the loudness of the output follows the level
- **AND** playback is not interrupted, restarted or re-fetched

#### Scenario: The launch level is honoured

- **WHEN** the first track of a session starts
- **THEN** it plays at the level the player holds at that moment rather than at the engine's own
  default

#### Scenario: The extremes are reachable

- **WHEN** the level is set to its minimum
- **THEN** the output is silent
- **WHEN** it is set to its maximum
- **THEN** the output plays at unity gain and is not amplified beyond it

### Requirement: A preview limit bounds the audio, not only the scrub bar

When the playback limit for the current track is a preview window, the audio itself SHALL stop at
the end of that window. The bound SHALL be enforced by the source that is played, so that it holds
regardless of whether the interface is polling, visible or responsive. Reaching the bound SHALL
NOT be reported as an error, and SHALL NOT advance the queue.

#### Scenario: A guest hears exactly the granted window

- **WHEN** an anonymous session plays a track whose response granted a preview window
- **THEN** audio starts at the beginning and stops at the end of that window
- **AND** the window's length came from the response rather than from a constant
- **AND** the stop is not reported as an error, a failure or a crash

#### Scenario: The bound holds without the interface

- **WHEN** the window is not being repainted and no position poll happens to fall on the bound
- **THEN** the audio still stops at the bound
- **AND** the bound is not enforced by comparing a polled position against a limit

#### Scenario: A preview stop does not walk the queue

- **WHEN** playback stops because it reached the preview bound
- **THEN** the queue does not advance
- **AND** the transport remains interactive and the limit notice remains visible

#### Scenario: An unavailable track resolves no stream

- **WHEN** the limit for the activated track is unavailable
- **THEN** no stream URL is requested and no decoder is constructed
- **AND** the transport controls remain interactive
- **AND** the reason is carried by the existing notice rather than by a fault

### Requirement: The queue is explicit and the transport moves through it

Activating a list SHALL establish an ordered queue of track ids together with the index currently
playing. The player SHALL expose commands to move to the next and previous entries, and the queue
SHALL advance on its own when a track reaches its natural end. The order and the index SHALL be
observable state, and "what plays next" SHALL be answerable without inspecting the decoder.

#### Scenario: Activation establishes the queue

- **WHEN** the user activates the fourth row of a list
- **THEN** the queue holds the list's ordered ids and the current index is that row's index
- **AND** ids whose metadata has not arrived are still part of the queue

#### Scenario: A finished track advances the queue

- **WHEN** a track reaches its natural end
- **THEN** the next entry becomes current and starts playing
- **AND** the elapsed position restarts from zero for the new track

#### Scenario: The transport arrows move through the queue

- **WHEN** the user activates the forward arrow
- **THEN** the next entry becomes current and starts playing
- **WHEN** the user activates the back arrow
- **THEN** the previous entry becomes current and starts playing
- **AND** at the first entry the back arrow restarts the current track instead of doing nothing

#### Scenario: Repeat decides what happens after the last entry

- **WHEN** the last entry finishes while repeat is off
- **THEN** playback stops, the transport shows its paused state and no further request is issued
- **WHEN** the last entry finishes while repeat is on
- **THEN** the first entry becomes current and plays

#### Scenario: A single activation with no list

- **WHEN** a track is activated from a surface that supplies no list
- **THEN** the queue holds that one track
- **AND** when it finishes, playback stops rather than choosing a track the user did not select

#### Scenario: A skipped entry that cannot be played does not stall the queue

- **WHEN** the next entry's stream cannot be resolved
- **THEN** the failure is reported as a fault for that entry
- **AND** the queue does not silently retry the same entry forever

### Requirement: A playback fault is reported honestly and is distinct from a limit notice

A failure of the audio pipeline — a stream that cannot be resolved, an output device that cannot
be opened, a download that dies, or a decoder that rejects its input — SHALL be represented by a
fault type separate from the playback-limit notice. A fault SHALL be allowed to name the failure
plainly, and SHALL NOT be worded as a feature or a limitation. A fault SHALL NOT disclose a URL,
a host, a signature or a library error string. Where a fault and a notice both apply, the fault
SHALL be shown.

#### Scenario: A fault is a separate type from a notice

- **WHEN** the fault type is defined
- **THEN** it is not the playback-notice type and does not reuse its copy
- **AND** the rule forbidding error wording applies to notices only
- **AND** the test enforcing that rule tests notices and does not scan fault copy

#### Scenario: A stream that will not resolve

- **WHEN** stream resolution fails for the activated track
- **THEN** a fault is shown in the player's right-hand slot
- **AND** it states that the track could not be started
- **AND** it discloses no URL, host, signature or library error text

#### Scenario: The output device cannot be opened

- **WHEN** the output device cannot be opened at the moment sound is requested
- **THEN** a fault states that no audio output is available
- **AND** the application keeps running, rendering and navigating

#### Scenario: A fault outranks a notice

- **WHEN** an anonymous session's stream fails to resolve
- **THEN** the fault is shown rather than the preview notice
- **AND** the preview notice returns once the fault clears

#### Scenario: A fault does not disable the transport

- **WHEN** a fault is showing
- **THEN** every transport control remains interactive
- **AND** activating another track clears the fault if that activation succeeds

#### Scenario: A fault is recoverable without a restart

- **WHEN** a fault is showing and the user activates a track that can be played
- **THEN** the fault is cleared and playback starts
- **AND** no application restart is required

### Requirement: Playback stops cleanly and leaves nothing running

Changing track SHALL stop the previous stream and cancel its download before the next one starts.
Signing out SHALL stop playback. The audio thread, the download task and any temporary storage
SHALL NOT outlive the application, and abandoned downloads SHALL NOT continue consuming network
or disk.

#### Scenario: Track change cancels the previous stream

- **WHEN** the user activates a second track while the first is still playing or still downloading
- **THEN** the first stream's download is cancelled and its decoder is dropped
- **AND** only one stream is being downloaded and decoded at a time
- **AND** no audio from the first track is heard after the second starts

#### Scenario: Signing out stops the sound

- **WHEN** the session signs out during playback
- **THEN** playback stops
- **AND** the transport reflects the stopped state rather than claiming to play

#### Scenario: Exit leaves nothing behind

- **WHEN** the application exits
- **THEN** the audio thread and any download task terminate
- **AND** temporary storage created for streaming is released
- **AND** no orphan process or thread keeps the output device open

### Requirement: Only the quality preference gains a consumer

The stored high-quality preference SHALL select the quality asked of the stream endpoint, and it
SHALL be honoured only for a session that may use it. The crossfade and background-playback
preferences SHALL remain recorded with no consumer, and the application SHALL continue to
disclose that those two are not implemented.

#### Scenario: Quality follows the preference and the entitlement

- **WHEN** a session that may use high quality has the preference set
- **THEN** the high tier is requested for the stream
- **WHEN** the session may not use high quality
- **THEN** the standard tier is requested regardless of the stored value

#### Scenario: The stored value is not trusted on its own

- **WHEN** the stored preference is set but the current session is not entitled
- **THEN** the standard tier is requested
- **AND** the stored value is left unchanged so it applies again when entitlement returns

#### Scenario: Crossfade and background playback still do nothing

- **WHEN** either of those two toggles is activated
- **THEN** the preference is persisted and playback is unaffected
- **AND** no crossfade is performed and no playback survives the window closing

#### Scenario: The disclosure narrows rather than disappearing

- **WHEN** the playback settings group renders
- **THEN** it still discloses that some of its settings are recorded and not yet implemented
- **AND** that disclosure names crossfade and background playback and does not name audio quality
