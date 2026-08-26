## MODIFIED Requirements

### Requirement: Language and Appearance reflect real application state

This requirement replaces *"Language and Appearance are stubs in this change"*, which required that
activating either entry "SHALL NOT change the application's locale or theme" and that the UI
"indicates the setting is not yet applied". Appearance is now functional: `settings-screen` wires it
to the theme command `design-tokens-and-theme` defines, so the entry changes the theme immediately
and the change persists. There is no provisional state left to indicate, and the stub picker that
carried the indication is deleted.

The **Language** and **Appearance** entries SHALL each display the current value of the state they
name, as a trailing value on the entry. The **Appearance** entry SHALL show the active theme mode
and SHALL change the application's theme when a different mode is chosen. The **Language** entry
SHALL show `"Русский"`, and because the application ships no localisation layer it SHALL NOT offer
an alternative and SHALL NOT claim that the language can be changed. Neither entry SHALL open a
picker that applies nothing, and neither SHALL carry a "not yet applied" indication.

#### Scenario: Appearance shows the active theme mode

- **WHEN** the user opens the account popover
- **THEN** the **Appearance** entry shows the name of the currently active theme mode as its trailing value
- **AND** that value matches the mode selected on the Settings screen

#### Scenario: Choosing an appearance applies it

- **WHEN** the user chooses a theme mode from the **Appearance** entry
- **THEN** the application's theme changes to that mode
- **AND** the whole window repaints in it
- **AND** the choice survives quitting and relaunching the app

#### Scenario: Language reports the only language available

- **WHEN** the user opens the account popover
- **THEN** the **Language** entry shows `"Русский"` as its trailing value
- **AND** activating it opens no picker and changes nothing
- **AND** no wording implies that other languages exist or are coming

#### Scenario: No provisional indication remains

- **WHEN** either entry is rendered or activated
- **THEN** no "not yet applied" text, footer or provisional styling is shown
- **AND** no error is raised
