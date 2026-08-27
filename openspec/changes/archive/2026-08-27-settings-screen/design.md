## Context

`packages/desktop/src/views/settings.rs` today is:

```
PageContainer
├─ PageContent[ div().w_full().h(SETTINGS_HEIGHT)  →  gpui_component::setting::Settings ]
└─ PageHeader(Text) "Settings"
```

One `SettingPage::new("General")` holding three `SettingGroup`s — Appearance, Language, Account.
Appearance and Language are `SettingField::dropdown`s whose getters return the constants `"light"`
and `"en"` and whose setters are `|_, _| {}`. Account is a `SettingItem::render` printing one of
three English status strings. `SETTINGS_HEIGHT = px(460.)` exists because the widget lays its
sidebar and content pane out against its own height, and an auto height collapses both.

Facts this design rests on, each verified in the tree:

- `gpui_component::setting` is imported in exactly one file — `views/settings.rs`. Nothing else in
  the workspace uses it. The rest of `gpui-component` is used everywhere and stays.
- `gpui_component::switch::Switch` exists (`switch.rs`). At `Size::Medium` its bar is **36×20** with
  a **16** knob; its colours come from `cx.theme().primary`, `cx.theme().switch` and
  `cx.theme().switch_thumb`; and when `checked` changes it runs a **150 ms** `with_animation`
  translation of the knob.
- `ymapi::AccountSummary` is `{ display_name, login, has_plus, service_available }`. There is no
  expiry, no tier name, no renewal date. The design's `"Плюс активен до 14 марта"` has no source.
- `SessionVm` already exposes `is_authenticated()`, `is_persisted()`, `account_label()`,
  `sign_out(cx)` and `sign_in(cx)`, and is reached through a global that wraps the entity.
- The only thing this app persists across launches is the OAuth token, through `ymapi::TokenStore`
  (the `keyring` crate). There is no preference store of any kind.
- `theme::text_provisional()` has exactly one caller: the `"Not applied yet."` footer in
  `stub_picker.rs`.
- `serde`, `serde_json` and `dirs` all already appear in `Cargo.lock` as transitive dependencies.
- `packages/desktop/src/headless.rs` runs `#[gpui::test]` cases on `TestAppContext` with a
  repaint-counting `Probe`, which is how "a command notified and the screen would repaint" is
  asserted without a display.

## Goals / Non-Goals

**Goals:**

- Settings drawn exactly as `design/ym-app-design.md` §6 draws it, out of our own primitives and
  our own tokens, with no third-party layout surface and no magic height.
- One control on this screen that genuinely works end to end: the theme. Pick a mode, the window
  repaints in it, quit, relaunch, it is still that mode.
- Somewhere for non-secret preferences to live that is not the keychain, that tolerates being
  absent or corrupt, and that never holds a credential.
- Honesty as a hard constraint: no control on this screen may imply an effect the app cannot
  produce. The playback toggles record preferences; the Language row reports one language; the Plus
  line states only what the API returned.
- The account group keeps every fact the current English status line carried, including the one
  about the keychain being unavailable.

**Non-Goals:**

- Audio decode, output or background playback. Nothing on this screen starts, stops or shapes
  audio, because there is no decoder to shape.
- An i18n layer. There is no `set_locale` call, no message catalogue and no second locale. Copy is
  Russian literals, verbatim from the design.
- The header row above the page, the nav rail beside it, the player bar below it, or the account
  popover's layout. Siblings own all four.
- Purchasing, upgrading or querying a Plus subscription. `has_plus` is read; nothing acts on it
  beyond gating one row.
- Syncing preferences between devices, or reading them from anywhere but the local file.

## Decisions

### Build the page from `v_flex`/`h_flex` and tokens; drop `gpui_component::setting`

The design's Settings screen is a scroll area of three groups, each a titled card of rows. That is
`v_flex gap 8` → title → `v_flex radius 12 bg-sunken clip` → rows. Nothing about it needs a
sidebar, a page abstraction, a field abstraction or a getter/setter protocol. Building it directly
means the page measures itself from its content, which is the whole reason `SETTINGS_HEIGHT`
disappears rather than being replaced by a different number.

