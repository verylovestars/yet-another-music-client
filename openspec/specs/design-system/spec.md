# design-system Specification

## Purpose
TBD - created by archiving change design-tokens-and-theme. Update Purpose after archive.
## Requirements
### Requirement: Every value the design names has a token, and consumers use it

The design system SHALL provide a named token for every colour, radius and spacing value that
`design/ym-app-design.md` §1 names as a token. A surface SHALL render a value by its token name, and
SHALL NOT restate a literal that a token already names. The design also records four values as
deliberately not tokens — `#FFFFFF26`, `#FFFFFF1F`, `#1A1A1ACC` and the hero-art gradient
`#FFD02B → #FFEFA8` at 135°. Those SHALL remain untokenised, and a surface that needs one SHALL cite
the design section it comes from.

#### Scenario: A surface needs a colour the design tokenises

- **WHEN** a surface renders a colour that appears in the design's token table
- **THEN** it reads that token by name
- **AND** the literal hex does not appear at the call site

#### Scenario: A surface needs one of the four documented literals

- **WHEN** a surface renders `#FFFFFF26`, `#FFFFFF1F`, `#1A1A1ACC` or the hero-art gradient
- **THEN** the value is written at the one call site that draws it
- **AND** it is not promoted to a token
- **AND** the call site records which design section the value comes from

#### Scenario: A value the design never names

- **WHEN** a surface needs a value that the design neither tokenises nor lists as a literal
- **THEN** this is a gap in the design, raised against the design system
- **AND** it is not resolved by inventing a local constant beside the surface

### Requirement: Every themed token resolves to one value per appearance

The token set SHALL carry a light value and a dark value for each themed token, and one value for
each theme-independent token — `text-on-dark`, `text-on-dark-dim`, `accent`, `logo`, `like-active`
and `transparent`. A consumer SHALL read a single resolved value and SHALL NOT be required to know
whether the token it reads is themed. A theme-independent token SHALL be justified by rendering on
surfaces from both appearances, not by convenience: `like-active` `#E5342A` is one value because the
liked heart is drawn on light surfaces, on dark surfaces and on the player bar, and clears 3:1
against every one of them.

Everything else in this requirement is unchanged: themed tokens still carry two values, a
theme-independent token still needs no branch at its call site, and a themed token defined with a
light value only is still incomplete.

#### Scenario: Reading a themed token

- **WHEN** a surface reads `bg-surface` while the resolved appearance is dark
- **THEN** it receives `#1C1B19`
- **AND** the same read while the resolved appearance is light receives `#FFFFFF`
- **AND** the call site is identical in both cases

#### Scenario: Reading a theme-independent token

- **WHEN** a surface reads `accent` in either appearance
- **THEN** it receives `#FED42B`
- **AND** no branch on the appearance was needed to get it

#### Scenario: The liked colour is one value on every surface

- **WHEN** a surface reads `like-active` in either appearance
- **THEN** it receives `#E5342A`
- **AND** the same value is used on `bg-surface`, on `bg-sunken` and on `bg-player`
- **AND** it is distinct from `accent`, so the liked state cannot be confused with the transport or
  active-element colour

#### Scenario: A token with no dark value is incomplete

- **WHEN** a themed token is defined with a light value only
- **THEN** the token set is incomplete
- **AND** falling back to the light value in dark is a defect, not a default

### Requirement: Three theme modes resolve to two appearances, and the system mode follows the OS

The app SHALL offer exactly three user-facing theme modes, named **Системная**, **Светлая** and
**Тёмная**. Each SHALL resolve to exactly one of two appearances, light or dark. **Системная**
SHALL resolve from the operating system's window appearance and SHALL re-resolve whenever that
appearance changes while the app is running, with no restart and no user action.

#### Scenario: Explicit mode ignores the system

- **WHEN** the mode is **Светлая** and the operating system is set to dark
- **THEN** the app resolves to the light appearance
- **AND** a later change of the system appearance does not change what the app renders

#### Scenario: System mode resolves at launch

