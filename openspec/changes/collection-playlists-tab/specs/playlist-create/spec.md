## ADDED Requirements

### Requirement: Creating a playlist asks for a title in a modal dialog

The app SHALL be able to create a playlist for the signed-in account. The request SHALL be preceded by
a modal dialog that asks for the playlist's title and for nothing else, because the app offers no
control for a playlist's description, cover, visibility or contents and SHALL NOT ask for a value it
will not send.

The dialog SHALL render into the window's modal layer above the whole app rather than inside the
screen that opened it, SHALL be captioned `"Новый плейлист"`, and SHALL hold one single-line text
field whose placeholder is `"Название плейлиста"`. Its actions SHALL be a cancel action labelled
`"Отмена"` and a confirm action labelled `"Создать"`. Both actions SHALL be the app's own button
widgets, so the dialog's buttons match every other button in the app.

At most one such dialog SHALL be open at a time. The dialog SHALL be openable only for a signed-in
account; no control that opens it SHALL be rendered while the session is anonymous.

#### Scenario: The dialog's structure

- **WHEN** the user activates a control that creates a playlist
- **THEN** a modal dialog opens above the app captioned `"Новый плейлист"`
- **AND** it holds one single-line text field with the placeholder `"Название плейлиста"`
- **AND** it offers `"Отмена"` and, once a title has been typed, `"Создать"`
- **AND** it asks for no description, cover, visibility or track selection

#### Scenario: The field starts focused and empty

- **WHEN** the dialog opens for the first time
- **THEN** the text field is empty and holds keyboard focus
- **AND** typing goes into the field without a further click
- **AND** the field's state is created when the dialog opens rather than while the app renders

#### Scenario: Only one dialog

- **WHEN** a create control is activated while the dialog is already open
- **THEN** nothing happens: no second dialog opens and the typed title is not disturbed

### Requirement: The confirm action is absent until there is a title to send

The confirm action SHALL be rendered only while the field's value, trimmed of surrounding whitespace,
is non-empty. No dimmed, greyed or otherwise disabled variant of it SHALL be drawn, because a control
that is drawn is a control that works.

Confirming by keyboard SHALL be refused on the same condition: with a blank or whitespace-only title,
the dialog SHALL stay open, SHALL issue no request, and SHALL report no error, because the user has not
yet finished rather than done something wrong.

The title that is sent SHALL be the trimmed value.

#### Scenario: A blank title offers no confirm action

- **WHEN** the dialog is open and the field is empty, or holds only spaces
- **THEN** `"Создать"` is not rendered at all
- **AND** no disabled or greyed variant of it is drawn
- **AND** `"Отмена"` is still rendered

#### Scenario: Typing reveals the confirm action

- **WHEN** the user types a non-blank title
- **THEN** `"Создать"` appears
- **AND** deleting the text back to blank removes it again

#### Scenario: Keyboard confirm on a blank title is inert

- **WHEN** the user presses the confirm key while the title is blank or whitespace-only
- **THEN** the dialog stays open with the field unchanged
- **AND** no request is issued and no failure is reported

#### Scenario: Surrounding whitespace is not part of the name

- **WHEN** the user confirms a title typed with leading or trailing spaces
- **THEN** the trimmed title is what is sent and what the new card shows

### Requirement: Cancelling creates nothing and leaves nothing behind

Cancelling the dialog SHALL close it, SHALL issue no request, and SHALL leave no card, entry or state
behind. Cancelling SHALL be reachable by the cancel action, by the dismiss key, and by activating the
overlay outside the dialog, and all three SHALL behave identically.

#### Scenario: Every way out is the same way out

- **WHEN** the user activates `"Отмена"`, presses the dismiss key, or clicks the overlay outside the dialog
- **THEN** the dialog closes
- **AND** no request is issued
- **AND** no card appears anywhere in the app
- **AND** the screen underneath is exactly as it was

### Requirement: Confirming issues one wrapped request for the signed-in account

Confirming SHALL issue exactly one request, to the wrapped playlist-creation endpoint the vendored
`yandex-music` crate exposes, addressed to the signed-in account's own user id. No endpoint SHALL be
invented and no second request SHALL be issued to read the result back, because the creation response
already carries it.

The request SHALL carry the trimmed title and a visibility of `"public"`, which is the service's own
default; the app SHALL NOT offer a visibility control while it sends a fixed value.

The account SHALL be read before the request, so the user id the endpoint is addressed by is known. If
no account is bound to the session the request SHALL NOT be attempted and SHALL NOT reach the network.

