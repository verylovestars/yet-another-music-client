## Why

The shell — the frame every screen sits inside — is the one surface a user never navigates away from, and it is the part of the app furthest from the new design. Three defects are structural rather than cosmetic:

1. **The active rail item is a colour change and nothing else.** `NavLink` swaps `nav_link_idle` `#666666` for `nav_link_active` `#1a1a1a` and stops there. The designer's note in `design/ym-app-design.md` §9 is explicit: *"`#666666 → #1a1a1a` is too weak on a light background."* On a `#E6E6E6` shell there is no reliable way to tell which of the destinations is showing.
2. **Settings is unreachable from the rail.** `Route::IN_NAVBAR` is `&[Home, Collection]` and `Route::Settings` is documented as *"Reached from the account menu, not from the navbar rail."* The design shows three rail items — house, heart, settings — so a whole screen currently hides behind a popover.
3. **The rail carries machinery for a problem it does not have.** `Navbar` wraps its links in an `overflow_y_scroll` container with two absolutely-positioned gradient fade strips. With exactly three fixed destinations at 38 px plus two 6 px gaps — 126 px inside a rail that is hundreds of pixels tall — nothing ever scrolls and nothing ever needs fading. The strips paint a `background()`-to-transparent gradient that is now simply a rectangle of shell colour drawn over the rail.

Alongside those, the rail avatar shows a bundled photograph placeholder for every user, signed in or not, because `ymapi::AccountSummary` exposes `display_name`, `login`, `has_plus` and `service_available` — and no image URL at all. The design replaces the photograph with initials on a `logo`-filled circle, which is a shape the data we actually hold can fill.

## What Changes

- **Shell metrics move to the designed values.** Window fill becomes `bg-shell`; the outer `v_flex` uses gap `10` and padding `[10,10,10,7]`; the body is an `h_flex` with gap `10`; the content card fills the remaining space at radius `14` with `bg-surface` and a 1 px `border-hairline`, clipped; the player bar is a 70 px row below the body.
- **The nav rail is rebuilt as the designed `NavRail`.** Width stays 72, padding becomes `[42,0,14,0]`, the logo becomes `audio-waveform` at 28×28 in `logo`, the link list becomes a plain `v_flex gap 6`, and the avatar is pinned to the bottom by `justify space_between` rather than by a trailing padded row.
- **The scroll container and both gradient fade strips are deleted.** Three destinations always fit; the rail lays out without scrolling and without clipping.
- **`NavLink` becomes `NavRailItem`: a 44×38 pill at radius 12 around a 21×21 icon.** Active is a `surface-raise` pill fill with a `text-primary` icon. Idle is a transparent pill with a `text-secondary` icon. Hover is its own state — a `hover-overlay` pill — and is required to be distinguishable from active. The unused `caption` builder is removed; the design has no rail captions.
- **`Route::IN_NAVBAR` grows to three entries** — Главное (`house`), Коллекция (`heart`), Настройки (`settings`) — in that order. The account menu's existing route into Settings keeps working; both entry points drive the same route value and the same active rail item.
- **The rail avatar becomes a 32×32 circle filled `logo` carrying the account's initials** at 12/600, derived from `display_name` and falling back to `login`. With no account it renders the bundled `images/default-avatar.webp` placeholder. It remains the account-popover trigger.
- **The Plus ring leaves the rail avatar.** The designed rail avatar for an account that holds Plus draws no ring, so the existing requirement that the navbar avatar shows one is restated.
- **Paint order and shrink invariants are written down**: GPUI has no z-index, so the account popover has to be the last child of the root rather than a child of the rail; the content card must carry `min_w_0` to shrink instead of pushing the rail; and the shell must clip neither the player bar nor the popover.

Out of scope, owned by siblings: the header row and search field (`page-header-and-search`), the player bar's internals (`player-bar-redesign`), every screen body (`home-feed`, `collection-library`, `settings-screen`), and the popover's contents (`account-menu-redesign`).

## Capabilities

### New Capabilities

- `app-shell`: the frame every screen sits in — window fill and outer metrics, the body row, the content card, the fixed player-bar row, the nav rail and its items, the rail avatar, and the paint-order and shrink invariants that hold the whole frame together.

### Modified Capabilities

- `account-menu`: the requirement **Avatar reflects session state** is restated. It currently says the navbar avatar renders "the account's image" and shows a Plus ring when the account holds Plus. Neither survives this design: `AccountSummary` carries no image, and the designed rail avatar for a Plus account draws no ring. The requirement is rewritten around initials and the placeholder fallback. The requirement **Account menu offers Settings, Language and Appearance** is *not* modified — it says the popover contains a Settings entry, and it stays true when the rail offers a second route to the same screen.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`.

- `packages/ui` — `navbar.rs` is rewritten: the scroll container and both fade strips go, `FADE_HEIGHT` goes with them, `NavLink` becomes `NavRailItem` with pill geometry and three visual states, and `caption` is deleted. `avatar.rs` gains an initials rendering alongside the image fallback and its default size moves to 32. `Navbar::account` keeps its slot shape so `account-menu-redesign` is not disturbed. `theme.rs` gains nothing here — tokens arrive from `design-tokens-and-theme`.
- `packages/desktop` — `main.rs` shell metrics, `navbar_icon` remapping (`MusicNote` → `house`), `model/route.rs` `IN_NAVBAR` and the unit test that asserts Settings is absent from it, a framework-free initials derivation in `model/`, and the popover's placement as the root's last child.
- `packages/ymapi` — untouched. Initials come from fields `AccountSummary` already exposes; no endpoint is added and none is invented.
- **Depends on `design-tokens-and-theme`** for the colour tokens (`bg-shell`, `bg-surface`, `border-hairline`, `surface-raise`, `hover-overlay`, `text-primary`, `text-secondary`, `logo`), the type scale (12/600 for rail initials), and the icons `house`, `heart`, `settings` and `audio-waveform`. Until that lands, this change has nothing to draw with.
- **Interacts with `account-menu-redesign`**: this change owns the rail avatar and the popover's *placement*; that change owns the popover's contents, including its own 36×36 header avatar. Both touch the `account-menu` capability spec, so their deltas must be reconciled before archiving.
- **Precedes `page-header-and-search`, `home-feed`, `collection-library` and `settings-screen`**: each of those renders inside the content card this change defines. `settings-screen` additionally depends on Settings being a rail destination.