- **WHEN** the app launches with the mode **Системная**
- **THEN** the appearance it resolves matches the operating system's current appearance
- **AND** the first frame is already painted in that appearance

#### Scenario: System appearance changes while the app runs

- **WHEN** the mode is **Системная** and the operating system switches from light to dark
- **THEN** the app re-resolves to the dark appearance
- **AND** every surface repaints in the new appearance
- **AND** neither a restart nor a window reopen is required

#### Scenario: Switching back to the system mode

- **WHEN** the mode changes from **Светлая** to **Системная**
- **THEN** the app resolves to whatever the operating system's appearance is at that moment
- **AND** the resolution is correct even though the system appearance changed while the mode was **Светлая**

#### Scenario: The system reports a vibrant appearance

- **WHEN** the operating system reports a vibrant light or vibrant dark window appearance
- **THEN** it resolves to light or dark respectively
- **AND** no third appearance exists to resolve to

### Requirement: The theme changes through a named command, and the window repaints whole

The active theme SHALL be observable application state, changed only by a named command that
requests a redraw in the same call. A change SHALL repaint the window's view tree in one pass, with
no transition and no partially repainted frame. `render` SHALL NOT change the theme.

#### Scenario: A control changes the mode

- **WHEN** a control offers the user a theme mode and the user selects it
- **THEN** the control invokes the named theme command
- **AND** the control does not assign the mode itself
- **AND** the app repaints in the newly resolved appearance

#### Scenario: The whole window repaints

- **WHEN** the resolved appearance changes
- **THEN** every surface in the window repaints in one pass
- **AND** no surface is left painted in the previous appearance
- **AND** the change is not animated or staged

#### Scenario: A change that resolves to the same appearance

- **WHEN** the mode changes but resolves to the appearance already in effect
- **THEN** the user-facing mode is still recorded as changed
- **AND** nothing on screen differs afterwards

#### Scenario: The theme is never changed during a draw

- **WHEN** a surface renders
- **THEN** it reads the resolved tokens
- **AND** it neither changes the mode nor triggers resolution
- **AND** a redraw requested mid-draw is understood to be discarded

### Requirement: Shared widgets read tokens without depending on a ViewModel

`packages/ui` SHALL contain the token vocabulary and stateless widgets that read it. It SHALL NOT
import, reference or accept a ViewModel. Widgets SHALL obtain resolved tokens from the context they
already receive when rendering, and SHALL NOT receive them as a builder argument threaded from the
root. The resolved token snapshot SHALL be written only by the theme command that requests the
redraw, because a value read but not tracked cannot repaint on its own.

#### Scenario: A widget renders a themed surface

- **WHEN** a widget in `packages/ui` renders a themed colour
- **THEN** it reads the resolved token from its render context
- **AND** it holds no ViewModel and takes no theme argument in its builder API

#### Scenario: The resolved snapshot is written outside a command

- **WHEN** the resolved token snapshot is written by anything other than the theme command
- **THEN** the values change with no redraw requested
- **AND** this is a defect, because nothing repaints and nothing reports it

#### Scenario: Widgets repaint on a theme change

- **WHEN** the theme command resolves a new appearance and requests a redraw
- **THEN** widgets in `packages/ui` render with the new values on the next frame
- **AND** no widget registered its own observation to achieve it

### Requirement: Numeric tokens are the design's whole pixel values

Radius and spacing tokens SHALL carry exactly the values the design gives — `radius-s` 6,
`radius-m` 8, `radius-l` 12, `radius-xl` 14, and `space-xs` 7, `space-s` 10, `space-m` 14,
`space-l` 21, `space-xl` 28. No radius or spacing token SHALL carry a fractional pixel value.

#### Scenario: The token set after this change

- **WHEN** the radius and spacing tokens are read
- **THEN** each value is one of the design's whole pixel numbers
- **AND** no value derived from a 14px rem base remains

#### Scenario: A surface needs a size between two tokens

- **WHEN** a surface needs a spacing value that no token carries
- **THEN** it uses the design's value for that surface directly
- **AND** it does not introduce a fractional token to sit between two whole ones

