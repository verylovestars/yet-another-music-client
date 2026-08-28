## ADDED Requirements

### Requirement: Real shelf cards draw their own cover art

A shelf card built from a landing entity SHALL draw that entity's cover art inside its cover
square. The card SHALL request the cover through the `cover-art` capability rather than fetching
anything itself, and SHALL pass the entity's `cover_uri` unmodified — Home SHALL NOT build a URL,
substitute the service's size template, or choose a scheme. A card whose entity carries no
`cover_uri`, and a card whose cover has not arrived or has failed, SHALL render the placeholder
fill that every cover square renders today, at the same size and radius.

#### Scenario: A card supplied by the API

- **WHEN** a shelf card is built from a landing entity that carries a `cover_uri`
- **THEN** that cover is requested and drawn inside the card's cover square
- **AND** the image is cropped to fill the square and clipped to its radius
- **AND** Home performs no URL construction of its own

#### Scenario: A card whose cover has not arrived

- **WHEN** a shelf card's cover is still loading, has failed, or was never supplied
- **THEN** the square renders its placeholder fill at the designed size and radius
- **AND** the card's height and the shelf's layout are unchanged

#### Scenario: Designed placeholder cards keep their tints

- **WHEN** the shelf shows the six designed placeholder cards
- **THEN** each renders its designed tint
- **AND** no cover request is issued for any of them

#### Scenario: The hero art is still drawn by the app

- **WHEN** the hero renders
- **THEN** its art is a gradient drawn by the app with a single-colour glyph centred on it
- **AND** the glyph is tinted by the element's own text colour, because an SVG rasterises to an
  alpha mask
- **AND** no image is fetched for it

## REMOVED Requirements

### Requirement: Covers render as flat tints in this change

**Reason**: The requirement existed only to record that nothing in the workspace could load a
remote image. That is no longer true — the `cover-art` capability owns loading, caching and
bounding, and Home is one of its consumers. Keeping a SHALL that forbids fetching a `cover_uri`
would contradict the capability that resolves it.

**Migration**: Replaced by "Real shelf cards draw their own cover art" above, which keeps every
part of the old requirement that is still true: designed placeholder cards render flat tints, the
hero art stays a gradient, and every cover square that has no image renders the same placeholder
fill it renders today.