*Alternative considered — keep the widget and restyle it.* Its `SettingPage` renders a sidebar we
do not want and its `SettingItem` owns the row's internal layout, which is precisely what §6
specifies down to the pixel. We would be overriding more than we kept.

*Alternative considered — keep the widget and give `SETTINGS_HEIGHT` a larger value.* This is the
status quo's bug, not its fix. The number is unrelated to the content, so any value is wrong for
some session state — the account group alone varies between one and two rows.

### Preferences live in a JSON file in the platform configuration directory

A single file, `preferences.json`, under the app's directory in `dirs::config_dir()` — on macOS
`~/Library/Application Support/<app>/preferences.json`. Contents are a `serde`-derived struct in
`packages/desktop/src/model/preferences.rs`: theme mode plus the three playback booleans. Loading
is `read → parse → validate`, and **every** failure at every step yields `Preferences::default()`;
the file is not a source of truth strong enough to justify a crash. Saving is best-effort, exactly
as `TokenStore::save` already is: a preference that fails to persist costs the next launch, not
this session.

Both the file read and the file write are blocking, so both go through
`cx.background_executor().spawn(..)` and come back through a foreground task, following the pattern
`SessionVm::restore` already establishes for the keychain.

*Alternative considered — the OS keychain.* Rejected on purpose, and the spec forbids it. The
keychain is for secrets. Putting "the user prefers dark mode" behind a credential prompt is both a
usability defect and a category error, and it would mean a preference read could raise an OS
authorisation dialog at startup.

*Alternative considered — a GPUI `Global` and no file at all.* That is what "the choice survives a
restart" rules out. It is also the shape the theme stub has today, which is why nothing sticks.

*Alternative considered — `gpui-component`'s own theme persistence.* It has none: `Theme::change`
sets the active theme for the running process and stops there. There is nothing to delegate to.

*Alternative considered — TOML or an embedded database.* TOML costs a dependency we do not
otherwise have; `serde_json` is already in the graph. A database is absurd for four values.

### The Plus line states `has_plus`, with no date

The design's `"Плюс активен до 14 марта"` cannot be produced. `AccountSummary` has `has_plus: bool`
and nothing else about the subscription, so the date would have to be fabricated — and a fabricated
date on a paid subscription is the worst possible thing to invent, because a user will act on it.

The Secondary line therefore says `"Плюс активен"` when `has_plus` is true and
`"Плюс не подключён"` when it is false. Both are new strings, not drawn by the design; the first is
the design's own line with the unavailable clause removed, the second is its negation. Recording
them here because they are the only Settings copy in this change that the design does not supply.

*Alternative considered — render `"Плюс активен до 14 марта"` verbatim.* Copy in this project is
authoritative, but this string is not copy — it is data with a literal baked in. Shipping a fixed
March date to every user is a lie the design never intended to make.

*Alternative considered — omit the Secondary line when signed in.* The label block's Secondary line
is explicitly optional in §6, so this is structurally legal. Rejected because the Plus state is the
one fact about the account the design chose to surface, and `has_plus` gives us most of it.

*Alternative considered — show the login (`a.kovaleva@yandex.ru`) instead.* That is a real field,
and §7 uses it in the popover. Rejected here because the popover already shows it and the Settings
row would then duplicate the popover instead of adding the Plus fact.

### The guest variant of the account row uses the design's own guest vocabulary

§6 draws only the signed-in row. For a guest the row keeps its geometry — 36×36 avatar, label
block, right-hand action — and becomes: the bundled `images/default-avatar.webp` placeholder in
place of initials (the same fallback `app-shell-redesign` gives the rail avatar), Primary
`"Гость"`, Secondary `"Гостям доступно 30 секунд трека"` — verbatim from §8's guest player-bar
state — and a `"Войти"` button in the `"Выйти"` button's geometry, wired to `SessionVm::sign_in`.

This also discharges `guest-mode`'s requirement that *"Every surface that is degraded because the
session is `Anonymous` SHALL offer a way to reach sign-in from that surface."*

*Alternative considered — hide the `Аккаунт` group when anonymous.* Rejected: it removes the only
route into sign-in on this screen and makes the page's shape depend on session state for no reason.

