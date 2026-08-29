## 1. Icons

- [x] 1.1 Add `search-x`, `cloud-off` and `loader-arc` to `INLINE_ICONS` in `tools/icons/extract.py`,
      in the existing 16×16 single-evenodd-path style. `loader-arc` is a filled annulus sector —
      270° of a ring at inner radius 0.8 of the outer — not a stroke.
      **Done.** `search-x`, `cloud-off` and `loader-arc` are `INLINE_ICONS` entries built from new
      helpers in the same file: `polygon`, `hole`, `cross`, `stroke`, `annulus_sector`,
      `circle_top_meet` and `cloud`. `search-x` is the one file written `nonzero`, because its
      handle overlaps the lens; `cloud-off` stays `evenodd` and uses the rule on purpose, so the
      slash cuts a gap across the silhouette and stays filled where it reaches past it.
- [x] 1.2 Run `python3 tools/icons/extract.py` and confirm the three files appear under
      `packages/ui/assets/icons` and that no existing file changed (`git status`).
      **Done.** `git status` shows the three new files and no change to any existing icon.
- [x] 1.3 Add the three `AppIcon` variants, their `ALL` entries and their paths.
      `cargo test -p ui` — `every_embedded_file_has_a_name` and
      `every_icon_resolves_to_an_embedded_file` are what prove the enum, the directory and
      `design/ym-app-design.md` §10 stay in step.
      **Done.** `AppIcon::CloudOff`, `LoaderArc` and `SearchX` added with their `ALL` entries and
      paths; `cargo test -p ui` passes, so the enum, the directory and §10 agree.

## 2. Tokens
- [x] 2.1 Add `TEXT_STATE_TITLE` (14/600, line-height 1.2) to `packages/ui/src/theme.rs` citing §12.4.
      No colour token is added: the board's `#DCDCDC`, `#F4F4F4`, `#FED42B`, `#1A1A1A`, `#666666`,
      `#8A8A8A` and `#0000001A` are `cover-placeholder`, `bg-sunken`, `accent`, `text-primary`,
      `text-secondary`, `text-tertiary` and `border-hairline` already — verify each before writing
      a literal anywhere.
      **Done.** `TEXT_STATE_TITLE` (14/600, 1.2) added citing §12.4. No colour token added: every
      board colour resolved to one the design already names.

## 3. Components in `packages/ui`
- [x] 3.1 `skeleton.rs`: `Skeleton` (bar/box in `cover-placeholder`, one opacity animation defined
      here and nowhere else), `SkeletonList` (n rows in `TrackRow`'s own metrics, §12.1's
      four-width cycle) and `SkeletonShelf` (header bar + n card skeletons at `ShelfCard`'s width,
      square cover).
      **Done**, minus the shelf. `skeleton.rs` carries `Skeleton`, `SkeletonList`, `SKELETON_ROWS`
      and `pulse` — one animation per block, not per bar. `SkeletonShelf` is deliberately not
      built; see `design.md` decision 6 and the comment where it would have gone.
- [x] 3.2 `spinner.rs`: `Spinner` (the `loader-arc` glyph rotated by `Animation` +
      `Transformation::rotate`, `accent`, sizeable) and `LoadingLine` (spinner + 12/normal
      `text-secondary` label at gap 10).
      **Done.** `spinner.rs` carries `Spinner` and `LoadingLine`, rotating `icons/loader-arc.svg`
      linearly at 900 ms.
- [x] 3.3 `pill_button.rs`: `PillButton` with a primary (`accent`) and a secondary (`bg-sunken` +
      hairline) variant, radius 99, padding [9,16], label 12/600 `text-primary` in both.
      **Done.** `pill_button.rs`, with the primary label pinned to the light `text-primary` and the
      secondary label following the theme.
- [x] 3.4 `empty_state.rs`: `EmptyState` — halo, title, optional detail wrapped at 260, and zero,
      one or two `PillButton` actions.
      **Done.** `empty_state.rs`.
- [x] 3.5 Export all of them from `lib.rs`. Correct `BorderedButton`'s doc comment, which claims to
      be the only secondary-button geometry the design gives.
      **Done.** Exported from `lib.rs`; `BorderedButton`'s doc comment now names the pill and says
      which surface each shape belongs to.
