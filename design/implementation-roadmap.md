# Implementing ym-app-design — order of work

Eight OpenSpec changes carry the design into the app. Each is shippable on its own: the app
builds, runs and stays usable after every one. `design/ym-app-design.md` is the shared source
of values; each change's `design.md` records the decisions it had to make where the design was
silent or self-contradictory.

## Order

Archive in this order. It is not arbitrary — later changes restate requirements that earlier
ones write, and two deltas only apply cleanly in sequence.

| # | Change | Packages | Depends on |
| --- | --- | --- | --- |
| 1 | `design-tokens-and-theme` | ui, desktop | — |
| 2 | `app-shell-redesign` | ui, desktop | 1 |
| 3 | `page-header-and-search` | ui, desktop | 1, 2 |
| 4 | `player-bar-redesign` | ui, desktop | 1 |
| 5 | `home-feed` | ui, desktop, ymapi | 1, 2, 3 |
| 6 | `collection-library` | ui, desktop, ymapi | 1, 2, 3, 5 (TrackRow) |
| 7 | `settings-screen` | desktop | 1, 2, 3 |
| 8 | `account-menu-redesign` | desktop | 1, 2, 7 |

Steps 4–7 are independent of each other once 3 has landed, so they can be worked in parallel;
only 6's reuse of the TrackRow widget from 5 and 8's dependency on 7 are hard.

### Why the order matters for the spec deltas

- `account-menu`'s requirement *Language and Appearance are stubs in this change* is modified by
  **1** (the stub list grows to Системная / Светлая / Тёмная), removed by **7** (Appearance
  becomes functional and the stub picker is deleted), and replaced by **8**'s added
  *Language and Appearance reflect real application state*. Running 7 before 8 is required.
- `guest-mode`'s *Collections sections are structural placeholders in this change* is removed by
  **6**, which also restates *Collections renders the same structure minus Favorites* against
  the four-tab model.
- **4** restates `guest-mode`'s *Playback capability is read from response fields, not error
  codes* because the preview notice moves into the player's right-hand cluster.
- **2** restates *Avatar reflects session state*: `AccountSummary` carries no image, and the
  design draws initials with no Plus ring.

## What each change delivers

1. **`design-tokens-and-theme`** — the full light/dark token set, three appearance modes with
   system follow, Inter bundled with a named type scale, nine new icons through
   `tools/icons/extract.py`. Everything downstream reads tokens instead of literals.
2. **`app-shell-redesign`** — shell metrics, the rail's filled active pill, Settings promoted to
   a rail destination, the 32 px initials avatar.
3. **`page-header-and-search`** — the fixed header row replaces the 112 px sticky header
   (**BREAKING** for `packages/ui`), plus a debounced search flow that works anonymously.
4. **`player-bar-redesign`** — the dark bar, progress and volume tracks, repeat and queue, and
   the three designed states.
5. **`home-feed`** — wave hero, the shelf, recently played; rotor and landing wrappers in
   `ymapi` for accounts, provisional placeholders otherwise.
6. **`collection-library`** — four tabs, derived count with Russian pluralisation, real liked
   tracks through a batched fetch; the three unwrapped tabs stay visibly provisional.
7. **`settings-screen`** — the designed groups, the theme control wired for real, persisted
   preferences in a config file.
8. **`account-menu-redesign`** — the 248 px popover, with the sign-in, device-flow and
   token-paste states folded into its header slot, and the Escape/focus defect fixed.

## Standing constraints

- UI copy is Russian, verbatim from the design. Every string a change invents beyond the design
  is tabulated in that change's `design.md`.
- Audio decode and output remain a non-goal throughout. Player state is real; no sound is
  produced, and no requirement may imply otherwise.
- No endpoint is invented: `ymapi` may wrap what `yandex-music` 0.7.0 exposes, and anything else
  renders as an explicitly provisional placeholder rather than an empty result.
- Covers stay flat tints in all eight changes. Remote image loading is a separate unit of work
  shared by Home, Collection and the player bar; no change owns it yet.
- There is no snapshot or pixel testing in this repo. Geometry and colour are verified by named
  manual checks in `cargo run -p desktop`; everything else is covered by `cargo test`, the
  headless GPUI tests, and grep assertions for machinery that must be gone.

## Open questions carried by the changes

Each is recorded in the owning change's `design.md`, not resolved here:

- `audio-waveform` (the rail logo) has no sprite source and no entry in the design's own list of
  icons to add — it must be hand-authored or substituted.
- The design gives no hover fill for `NavRailItem`, and no state for a hovered *active* item.
- An anonymous session shows the guest notice in place of the whole output cluster, even with no
  track loaded, because `for_session(false)` returns a standing notice. That is what the design
  draws; it may not be what the designer meant.
- Theme labels in the popover are neuter (`Системное`) while Settings uses feminine forms to
  agree with `тема` — the two surfaces name the same three modes differently.
- Which change owns remote cover loading.