*Alternative considered — reuse the existing English `"Please sign in in account"`.* Rejected: the
design's copy is Russian throughout and mixing the two on one screen is worse than one new string.

### The keychain-unavailable notice becomes a conditional second row

Today's English status line carries three facts: signed in or not, who, and whether the keychain
took the token. The third fact matters — `account-session` requires that the user is told the
session will not survive a restart — and the new one-row design has nowhere to put it without
overloading the Plus line.

§6 already gives us the mechanism: a group body is a list of rows, and every row after the first
carries a 1 px top `divider`. So when the session is authenticated and `is_persisted()` is false,
the `Аккаунт` group renders a **second** row with a label block and no right-hand control, saying
that the session was not saved and why. When persistence succeeded, the group is one row, exactly
as drawn.

*Alternative considered — drop the notice.* Rejected: it regresses a requirement in an archived
spec, and this screen is the only place it is currently stated.

*Alternative considered — put it in the Plus line.* Rejected: two unrelated facts in one 12 px
line, and the Plus fact would vanish precisely when something already went wrong.

### The three playback toggles record preferences and say so out loud

There is no decoder, no output device and no background audio. A toggle that claims otherwise is
worse than no toggle. So each of the three rows does exactly one thing: it flips a boolean in the
preference store, which persists, and which nothing reads yet.

Two of the designed secondary lines are functional promises —
`"320 kbps, требует Плюс"` and `"Окно можно закрыть, воспроизведение не прервётся"` — and the app
cannot keep either today. The copy is rendered verbatim, because the design's copy is authoritative
and rewriting it would put this change in the business of redesigning. Instead the group gains one
extra row, structurally identical to the others but with only a Secondary line and no control,
stating that these settings are recorded and take effect when playback is implemented. The
requirement that adds it also requires it to be removed by the change that adds audio output, so it
cannot quietly outlive its reason.

*Alternative considered — omit the `Воспроизведение` group until audio exists.* Rejected: it is a
third of the designed screen, and the preferences are real even if their consumer is not. A user
who sets them once will not have to set them again.

*Alternative considered — render the toggles disabled or greyed.* Rejected: a disabled control
reads as broken or as "not for you", and the archived `guest-mode-and-auth` work already learned
this — its own risk register says *"Stub pickers can read as broken."* These toggles are not
broken; they do exactly what they say.

*Alternative considered — render them with no disclosure at all.* Rejected: that is the
`"Продолжать в фоне"` row promising the window can be closed. It cannot; closing it quits the app.

### The high-quality row is gated differently for a guest than for a free account

`"Высокое качество звука"` / `"320 kbps, требует Плюс"` names its own precondition. Two failure
modes, two different resolutions:

- **Anonymous.** Signing in *is* the resolution, and `guest-mode` requires the route to be offered.
  The toggle is replaced by a `"Войти"` action in the same geometry as the account row's, wired to
  the same `sign_in` command. The stored preference is not read and not written.
- **Authenticated without Plus.** Signing in is not the resolution and buying Plus is not something
  this app can do. The toggle renders in its off position and does not respond to activation. The
  stored value is left untouched, so if the account later holds Plus the user's preference is still
  there.

The stored default stays `true`, as the design draws it. The rendered position while gated is off,
because a control cannot show "on" for something that is not available.

*Alternative considered — hide the row unless the account holds Plus.* Rejected: it hides the
existence of the capability from exactly the users who would want to know about it, and it makes
the group's row count — and therefore its divider pattern — depend on the subscription tier.

*Alternative considered — let anyone toggle it freely.* Rejected: it stores a preference the
account is not entitled to and implies an entitlement it does not have.

### The language row is inert, and honest about why

There is no i18n layer. `"Русский"` is not a selection among alternatives, it is a statement of
what the app is. The row therefore renders the designed select exactly — value `"Русский"` plus a
`chevron-down` — and does nothing when activated: it opens no list, it has no click handler, and it
carries no element id. Its optional Secondary line (§6 allows one) says that only Russian is
available.

*Alternative considered — a dropdown with one item.* Rejected: a menu that offers exactly one
choice is theatre, and it costs a popup layer on a page that otherwise needs none.