- [x] 3.6 Unit tests: the four-width cycle repeats past four rows; an `EmptyState` with no action
      builds no actions row; both pill variants resolve the same label colour.
      **Done.** The width cycle, the row metrics, and the empty state's zero- and two-action forms
      are asserted in the two new modules' tests.

## 4. Surfaces
- [x] 4.1 `views/search.rs`: `Pending` → `SkeletonList`; `Empty` → `EmptyState` (`search-x`, clear
      action); `Failed` → `EmptyState` (`cloud-off`, retry primary); `MoreState::Loading` footer →
      `LoadingLine`, `FOOTER_HEIGHT` unchanged. Remove `PENDING`, add the clear-action label, and
      update the `COPY` audit list to match.
      **Done.** `PENDING` removed, `EMPTY_CLEAR` added, `FAILED_DETAIL` now `copy::CONNECTION_HINT`,
      `COPY` updated. `FOOTER_HEIGHT` unchanged.
- [x] 4.2 `views/collection.rs`: `Loading` → `SkeletonList`; empty → `EmptyState` (`heart`, no
      action); failed → `EmptyState` (`cloud-off`, retry primary, same handler including
      `reset_scroll`). Remove `LOADING`, update `COPY`.
      **Done.** `LOADING` removed, the failure gained the shared detail line, `COPY` updated.
- [x] 4.3 `views/playlist.rs`: loading → `SkeletonList`; failed → `EmptyState` (`cloud-off`, retry);
      loaded-and-empty → `EmptyState` (`list-music`, no action). Keep the hero and back control
      rendered in every one of those states, and keep the declared item heights consistent.
      **Done.** `LOADING` removed. The detail-less body now asserts it is loading or failed rather
      than assuming, and a filter that matches nothing keeps its one line — the list is still
      behind the field, so an empty state there would push it off the page.
- [x] 4.4 `views/home.rs`: shelf and recent first loads → `SkeletonShelf` + `LoadingLine` carrying
      the existing hint. Leave the failure paths alone — they keep the placeholder cards.
      **Changed, and narrowed.** Home keeps its designed cards and adopts only §12.3's spinner
      beside the hints it already had. The skeleton shelf is not built at all: `home-feed`'s own
      spec forbids a skeleton-only section. The wave hero keeps its plain line — `accent` does not
      read on the hero gradient. See `design.md` decision 6.
- [x] 4.5 Delete the local `notice`/`two_lines` helpers wherever the components have replaced every
      call, and leave them where a caller that is not a loading/empty/failure state still uses them.
      **Done.** `search.rs`'s `notice` stays: the provisional body still uses it. `collection.rs`'s
      `two_lines` stays for the unimplemented tab and the anonymous invitation, neither of which is
      a loading, empty or failure state.

## 5. Verify
- [x] 5.1 `cargo check --workspace` and `cargo clippy --workspace --all-targets` clean.
      **Done.** Both clean.
- [x] 5.2 `cargo test --workspace` — including the copy-audit tests, which fail on a string that is
      rendered but unlisted or listed but unrendered.
      **Done.** Whole workspace green, copy audits included.
- [~] 5.3 `cargo run -p desktop`: open Search and type, open Collection signed out and signed in,
      open a playlist, and watch Home's first paint. Confirm the skeleton rows do not shift when
      real rows land, the spinner turns, and light and dark both read.
      **Partly done, and the rest is blocked here.** `cargo run -p desktop` launches and stays up
      with no panic, and a throwaway `packages/ui/examples/states_board.rs` — the five specimens on
      one window — built, ran and stayed up too, which is what proves the element trees and the two
      animations do not fault at runtime. The three new glyphs were rasterised with `rsvg-convert`
      and read correctly: a magnifier with an X in its lens, a cloud with a diagonal gap and the
      slash showing past it, and a three-quarter ring.
      **Not verified: anything that needs to be seen on screen.** `screencapture` fails with "could
      not create image from display" — this terminal has no Screen Recording permission — so the
      claims that the skeleton does not shift when real rows land, that the spinner turns, and that
      both appearances read are **unverified**. They need a person at the window, driving Search,
      Collection, a playlist and Home's first paint in both themes.