The response SHALL be read through a model in which every field is optional, so a playlist that has no
cover, no description and no tracks — which every newly created playlist is — does not fail to decode.
An entry whose owner or kind cannot be read SHALL be treated as a failure rather than rendered as a
card that cannot be opened.

#### Scenario: One request, one playlist

- **WHEN** the user confirms the title `"Вечер"`
- **THEN** exactly one creation request is issued for the signed-in account's user id, carrying `"Вечер"` and `"public"`
- **AND** no second request is issued to re-read the account's playlists
- **AND** the endpoint is one the vendored crate exposes

#### Scenario: A newly created playlist decodes

- **WHEN** the response describes a playlist with no cover, no description and no tracks
- **THEN** it decodes into the app's summary with its owner, kind and title
- **AND** the absent fields are absent rather than fatal

#### Scenario: No account, no request

- **WHEN** creation is somehow reached with no account bound to the session
- **THEN** no request reaches the network
- **AND** the app reports the failure as a state rather than panicking

### Requirement: A confirmed playlist appears as a provisional card before the service answers

Confirming SHALL close the dialog immediately and SHALL place a card for the new playlist at the head
of the account's own playlists in the same frame, before the request resolves. That card SHALL carry
the typed title, SHALL be drawn in the app's existing provisional treatment — deliberate information,
never a fault — and SHALL NOT be activatable, because a playlist the service has not confirmed has no
identity to open.

When the request succeeds, the provisional card SHALL be replaced **in place**, at the same position,
by the real playlist: its owner, kind, title and cover. It SHALL then be activatable like any other
playlist card. No spinner, progress bar or "creating…" caption SHALL be drawn on it.

Two creations in flight at once SHALL resolve to their own cards and SHALL NOT resolve into each
other's.

#### Scenario: The card appears with the dialog closing

- **WHEN** the user confirms a title
- **THEN** the dialog closes and a provisional card carrying that title is the first of the account's own playlists in the same frame
- **AND** it is drawn in the provisional treatment, with no pointer cursor and no hover fill
- **AND** clicking it navigates nowhere and issues no request
- **AND** no spinner or progress caption is drawn on it

#### Scenario: Success replaces it in place

- **WHEN** the creation request succeeds
- **THEN** the provisional card becomes the real playlist at the same position, carrying the owner and kind the service returned
- **AND** it becomes activatable and opens that playlist
- **AND** the grid does not reorder and no other card moves

#### Scenario: Concurrent creations do not cross

- **WHEN** two creations are confirmed before either resolves
- **THEN** each response resolves the card it belongs to
- **AND** neither title is shown on the other's card

### Requirement: A failed creation removes the card, says so, and keeps the typed title

When the creation request fails for any reason, the provisional card SHALL be removed, so the app never
shows a playlist that does not exist. The failure SHALL be reported as the single line
`"Не удалось создать плейлист"` on the surface that opened the dialog, SHALL leave the rest of the
screen usable, and SHALL be recorded as a state rather than raised as a panic.

The title the user typed SHALL be kept, and SHALL be the dialog's initial value the next time it is
opened, so a retry does not require retyping it. Opening the dialog after a success SHALL start empty
instead.

The failure SHALL NOT be reported as an empty collection, and no retry SHALL be issued automatically.

#### Scenario: The card goes and the line appears

- **WHEN** the creation request fails
- **THEN** the provisional card is removed from the grid
- **AND** `"Не удалось создать плейлист"` is shown on the surface that opened the dialog
- **AND** the rest of the screen stays usable and nothing panics
- **AND** nothing states or implies that the account has no playlists

#### Scenario: The typed title survives for a retry

- **WHEN** the user opens the dialog again after a failure
- **THEN** the field already holds the title that failed, and the confirm action is present
- **AND** confirming issues a fresh request
- **AND** after a success, the next opening of the dialog starts with an empty field

#### Scenario: Nothing retries by itself

- **WHEN** a creation has failed
- **THEN** no request is re-issued without the user confirming again
- **AND** the notice clears on the next successful action rather than persisting across the session

### Requirement: Creation state is dropped when the account goes away

A provisional card, a kept title and any in-flight creation SHALL be dropped when the session returns
to anonymous, together with the rest of the account's content. An in-flight response arriving after
that SHALL change nothing on screen and SHALL NOT re-create the card.

#### Scenario: Signing out during a creation

- **WHEN** the session returns to `Anonymous` while a creation is in flight
- **THEN** the provisional card is gone on the same frame, with the rest of the account's content
- **AND** a later response for it renders no card and reports no failure
- **AND** no further request is issued for the previous account