*Alternative considered — keep the two-locale stub (`en` / `ru`) and call `set_locale`.*
`gpui_component::set_locale` exists and wraps `rust_i18n::set_locale`, so this compiles. Rejected
because the app has no message catalogue: setting the locale would change nothing visible while
looking like it should, which is a worse stub than the honest one.

*Alternative considered — remove the row entirely.* Rejected: §6 draws it, and a user looking for
"can I change the language" deserves an answer rather than an absence.

### The toggle is hand-built, not `gpui_component::switch::Switch`

Three concrete mismatches, all verified against `switch.rs`:

1. **Geometry.** `Size::Medium` is 36×20; the design is 38×22. `Size::Small` is 28×16. Neither is
   the designed size and `Sizable` offers no custom value.
2. **Colour.** It reads `cx.theme().primary`, `cx.theme().switch` and `cx.theme().switch_thumb` —
   the `gpui-component` palette, not our tokens. The design specifies `accent`, `toggle-off` and
   `#FFFFFF`, all of which come from `design-tokens-and-theme`.
3. **Motion.** On a checked change it runs a 150 ms `with_animation` slide of the knob. §9 is
   explicit: *"No transitions or animations: `MOTION_INTENSITY 2`, hover and active states only."*

The replacement is two nested `div`s: a 38×22 track at radius 11 filled `accent` or `toggle-off`,
`items_center` with `justify_end` or `justify_start`, holding a 16×16 knob at radius 8. The knob is
placed, not animated. This is the same shape the design's own note describes for the progress bar —
*"an `h_flex` of `flex_1` with a filled `div` inside. Needs neither z-index nor sticky."*

*Alternative considered — use `Switch` and accept the differences.* Rejected on the third point
alone: an animation on this screen would be the only one in the app.

### The theme's persisted value goes in this change's store, written through the sibling's command

`design-tokens-and-theme` owns the theme state, the three modes and the command that changes them.
This change owns the file those modes are written to. The segmented control calls the sibling's
command; the command's persistence lands in the one preferences file, not a second one. If the
sibling ships its own storage first, this change adopts it rather than adding a parallel store —
there must be exactly one file, or a user who changes the theme from the account menu and a
playback toggle from Settings ends up with two files that can disagree.

*Alternative considered — a separate theme file owned by the sibling.* Rejected: two files, two
load paths, two corruption stories, and no benefit.

### The account menu's Language and Appearance entries read this state

`stub_picker.rs` is deleted, so `AccountMenu` loses `StubPicker`, `appearance_options()` and
`language_options()`. §7 already draws what replaces them: menu items with a trailing value —
`globe` `"Язык"` → `"Русский"`, `sun-moon` `"Оформление"` → `"Системное"`. Those trailing values
are exactly the state this change owns: the fixed language name, and the active theme mode's name.
This change re-points the two entries to read them and stops the pickers opening;
`account-menu-redesign` owns the entries' final appearance, icons and layout.

## GPUI constraints that shape this design

- **No z-index.** Later siblings paint over earlier ones. This screen deliberately mounts nothing
  that overlays anything — no dropdown, no popup, no tooltip — so it introduces no paint-order
  question at all. That is one more reason the language select does not open a list: a list would
  have to render through the `Root` overlay layer, which is machinery this page otherwise avoids.
- **No `position: sticky`.** Group titles scroll with their groups. The page's fixed header is
  `page-header-and-search`'s concern; this change stops passing `PageContent::is_scrolled` into it
  and lets that sibling delete the mechanism.
- **No backdrop filter.** Every group body is a flat `bg-sunken` fill. Depth on this screen comes
  from exactly two things: the `bg-sunken` card against `bg-surface`, and the 1 px `divider`
  between rows. Nothing is blurred and nothing is translucent.
- **`svg()` rasterises to an alpha mask** tinted by the element's own computed `text_color`; colour
  in the file is discarded and an `svg` with no `text_color` **set on itself** paints nothing. The
  `chevron-down` in the language select must carry `text-tertiary` on the `svg` element, not on an
  ancestor.
