## MODIFIED Requirements

### Requirement: Language and Appearance are stubs in this change

The **Language** and **Appearance** entries SHALL render and respond to activation, but SHALL NOT
change the application's locale or theme until a later change wires them. Activating either SHALL
produce a visible, non-error response that communicates the setting is not yet applied.

The Appearance stub SHALL offer exactly the theme modes the app can deliver, named as the design
names them — **Системная**, **Светлая** and **Тёмная**. It SHALL NOT offer a mode the theme system
cannot resolve, and it SHALL NOT withhold a mode the theme system does resolve. The earlier reason
for listing only two options — that no follow-the-system mode existed — no longer holds, so the
stub's list is now three.

#### Scenario: Activating the Language picker

- **WHEN** the user activates **Language**
- **THEN** a picker surface opens listing selectable options
- **AND** choosing an option does not change the application's locale
- **AND** no error is raised

#### Scenario: Activating the Appearance picker

- **WHEN** the user activates **Appearance**
- **THEN** a picker surface opens listing exactly **Системная**, **Светлая** and **Тёмная**
- **AND** choosing an option does not change the application's theme
- **AND** no error is raised

#### Scenario: The stub lists only deliverable modes

- **WHEN** the Appearance stub is open
- **THEN** every mode it lists is one the theme system can resolve to an appearance
- **AND** no mode the theme system resolves is missing from the list

#### Scenario: Stubs are visibly provisional

- **WHEN** either stub picker is open
- **THEN** the UI indicates the setting is not yet applied
- **AND** the indication does not read as a failure
- **AND** the indication is rendered in the supporting-copy colour rather than a warning colour