### Requirement: One bundled family and one named type scale

The app SHALL render all text in Inter, bundled with the app and resolved through the app's own
asset source rather than assumed present on the machine. A failure to load the bundled family SHALL
be surfaced rather than silently substituted. Every text size, weight and line-height SHALL come
from a named scale entry covering the design's roles: 26/700, 18/700, 15/700, 13/600, 13/500,
13/normal, 12/600, 12/normal and 11/normal, plus the avatar initials at 12/600 and 13/600.

#### Scenario: Text renders in the bundled family

- **WHEN** any text renders
- **THEN** it renders in Inter
- **AND** the font came from the app's bundled assets, not from an installed system font

#### Scenario: The bundled family fails to load

- **WHEN** loading the bundled font files fails at startup
- **THEN** the failure is reported
- **AND** it is not swallowed into a silent fallback that leaves the app looking merely wrong

#### Scenario: A surface sets a text size

- **WHEN** a surface renders text
- **THEN** its size, weight and line-height come from one named scale entry
- **AND** no numeric font size is written at the call site

#### Scenario: A weight the scale does not carry

- **WHEN** a surface needs a size and weight combination the scale does not carry
- **THEN** the scale is extended from the design
- **AND** the combination is not typed inline at that one call site

### Requirement: Every icon the design names resolves to exactly one embedded file

Each glyph the design names SHALL exist as its own embedded file, be addressable by a single name,
and be proven to resolve. A glyph SHALL NOT be reachable under two names, and a name SHALL NOT
resolve to a file that is absent. The design's name SHALL be the name used. Where two glyphs are the
two states of one control, the design SHALL name both, and the second SHALL be derived from the
first by the icon extraction step rather than drawn independently, so the two silhouettes cannot
drift apart.

Everything else in this requirement is unchanged: one file per glyph, one name per glyph, a name
that resolves to nothing fails the resolution check, and a file no name reaches is dead.

#### Scenario: A named icon is requested

- **WHEN** a surface requests any icon the design names
- **THEN** the request resolves to an embedded file
- **AND** that file is the only file for that glyph

#### Scenario: The design renames a glyph the app already has

- **WHEN** the design names a glyph the app already ships under a different name
- **THEN** the glyph is reachable under the design's name only
- **AND** the previous name resolves to nothing, because it no longer exists

#### Scenario: A glyph is added without a file

- **WHEN** a name is added to the icon set with no embedded file behind it
- **THEN** the icon resolution check fails
- **AND** the failure is caught before the app is run, because a missing asset paints nothing at all

#### Scenario: A file no name reaches

- **WHEN** an embedded icon file has no name that resolves to it
- **THEN** it is dead and is removed by the change that removed its last reference

#### Scenario: A filled state is derived from its outlined glyph

- **WHEN** `heart-filled` is produced
- **THEN** it is generated by the icon extraction step from `heart`'s own outer contour, with the
  inner cut dropped
- **AND** it is a separate embedded file under its own name, not an alias of `heart`
- **AND** a check fails if the two files' outer contours stop matching

### Requirement: A glyph takes its colour from the element, not from the file

Icons are rasterised to an alpha mask, so colour inside a file is discarded and the element's own
text colour tints the result. One file per glyph SHALL therefore serve both appearances, and every
element that draws a glyph SHALL set its own colour from a token.

#### Scenario: The same file in both appearances

- **WHEN** a glyph is drawn in the light appearance and again in the dark appearance
- **THEN** both draw the same file
- **AND** the visible colour differs because the token behind the element's text colour differs
- **AND** no light or dark variant of the file exists

#### Scenario: An element draws a glyph without setting a colour

- **WHEN** an element draws a glyph and sets no text colour on itself
- **THEN** nothing is painted
- **AND** this is a defect that the icon resolution check cannot catch, because the file resolves fine

#### Scenario: Colour inside the file is irrelevant

- **WHEN** an icon file carries a fill colour of its own
- **THEN** that colour has no effect on what is painted
- **AND** the token at the call site is the only thing that decides the glyph's colour