- **No transitions.** The toggle knob is drawn at the left or the right edge of its track. It does
  not travel between them.
- **A flex child that must shrink needs `min_w_0`.** The account row's label block holds a
  user-supplied `display_name`. Without `min_w_0` a long name pushes the `"Выйти"` button out of the
  row instead of ellipsising.
- **Borders occupy layout space.** The 1 px top `divider` on rows after the first adds to the row's
  height, so it is applied as a border on the row rather than as a separate 1 px child, and the
  first row must not carry it — otherwise the group body's top edge gains a line the design does
  not draw.
- **Reading an entity in `render` is the subscription.** The page reads `SessionVm` and the
  preferences ViewModel during `render`, which is what makes signing out or flipping a toggle
  repaint it. No explicit observation is registered for redraw. The theme, if it is reached through
  a bare global rather than a global wrapping an entity, is *not* auto-tracked — that distinction
  belongs to `design-tokens-and-theme`, and this page consumes whatever it provides.
- **Mutation without `cx.notify()` is silent.** Every preference command notifies inside the
  ViewModel method that mutates, per `app-state`. The view never assigns to a ViewModel field and
  never notifies on its behalf.

## Risks / Trade-offs

- **A preference file is a new failure surface** — unreadable, unwritable, truncated, hand-edited,
  or written by an older version of the app. Mitigated by making every failure path yield defaults
  and by making saves best-effort. The spec requires it, and a headless test asserts it against a
  deliberately corrupt file.
- **Preferences that nothing reads can rot.** Three of the four values have no consumer until audio
  lands, so a rename or a semantic drift would go unnoticed. Mitigated by keeping the model type
  framework-free and unit-tested, and by requiring the disclosure row to be removed by the audio
  change — which forces that change to look at these fields.
- **The disclosure row is extra copy the design does not draw.** It makes the
  `Воспроизведение` group four rows instead of three, which is a visible deviation. Accepted: the
  alternative is two rows that state things about the app that are not true.
- **`"Плюс активен"` is our sentence, not the designer's.** If the design is ever re-extracted, this
  line will not match `ym-app-design.pen`. Recorded here and in the spec so the difference is
  deliberate rather than drift.
- **Gating the quality row on `has_plus` trusts one boolean.** If `AccountSummary.has_plus` is
  stale or wrong, a Plus user sees a locked row. Mitigated by the row re-rendering on session
  change, so a refreshed account status unlocks it without a restart.
- **Deleting `stub_picker.rs` breaks `AccountMenu` until it is re-pointed.** Both files change in
  this change, so the tree never compiles half-migrated — but it does mean this change touches a
  file `account-menu-redesign` also rewrites. Reconciled by scope: this change edits only what the
  two entries *read*.
- **Three of the four preference values default to the design's drawn state** (quality on,
  crossfade off, background on). Those defaults were chosen by a mock-up, not by a product
  decision, and they will be inherited by the audio change.
- **This change ships the app's first working setting**, so it is also the first time a bug in the
  theme path is user-visible on every launch. A load failure must never leave the window unpainted
  — hence "fall back to defaults" rather than "report an error".

## Open Questions

- Does `design-tokens-and-theme` persist the theme mode itself, or does it expect this change to?
  The decision above says one file either way, but which change writes the load call at startup is
  not settled, and both changes are being written in parallel.
- The design gives no `hover` state for a settings row. Rows here are not clickable — only the
  controls inside them are — so the design is probably right that they need none. Worth confirming
  against the `.pen` file before implementation, since §9 says hover and active states are the only
  states the app has.
- Should `AccountSummary.service_available == false` change anything on this screen? It is a real
  field, nothing reads it today, and "signed in but the service says it cannot serve you" is a
  state the design does not draw. Left unspecified rather than invented.
- What is the app's directory name inside `dirs::config_dir()`? The keychain's service name is
  already app-specific; reusing the same identifier for the config directory would be consistent,
  but it has not been checked that the existing one is suitable as a path component.
- Whether the toggle, the segmented control and the settings row belong in `packages/ui` or stay
  private to `packages/desktop` depends on whether any sibling screen needs them. None obviously
  does today, so the safe default is to build them in `packages/desktop` and promote later.
