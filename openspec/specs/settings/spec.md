# settings Specification

## Purpose
TBD - created by archiving change settings-screen. Update Purpose after archive.
## Requirements
### Requirement: Settings is built from the design's own group and row vocabulary

The Settings screen SHALL be composed of the design's group and row primitives rather than a
third-party settings surface. A group SHALL be a `v_flex` with gap 8 whose title is 13/600
`text-secondary` and whose body is a `v_flex` at radius 12, filled `bg-sunken` and clipped. A row
SHALL be an `h_flex` with gap 21, padding [14,16], `justify space_between` and `items center`, and
every row after the first in its group body SHALL carry a 1 px top `divider`. A row's label block
SHALL be a `v_flex` with gap 2 holding a Primary line at 13/500 `text-primary` and an optional
Secondary line at 12/normal `text-tertiary`. The page SHALL size itself from its content: no
element on it may carry a fixed height chosen to make a layout work.

#### Scenario: The third-party settings surface is gone

- **WHEN** the Settings screen is rendered
- **THEN** no type from `gpui_component::setting` is constructed anywhere in the workspace
- **AND** the groups, rows and controls are built from `v_flex`, `h_flex` and design tokens

#### Scenario: The fixed-height workaround disappears with the widget

- **WHEN** the Settings page lays out
- **THEN** its height is determined by the groups it contains
- **AND** no `SETTINGS_HEIGHT` constant or equivalent fixed page height exists
- **AND** adding or removing a row changes the page's height rather than clipping it or leaving a gap

#### Scenario: Dividers separate rows without bounding the group

- **WHEN** a group body renders two or more rows
- **THEN** each row after the first carries a 1 px top `divider`
- **AND** the first row carries none, so the group body's top edge is a fill boundary and not a line

#### Scenario: A long label shrinks rather than displacing its control

- **WHEN** a row's Primary line is longer than the space left beside its control
- **THEN** the label block shrinks and the text is truncated
- **AND** the row's right-hand control stays fully inside the row

### Requirement: The account group identifies the session and offers the matching action

The group titled `"Аккаунт"` SHALL render one row carrying a 36×36 avatar, a label block and one
right-hand action, in both session states. When the session is authenticated the avatar SHALL be
filled `logo` and carry the account's initials at 13/600, the Primary line SHALL be the account
label the session already exposes, and the action SHALL be a `"Выйти"` button — padding [8,14],
radius 8, 1 px `border-hairline`, label 13/normal — that invokes the existing sign-out command.
When the session is anonymous the avatar SHALL be the bundled placeholder image, the Primary line
SHALL be `"Гость"`, the Secondary line SHALL be `"Гостям доступно 30 секунд трека"`, and the action
SHALL be a `"Войти"` button in the same geometry that invokes the existing sign-in command.

#### Scenario: Signed-in account row

- **WHEN** the session is authenticated and the Settings screen is open
- **THEN** the account row shows the initials avatar filled `logo` and the account label as its Primary line
- **AND** a `"Выйти"` button is present on the right of the row

#### Scenario: Signing out from Settings

- **WHEN** the user activates `"Выйти"`
- **THEN** the existing sign-out command runs
- **AND** the session becomes anonymous
- **AND** the account row re-renders to its guest form without navigating away from Settings

#### Scenario: Guest account row

- **WHEN** the session is anonymous and the Settings screen is open
- **THEN** the account row shows the bundled placeholder avatar, `"Гость"` and `"Гостям доступно 30 секунд трека"`
- **AND** a `"Войти"` button is present on the right of the row
- **AND** activating it starts the existing sign-in flow

#### Scenario: A session that will not survive a restart says so

- **WHEN** the session is authenticated and the token was not persisted
- **THEN** the `"Аккаунт"` group renders a second row stating that the session was not saved and will not be restored
- **AND** that row carries a 1 px top `divider` like any row after the first
- **AND** the row is absent when the token was persisted

### Requirement: The Plus line reports only what the API provides

The account row's Secondary line SHALL be derived from the account fields the API actually returns.
The application SHALL NOT render a subscription expiry date, because `AccountSummary` carries no
expiry field and any date shown would be fabricated. When the account holds Plus the line SHALL
read `"Плюс активен"`; when it does not, the line SHALL read `"Плюс не подключён"`.

#### Scenario: Account with Plus

- **WHEN** the authenticated account reports that it holds Plus
- **THEN** the Secondary line reads `"Плюс активен"`
- **AND** no expiry date appears anywhere on the row

#### Scenario: Account without Plus

- **WHEN** the authenticated account reports that it does not hold Plus
- **THEN** the Secondary line reads `"Плюс не подключён"`

#### Scenario: No date is fabricated

- **WHEN** the account row is rendered in any session state
- **THEN** no literal date string is present in the rendered row
- **AND** the design's drawn line `"Плюс активен до 14 марта"` is not reproduced, because nothing supplies the date

### Requirement: Theme selection is wired to the real theme command

The group titled `"Внешний вид"` SHALL contain a row whose Primary line is `"Тема оформления"` and
whose Secondary line is `"GPUI перерисовывает окно целиком при смене"`, with a segmented control on
the right: an `h_flex` with gap 6 holding `Системная`, `Светлая` and `Тёмная`, each with padding
[7,12] and radius 8. The selected segment SHALL be filled `accent` with a 12/600 label; the idle
segments SHALL be filled `bg-surface` with a 1 px `border-hairline` and a 12/normal label. Selecting
a segment SHALL invoke the theme command defined by `design-tokens-and-theme`; this change SHALL NOT
define its own theme state.

#### Scenario: Selecting a theme mode repaints the window

- **WHEN** the user selects a segment other than the active one
- **THEN** the theme command is invoked with that mode
- **AND** the entire window repaints in the selected theme, not only the Settings screen

#### Scenario: The active mode is the selected segment

- **WHEN** the `"Внешний вид"` group renders
- **THEN** exactly one segment is filled `accent` at 12/600
- **AND** it is the segment matching the currently active theme mode
- **AND** the other two are filled `bg-surface` with a 1 px `border-hairline` at 12/normal

#### Scenario: The theme choice survives a restart

- **WHEN** the user selects a theme mode and then quits and relaunches the app
- **THEN** the app opens in that mode
- **AND** the same segment is selected on the Settings screen

#### Scenario: Selecting the active mode again is not an error

- **WHEN** the user selects the segment that is already active
- **THEN** nothing changes and no error is raised

### Requirement: The language row states the app's one language and changes nothing

The group titled `"Внешний вид"` SHALL contain a row whose Primary line is `"Язык интерфейса"` and
whose right side is the designed select — an `h_flex` with gap 8, padding [8,12], radius 8, filled
`bg-surface` with a 1 px `border-hairline`, holding the value `"Русский"` at 13/normal and a
`chevron-down` icon at 14 in `text-tertiary`. The application ships no localisation layer, so this
control SHALL NOT open a list, SHALL NOT offer an alternative, and SHALL NOT claim that a language
can be selected. The row SHALL state in its Secondary line that Russian is the only language
available.

#### Scenario: The language control is inert

- **WHEN** the user activates the language select
- **THEN** no list, menu or picker opens
- **AND** nothing about the application changes
- **AND** no error is raised

#### Scenario: The row is honest about the single language

- **WHEN** the language row renders
- **THEN** its value reads `"Русский"`
- **AND** its Secondary line states that Russian is the only language available
- **AND** no wording implies that other languages exist or are coming

#### Scenario: The chevron is tinted on its own element

- **WHEN** the `chevron-down` icon renders
- **THEN** the `svg` element itself carries `text-tertiary`
- **AND** the glyph is visible, rather than painting nothing because it inherited no colour

### Requirement: Playback rows record preferences and claim nothing about audio

The group titled `"Воспроизведение"` SHALL contain three toggle rows —
`"Высокое качество звука"` / `"320 kbps, требует Плюс"`, `"Плавный переход между треками"`, and
`"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"` — with a toggle of
38×22 at radius 11 holding a 16×16 knob at radius 8; on, the track is `accent`, the knob is
`#FFFFFF` and the knob sits right; off, the track is `toggle-off` and the knob sits left. The
application has no audio decode or output, so activating a toggle SHALL do exactly one thing:
record a persisted preference. It SHALL NOT start, stop, alter or claim to alter playback. Because
two of the three secondary lines read as promises about playback behaviour, the group SHALL carry
an additional row stating that these settings are recorded and take effect when playback is
implemented, and that row SHALL be removed by the change that adds audio output.

#### Scenario: A toggle records a preference and nothing else

- **WHEN** the user activates any of the three toggles
- **THEN** the corresponding preference is flipped and persisted
- **AND** the toggle's knob moves to the matching side
- **AND** no audio subsystem is invoked, because none exists

#### Scenario: The knob is placed, not animated

- **WHEN** a toggle changes state
- **THEN** the knob is drawn at the opposite edge of its track on the next frame
- **AND** no transition or animation runs between the two positions

#### Scenario: The group discloses that playback is not implemented

- **WHEN** the `"Воспроизведение"` group renders
- **THEN** it contains a row stating that these settings are recorded and take effect when playback is implemented
- **AND** that row carries a 1 px top `divider` like any row after the first
- **AND** it reads as information rather than as a failure

#### Scenario: The disclosure does not outlive its reason

- **WHEN** a later change adds audio decode and output
- **THEN** that change removes the disclosure row
- **AND** the three preferences gain a real consumer

### Requirement: High audio quality is gated on Plus

The `"Высокое качество звука"` row names Plus as its own precondition, so the application SHALL NOT
present it as freely settable to a session that cannot use it. When the session is anonymous the
toggle SHALL be replaced by a `"Войти"` action in the account button's geometry that invokes the
existing sign-in command. When the session is authenticated but the account does not hold Plus, the
toggle SHALL render in its off position and SHALL NOT respond to activation, and the stored
preference SHALL be left unchanged so it still applies if the account later holds Plus.

#### Scenario: Guest sees a route into sign-in

- **WHEN** an anonymous user opens Settings
- **THEN** the `"Высокое качество звука"` row shows a `"Войти"` action in place of its toggle
- **AND** activating it starts the existing sign-in flow
- **AND** the stored preference is neither read nor written

#### Scenario: Authenticated account without Plus

- **WHEN** the account is signed in and does not hold Plus
- **THEN** the toggle renders in its off position
- **AND** activating it changes nothing and raises no error
- **AND** no sign-in route is offered, because signing in is not the resolution

#### Scenario: Account with Plus can set the preference

- **WHEN** the account holds Plus
- **THEN** the toggle reflects the stored preference
- **AND** activating it flips and persists that preference

#### Scenario: Gating re-evaluates on session change

- **WHEN** the session changes while Settings is open
- **THEN** the row re-renders into the form matching the new session
- **AND** no navigation or restart is required

### Requirement: Preferences persist outside the keychain and tolerate a bad store

The application SHALL persist its non-secret preferences — the theme mode and the three playback
preferences — to a plain file in the platform configuration directory, and those values SHALL
survive quitting and relaunching the app. The keychain SHALL NOT be used for preferences; it holds
secrets only. A missing, unreadable, truncated or unparseable store SHALL yield the default
preferences without crashing, without an error dialog and without blocking first paint. No token,
password, authorization header or other credential SHALL be written to the preference store.

#### Scenario: Preferences survive a restart

- **WHEN** the user changes a preference and then quits and relaunches the app
- **THEN** the app starts with that preference in effect
- **AND** the Settings screen shows it as the current value

#### Scenario: Missing store falls back to defaults

- **WHEN** the app launches and no preference file exists
- **THEN** every preference takes its default value
- **AND** the app renders normally with no error shown to the user

#### Scenario: Corrupt store falls back to defaults

- **WHEN** the preference file exists but cannot be parsed
- **THEN** every preference takes its default value
- **AND** the app does not panic and shows no error dialog
- **AND** the corrupt contents are not partially applied

#### Scenario: Failing to save costs the next launch, not this session

- **WHEN** a preference is changed and the file cannot be written
- **THEN** the change still applies for the current run
- **AND** the app does not panic

#### Scenario: The store holds no credential

- **WHEN** the preference file is inspected after signing in and changing every setting
- **THEN** it contains no token, password or authorization header value
- **AND** the OAuth token remains in the OS keychain only

### Requirement: The provisional pickers are removed

The stub pickers this screen and the account menu shared SHALL be deleted, along with every
artefact that existed only to mark them as provisional. The `"Not applied yet."` footer, the
empty appearance and language setters, and the provisional text colour that only that footer used
SHALL NOT remain in the workspace. The account menu's Language and Appearance entries SHALL read
the state this change owns — the fixed language name and the active theme mode's name — rather than
opening a picker that applies nothing.

#### Scenario: The provisional copy is gone

- **WHEN** the workspace is searched for the string `"Not applied yet."`
- **THEN** there are no matches
- **AND** the stub picker module no longer exists

#### Scenario: No empty setter remains

- **WHEN** the Appearance control is activated on the Settings screen
- **THEN** it invokes the real theme command
- **AND** no code path exists in which choosing an appearance discards the choice

#### Scenario: The account menu reads the same state

- **WHEN** the user opens the account menu after changing the theme in Settings
- **THEN** the Appearance entry shows the mode that Settings shows
- **AND** the Language entry shows `"Русский"`
- **AND** neither entry opens a picker that applies nothing

