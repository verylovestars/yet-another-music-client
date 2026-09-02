# ym-app-design — extracted reference

Source of truth: `ym-app-design.pen` at the repo root. That file is encrypted and only
readable through the `pencil` MCP tools (`execute` with `filePath`), so this document
carries every value an implementer needs. When the two disagree, the `.pen` file wins —
re-extract rather than guess.

Canvas: 1100×720 window, matching `main.rs` (`Bounds::centered(size(px(1100.), px(720.)))`).
Six screens: Home, Collection, Settings, Account Menu (Home + open popover), Home (Dark),
plus two boards — "Player bar: состояния" and "Spec" (the designer's own GPUI notes,
transcribed in §9).

All UI copy is Russian and is reproduced verbatim in this document. Copy is authoritative:
implement the strings exactly as written, including ё.

---

## 1. Design tokens (`.pen` variables)

Themed values are `light / dark`. Single values are theme-independent.

### Colour

| token | light | dark |
| --- | --- | --- |
| `bg-shell` | `#E6E6E6` | `#141312` |
| `bg-surface` | `#FFFFFF` | `#1C1B19` |
| `bg-sunken` | `#F4F4F4` | `#232220` |
| `bg-player` | `#1F1D1A` | `#0F0E0D` |
| `text-primary` | `#1A1A1A` | `#F2F0EC` |
| `text-secondary` | `#666666` | `#9C978E` |
| `text-tertiary` | `#8A8A8A` | `#75716A` |
| `text-on-dark` | `#F2F0EC` | — same |
| `text-on-dark-dim` | `#9C978E` | — same |
| `accent` | `#FED42B` | — same |
| `logo` | `#D3C417` | — same |
| `like-active` | `#E5342A` | — same |
| `border-hairline` | `#0000001A` | `#FFFFFF1F` |
| `divider` | `#00000014` | `#FFFFFF14` |
| `hover-overlay` | `#0000000D` | `#FFFFFF0D` |
| `cover-placeholder` | `#DCDCDC` | `#2A2926` |
| `surface-raise` | `#00000014` | `#FFFFFF1A` |
| `chip-surface` | `#FFFFFF99` | `#00000059` |
| `toggle-off` | `#00000026` | `#FFFFFF29` |
| `hero-a` | `#FFE6A0` | `#4A3F14` |
| `hero-b` | `#F3F1EC` | `#1C1B19` |
| `transparent` | `#00000000` | — same |
| `scrollbar-thumb` | `#00000033` | `#FFFFFF33` |
| `scrollbar-thumb-hover` | `#00000059` | `#FFFFFF59` |

`like-active` is the liked state of the like control and nothing else — it is not a general
"error" or "attention" red, and no other surface draws it.

Literal colours used inline (not tokens): `#FFFFFF26` (progress + volume track),
`#FFFFFF1F` (guest notice pill), `#1A1A1ACC` (wave glyph on hero art),
hero-art gradient `#FFD02B → #FFEFA8` at 135°.

### Numeric

`radius-s 6`, `radius-m 8`, `radius-l 12`, `radius-xl 14`
`space-xs 7`, `space-s 10`, `space-m 14`, `space-l 21`, `space-xl 28`

### Typography

`font-ui = "Inter"` — single family, everything. Current code uses `Helvetica`
(`packages/ui/src/theme.rs:10`).

Sizes actually used, with weight and line-height:

| role | size | weight | line-height |
| --- | --- | --- | --- |
| Hero title | 26 | 700 | 1.15 |
| Page title (header) | 18 | 700 | 1.2 |
| Section title (shelf / recent) | 15 | 700 | 1.2 |
| Body / row primary / tab / menu item | 13 | 500–600 (600 when active/emphatic) | 1.3–1.35 |
| Row secondary / subtitle / chip / count | 12 | normal | 1.2–1.35 |
| Player elapsed-total, popover login | 11 | normal | 1.2–1.3 |
| Avatar initials | 12 (rail) / 13 (popover) | 600 | 1 |

---

## 2. Shell

```
Screen  1100×720, fill bg-shell, v_flex gap 10, padding [10,10,10,7], clip
├─ Body  h_flex gap 10, fill both axes
│  ├─ NavRail  w 72, v_flex, padding [42,0,14,0], items center, justify space_between
│  │  ├─ Rail Top  v_flex gap 26, items center
│  │  │  ├─ Logo  image images/app-icon.svg 28×28 (full-colour mark, not tinted)
│  │  │  └─ Links  v_flex gap 6  → NavRailItem ×4
│  │  └─ Avatar  32×32, radius 16, fill logo, centred initials "АК" 12/600
│  └─ Content Card  fills, radius-xl 14, fill bg-surface, 1px border-hairline, clip
│     ├─ Header       (§3)
│     └─ Scroll Area  v_flex gap 19, padding [0,21,21,21], clip
└─ Player Bar  ref PlayerBar, w fill, h 70
```

`NAVBAR_TOP_INSET` stays 42 (macOS traffic lights). Rail width stays 72.

### NavRailItem (component)

`frame w 72, items+justify center` → `Pill 44×38, radius-l 12` → `Icon 21×21`.

- active: pill fill `surface-raise`, icon `text-primary`
- idle: pill fill `transparent`, icon `text-secondary`

Icons: Home `house`, Search `search`, Collection `heart`, Settings `settings`.
The active state is a **filled pill**, not merely a colour change — see §9.

---

## 3. Header + search

Fixed block inside the content card, **not sticky**. A **column**, not a row:
`v_flex gap 12, padding [16,21]`, no `justify`, no `items` alignment.

The design draws two header shapes and neither is horizontal. Home, Collection, Settings,
Account Menu and Home (Dark) hold a `Page Title` and nothing else; Search holds the title
with its field on the line beneath (§11). A title-only header renders identically under
either axis — a gap separates siblings and there is one child — so there is one header
geometry in the code, not a variant per shape and no branch on whether the second slot is
filled.

`gap 12` is a literal, not a token: the spacing scale is 7 / 10 / 14 / 21 / 28 and 12 is on
none of it. Do **not** write it as `RADIUS_L`, which happens to equal 12 — that is a corner
radius, and borrowing it would tie the header's spacing to a value that moves for an
unrelated reason.

Height is whatever padding plus children plus the gaps between them produce — a title-only
header measures 53.6, Search's measures 101.6 (`16 + 16 + 21.6 + 12 + 36`, the title being
18 at line-height 1.2). Both are *measured*, not properties: do not introduce a header
height constant. The scroll area absorbs the difference on its own, because the header is
`flex_none` and the body is `flex_1`.

- Page Title 18/700 `text-primary`: `"Главное"` / `"Поиск"` / `"Коллекция"` / `"Настройки"`.
  First child, full width. Not `flex_1` — on a column that would mean vertical growth, and
  the title shares its line with nothing.
- The header is **a title alone** on Home, Collection and Settings. Those three `Header`
  frames hold a `Page Title` and nothing else, and the slot beneath it is empty.
- Search field: belongs to the **Search route only**, and it is that slot's one filler
  anywhere in the app. Spans the header's **full width** on its own line (`w_full` — not a
  fixed 260, and no longer a `flex_1` share of the title's row), `h 36`, radius-m 8, fill
  `bg-sunken`, `h_flex gap 10, padding [0,12]`
  - icon `search` 16×16 `text-secondary`, colour set on the glyph itself
  - placeholder string `"Трек, альбом, исполнитель"`
  - trailing shortcut chip: `flex_none`, `h 20`, fill `chip-surface`, radius-s 6,
    padding [0,6], label 11/normal `text-tertiary`, platform-derived — `⌘K` on macOS,
    `Ctrl+K` elsewhere. Always drawn, including while the field has focus. It is `flex_none`
    so the input column, not the hint, is what gives way when the **window** is narrow —
    the title's length cannot cause that any more.

The `.pen` file draws the field's `Query` node at 13/normal `text-tertiary`, and that is
**not** implementable as written — nor is it a statement about typed text. The drawn field is
empty, so that node is the placeholder. The editing buffer belongs to `gpui-component`'s
`Input`: it paints the run in the library's own `foreground`, or `muted_foreground` while the
buffer is empty, and sizes it from the library's `Size::Medium` rather than from the inherited
text style. The app switches only that library's light/dark mode and never maps these tokens
onto its palette, so nothing set on the field's row reaches either value. The chrome above is
ours and is asserted; the buffer's scale and colour are the library's. Forcing 13 px would
take a multiplier constant no reader can check and would move the input's own padding and
height. What survives from the design is the property the library already provides: the
placeholder is drawn dimmer than typed text.

Replaces the 112 px sticky header. `STICKY_HEADER_HEIGHT` and `PageContent::is_scrolled`
become dead once this lands.

---

## 4. Home

Scroll area children, gap 19:

### 4.1 Wave Hero — `h 126`, radius-l, gradient `hero-a → hero-b` at 270°, clip

- Hero Copy: `v_flex gap 12, padding [0,24], justify center`
  - Title 26/700 `"Моя волна"`
  - Sub 13/normal `text-secondary` `"Бесконечный поток, который подстраивается под вас"`
  - Actions `h_flex gap 10`:
    - Play Pill: fill `accent`, radius 20, padding [9,16], gap 7 → icon `play` 14 + label 13/600 `"Слушать"`
    - Chip `"Под настроение"`, Chip `"По жанру"`: fill `chip-surface`, 1px `border-hairline`, radius 20, padding [8,13], label 12/normal
- Hero Art: `126×126`, gradient `#FFD02B → #FFEFA8` at 135°, centred icon `audio-lines` 52×52 at `#1A1A1ACC`

### 4.2 Shelf "Собрано для вас" — `v_flex gap 12`

- Header: title 15/700 `"Собрано для вас"` + right link 12/normal `text-secondary` `"Все"`
- Row: `h_flex gap 20, justify space_between` → 6 × ShelfCard

**ShelfCard** (component): `v_flex gap space-s 10, w 158` (140 in the Home row)
→ Cover square, radius-l 12, fill `cover-placeholder`
→ Text `v_flex gap 2`: Title 13/600 `text-primary`, Subtitle 12/normal `text-tertiary`

Designed cards (title / subtitle / cover tint):
`Плейлист дня` / `Обновлён сегодня` / `#C9CFD3`
`Дежавю` / `Треки, которые вы любили` / `#DCD3C2`
`Премьера` / `Новое у ваших артистов` / `#CBD2C8`
`Тайник` / `Редко слушаете` / `#D5CBD2`
`Кинопоиск` / `Саундтреки недели` / `#D2D6DC`
`Ночь` / `Спокойный вечер` / `#CFD4CB`

### 4.3 "Недавно прослушанное" — title 15/700, then two columns `h_flex gap 21`, each `v_flex` with 2 TrackRows

Designed rows: `Хмурый`/`Лауд` 1:24, `Кассета`/`Скриптонит` 4:11, `Тлеет`/`Мукка` 2:52,
`Полночь`/`Три дня дождя` 3:07.

**TrackRow** (component): `h_flex gap space-m 14, padding [space-xs 7, space-s 10], radius-m 8, items center, fill transparent`
→ Cover 40×40 radius-s → Meta `v_flex gap 1` (Title 13/500 `text-primary`, Artist 12/normal `text-tertiary`)
→ Like icon, two states — unliked `heart` 16 `text-tertiary`, liked `heart-filled` 16
`like-active` → Duration slot 40, right-aligned, 12/normal `text-tertiary`.
Row fill on hover: `hover-overlay`.

The duration is a **reserved slot of 40, not a trailing text run**, and it is drawn on every row —
including rows with no duration, where it is an empty box. The width is declared so the like icon
beside it starts at the same x on every row of a list: a control the user aims at may not move.
40 is the widest `mm:ss` the bundled Inter can draw (`44:44`, 34.47 at 12) plus headroom; Inter's
figures are proportional, so even two four-glyph durations differ in width. It is a **minimum**, so
a duration wider than 40 grows the slot rather than being clipped, and moves only its own row.

---

## 5. Collection

Toolbar `h_flex gap 21, justify space_between`:

- Tabs `h_flex gap 4`: `Треки`, `Альбомы`, `Плейлисты`, `Артисты`; each padding [7,12], radius-m.
  Active: fill `surface-raise`, label 13/600 `text-primary`. Idle: `transparent`, 13/normal `text-secondary`.
- Actions `h_flex gap 12`: count 12/normal `text-tertiary` `"128 треков"`,
  then Play-All pill — fill `accent`, radius 20, padding [8,15], gap 7, icon `play` 13 + label 13/600 `"Слушать всё"`.

Track List: `v_flex` of full-width TrackRows (8 designed). Designed data:
`Хмурый`/`Лауд` 3:24, `Кассета`/`Скриптонит` 4:11, `Тлеет`/`Мукка` 2:52,
`Полночь`/`Три дня дождя` 3:07, `Пыль`/`Свидание с Москвой` 3:38,
`Сентябрь`/`Мальбэк, Сюзанна` 4:02, `Гроза`/`Цветы и сны` 2:47, `Стёкла`/`Фейс` 3:16.

---

## 6. Settings

Scroll area of groups, each `v_flex gap 8`:
title 13/600 `text-secondary`, body `v_flex, radius-l, fill bg-sunken, clip`.
Rows: `h_flex gap 21, padding [14,16], justify space_between, items center`;
every row after the first carries a 1px top `divider`.
Row label block: `v_flex gap 2` — Primary 13/500 `text-primary`, optional Secondary 12/normal `text-tertiary`.

**Аккаунт** — one row: 36×36 avatar (fill `logo`, initials 13/600) + `"Анна Ковалёва"` /
`"Плюс активен до 14 марта"`, right side a `"Выйти"` button (padding [8,14], radius-m,
1px `border-hairline`, label 13/normal).

**Внешний вид**
- `"Тема оформления"` / `"GPUI перерисовывает окно целиком при смене"` →
  segmented `h_flex gap 6`: `Системная` (selected: fill `accent`, 12/600), `Светлая`, `Тёмная`
  (idle: fill `bg-surface`, 1px `border-hairline`, 12/normal). Each padding [7,12], radius-m.
- `"Язык интерфейса"` → select `h_flex gap 8, padding [8,12], radius-m, fill bg-surface,
  1px border-hairline`: value 13/normal `"Русский"` + icon `chevron-down` 14 `text-tertiary`.

**Воспроизведение** — three toggle rows:
- `"Высокое качество звука"` / `"320 kbps, требует Плюс"` — on
- `"Плавный переход между треками"` — off
- `"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"` — on

Toggle: 38×22, radius 11; knob 16×16 radius 8. On: track `accent`, knob `#FFFFFF`, knob right.
Off: track `toggle-off`, knob left.

---

## 7. Account popover

`w 248`, radius-l, fill `bg-surface`, 1px `border-hairline`, clip. Anchored above the rail
avatar (bottom-left corner of the popover meets the avatar), drawn as the last child of the
root — GPUI has no z-index.

- Header `h_flex gap 10, padding 14`: avatar 36×36 (fill `logo`, initials 13/600)
  + Identity `v_flex gap 1`: Name 13/600 `"Анна Ковалёва"`, Login 11/normal `text-tertiary` `"a.kovaleva@yandex.ru"`
- Menu Group `v_flex padding 6`, 1px top `divider`. Item: `h_flex gap 10, padding 8, radius-s`,
  icon 16 `text-secondary` + label 13/normal `text-primary` + optional trailing value 12/normal `text-tertiary`.
  Hover fill `hover-overlay`.
  - `user` `"Мой профиль"`
  - `globe` `"Язык"` → `"Русский"`
  - `sun-moon` `"Оформление"` → `"Системное"`
- Second Menu Group (1px top divider): `log-out` `"Выйти из аккаунта"`

---

## 8. Player bar

`h 70, radius-l 12, fill bg-player, h_flex gap space-m 14, padding [0, space-m], items center`.

- **NowPlaying** `w 300, h_flex gap 10, items center`: Cover 52×52 radius-s
  → Meta `v_flex gap 2` (Title 13/600 `text-on-dark`, Artist 12/normal `text-on-dark-dim`)
  → Like icon, two states — unliked `heart` 17 `text-on-dark-dim`, liked `heart-filled` 17
  `like-active`
- **Transport** `flex fill, v_flex gap 5, items center`
  - Controls `h_flex gap 14`: `skip-back` 18 `text-on-dark` · PlayButton 38×38 circle fill `accent`
    with glyph 16 `text-primary` (`pause` while playing, `play` otherwise) · `skip-forward` 18
  - Progress `h_flex gap 7, w fill, items center`: elapsed 11 `text-on-dark-dim` ·
    track `h 3, radius 2, fill #FFFFFF26` with fill bar `accent` · total 11
- **Output** `w 260, h_flex gap 14, justify end`: `repeat` 16 · `volume-2` 16 ·
  volume track `72×3 radius 2 #FFFFFF26` with fill `text-on-dark` (64 %) · `list-music` 16.
  All icons `text-on-dark-dim`.

### States (board "Player bar: состояния")

| state | difference |
| --- | --- |
| **Играет** | as above; cover tinted `#D8D4CC`; glyph `pause` |
| **На паузе, трек не выбран** | cover `#FFFFFF14`; title `"Ничего не играет"` in `text-on-dark-dim`; artist `"Выберите трек или включите волну"`; like icon hidden; glyph `play`; elapsed/total `0:00`; progress fill width 0 |
| **Гость, превью 30 секунд** | the whole Output cluster is replaced by a notice pill — `fill #FFFFFF1F, radius-s, gap 7, padding [7,10]`, text `"Гостям доступно 30 секунд трека"`; transport unchanged and still interactive |

---

## 9. Designer's GPUI notes (board "Spec", transcribed)

- Rail stays 72. The active item gets a `#00000014` pill at radius 12 instead of a colour
  change alone — `#666666 → #1a1a1a` is too weak on a light background.
- White content card, radius 14, `#0000001a` hairline: unchanged.
- The 112 px sticky header is replaced by a fixed 64 px row, title left, search right.
  GPUI has no backdrop-filter, so the sticky mode was painting a flat `content_background`
  substitute. A fixed row removes the substitution entirely; `STICKY_HEADER_HEIGHT` and
  `PageContent::is_scrolled` are then unnecessary.
  *"title left, search right" and the 64 px are historical (design pass of 2026-08-26); §3
  and §11 are the current Search header.* The board this section transcribes, `Board - Spec`
  (`MMuzr`), still carries the original wording, but `Screen - Search` (`G847ny`) was redrawn
  on 2026-08-28 to stack the field **under** the title, which makes Search's header a column
  measuring 101.6 rather than a 64 px row. The board and the screen now disagree inside one
  `.pen`; the screen is the surface §11 cites and the one that is built. Nothing else in this
  note moved: the header is still fixed rather than sticky, still paints no background
  substitute, and `STICKY_HEADER_HEIGHT` and `PageContent::is_scrolled` are still gone.
- Player background `hsla(26, 0.6, 0.6)` becomes `#1f1d1a`. An average-cover-colour bar gives
  unpredictable contrast; a dark bar holds AA against any cover.
- Progress bar: an `h_flex` of `flex_1` with a filled `div` inside. Needs neither z-index nor sticky.
- Play button: 38 px circle, fill `#fed42b`, glyph `#1a1a1a` — contrast 11.6:1.
  (§8 names the glyph token `text-primary`, which resolves to `#F2F0EC` in dark mode — about
  1.5:1 on the yellow. The literal `#1A1A1A` wins; the play glyph is not themed.)
- Right cluster: repeat, volume, queue. The guest notice occupies the same slot.
- No CSS grid: every shelf and row is an `h_flex`/`v_flex` with `gap`.
- No transitions or animations: `MOTION_INTENSITY 2`, hover and active states only.
- No backdrop-filter: all surfaces flat; depth comes from hairlines and shadow.
- No z-index: the account popover is the last child of the root, so it paints on top.
- `svg()` rasterises to an alpha mask: one `text_color` per glyph; colour inside the file is discarded.
- A flex child that must shrink needs `min_w_0`. Every text row accounts for this.
- `packages/ui/assets/icons` holds 17 files — historical; §10 is the current inventory. The
  design needs nine more: `search`, `house`, `repeat`, `volume-2`, `list-music`,
  `chevron-down`, `user`, `sun-moon`, `audio-lines`.
  `tools/icons/extract.py` writes each to its own file because GPUI cannot resolve `use href`.
  `AppIcon` gains nine variants and `every_icon_resolves_to_an_embedded_file` covers them.
  Two corrections to this note, verified against the tree: the glyph is `volume-2` (as §8 and
  §10 use it), not `volume`; and the equivalents live in the **Yandex sprite**
  `tools/icons/sprite.svg` (`search_xs`, `home_m`, `repeat_xs`, `volume_xs`, `playQueue_xs`,
  `arrowDown_xs`, `artist_xxs` cover seven of the nine), not in `tools/icons/gravity_ui.rs`,
  which contains only six consts. `sun-moon`, `audio-lines` and `audio-waveform` have no
  source and must be hand-authored.
- The design is set in Inter; `theme::FONT_FAMILY` is Helvetica. Inter is closer to YS Text in
  proportion and width. The font file goes in `packages/ui/assets/fonts` and loads through
  `AssetSource`.

## 10. Icon inventory used by the design

All 27 files in `packages/ui/assets/icons`, which is the same set as `AppIcon`'s variants:
`arrow-right`, `audio-lines`, `audio-waveform`, `check`, `chevron-down`, `globe`, `heart`,
`heart-filled`, `house`, `list-music`, `log-out`, `pause`, `pause-filled`, `play`, `play-filled`,
`repeat`, `search`, `settings`, `skip-back`, `skip-forward`, `sun-moon`, `user`, `volume-2`, `x`,
plus the three §12 adds: `search-x`, `cloud-off`, `loader-arc`.

`heart-filled` is not drawn independently: it is **generated from `heart`'s own outer contour**,
so the two glyphs share one silhouette and the like toggle cannot shift a pixel between states.

One list, not two. `icon.rs`'s `every_embedded_file_has_a_name` iterates the embedded
directory and fails on any file no `AppIcon` variant reaches, and
`every_icon_resolves_to_an_embedded_file` fails on any variant with no file, so the directory,
the enum and this line cannot drift apart — and a second "already embedded" list beside this
one would only be a copy to forget. The pre-redesign names (`appearance`, `backward-step`,
`forward-step`, `logout`, `music-logo`, `music-note`, `next`, `previous`) are gone from the
tree and are not recorded here; §9's transcription is where the old set is on the record.

`x` is the newest, and it is the search-history row's remove control (§11). **Extracted, not
drawn**: the sprite's `close_xxxs` symbol is a single `fill-rule="evenodd"` path at
`viewBox="0 0 18 18"` with no clip path, so `tools/icons/extract.py` flattens it with nothing
attached. The sprite's other two close symbols are unusable here — `close_xs` is 24×24 and
`close_xxs` carries a `<clipPath>` the extractor would have to pull back in.

---

## 11. Search screen

`Screen - Search` (`G847ny`). Appended as §11 rather than inserted between §3 and §4, where
the rail order would put it: the section numbers are cited from source comments in both crates
— `packages/ui/src/theme.rs:75` ("§4.2, §4.3"), `packages/ui/src/track_row.rs` ("design §4.3"),
`packages/desktop/src/views/settings.rs:17` ("§3") — so renumbering the document would falsify
every one of those citations. Position in the rail is second; position in this document is
last. They are unrelated facts.

### Header

The §3 header, which is a **column**: `v_flex gap 12, padding [16,21]`, no `justify`, no
`items` alignment.

- `Page Title` 18/700 `text-primary` reading `"Поиск"` — first child, full width.
- The §3 search field on the line **beneath** it, spanning the header's full width
  (`w_full`). This is the only route that fills that slot, and the slot is named `below`
  rather than `trailing` because the axis is vertical.

Measured height 101.6 = `16 + 16 + 21.6 + 12 + 36`: padding, the title at 18/1.2, the gap,
the field. Derived, not a constant. The scroll area gives up the 33.6 that the old horizontal
row did not need, with no inset anywhere — the header is `flex_none`, the body is `flex_1`.

### Chip row

`h_flex gap 8`, scrolling with the body rather than pinned above it — GPUI has no sticky
positioning and no backdrop filter, so pinning would mean an opaque absolutely-positioned
element over scrolling content.

Each chip: `h 28`, radius 14, padding [0,14].

- active: fill `accent`, label 12/600 at `Tokens::light().text_primary` — `accent` is
  theme-independent, so its foreground has to be too
- idle: fill `bg-sunken`, label 12/normal `text-secondary`

Six chips, in order: `"Всё"`, `"Треки"`, `"Исполнители"`, `"Альбомы"`, `"Плейлисты"`,
`"Подкасты"`. All six are selectable and none is disabled, hidden or greyed. Only the first
two issue a request; the other four render a provisional body naming the chip.

### `"История поиска"`

`v_flex gap 10`. Head is `h_flex justify space_between, items center`: the section title and
`"Очистить"`. List is `v_flex gap 2` of §4.3 TrackRows at full width, whose trailing control is
`x` rather than the heart.

A row's second line carries the entry **kind**, not an artist: subtitle `"Запрос"` for a query
entry, whose title is the query text and which has no duration, or `"Трек"` for an activated
track, whose title is `"<artist> — <title>"` and which carries the stored duration. The `.pen`
draws `2:58` beside a `"Запрос"` row; that is mock-up filler and the column is simply absent
instead, because inventing a duration for a string is worse than omitting one.

The column is nevertheless **reserved**: the §4.3 duration slot is drawn on a query row too, empty.
This list is the one that mixes durationless query rows with duration-carrying track rows, so
without the reservation the `x` control would sit at a different x on each kind — and here that
control **deletes** the row under the pointer. A history of only query rows shows an empty gutter,
which is accepted: it is the same gutter every other list in the app already draws.

The section is **absent, not empty**, when there is no history.

### `"Часто ищут"`

`h_flex gap 19, justify space_between` of six §4.2 ShelfCards at `width 140` — Home's value,
not the `.pen`'s `fill_container`, because ShelfCard's text column is laid out at an absolute
width on purpose and `w_full()` triggers a taffy aspect-ratio collapse the component documents.

Every card is provisional and carries `"Пример данных"`, and none is activatable: the vendored
crate exposes only `get_search` and `get_search_suggestion`, so there is no trending or
popular-queries endpoint behind this section in any session state. Cards, verbatim:
`Скриптонит`/`Исполнитель`, `Хиты 2020-х`/`Плейлист`, `Земфира`/`Исполнитель`,
`Инди-волна`/`Плейлист`, `Aigel`/`Исполнитель`, `Новинки недели`/`Плейлист`.

### Two deliberate deviations from the `.pen`

- **Section titles render at 15/700**, the app's `TEXT_SECTION_TITLE`, not this screen's
  15/600. Home's shelf titles are already 15/700, and one section-title weight across the app
  is worth more than fidelity to a one-screen inconsistency.
- **The `"Все"` link beside `"Часто ищут"` (`w3Aaxk`) is not rendered.** Home's `"Все"` heads a
  shelf with a real source behind it; this section has no source in any session state, so a
  second inert affordance on top of six provisional cards would add a dead end and no
  information.

---

## 12. Loaders and empty states

`Board - Loaders & Empty States` (`v22SB`), added to the `.pen` after §11. Six specimens in two
rows of three — three loading forms, three empty forms. Every specimen is drawn inside a
365×300 white card at radius 12 with a hairline border; **the card is the board's frame, not
part of the component**. What the app renders is the card's *contents*, placed in whatever
body already exists on the route.

The board's copy is English (`"No results for “velvet undergound”"`, `"Loading more tracks…"`).
It is a form specimen, not a copy source: the app's strings are Russian and already exist
beside each surface (`views/search.rs:31-45`, `views/collection.rs:31-43`,
`views/playlist.rs:30-33`). Copy is **not** taken from this board; geometry, colour and type
are.

### 12.1 Skeleton rows — initial load of a track list (`A8cv1v`)

Four rows in a column, each the shape of a §4.3 TrackRow with every text and image replaced by
a bar. Row: `h_flex gap 12, padding [8,0], items center`. In the app the row keeps
`TrackRow`'s own metrics instead — `h 54`, `padding-x 10`, `gap 14` — because a skeleton that
does not occupy the row it stands in makes the list jump when the real rows land.

- cover: 40×40 rectangle, radius `radius-s` (6)
- meta column: `v_flex gap 7`, two bars — title 10 high, subtitle 8 high, both radius 99
- duration: 26×8 bar, radius 99, at the row's trailing edge

Every bar is filled `#DCDCDC`, which is `cover-placeholder` in light. The dark value
(`#2A2926`) follows automatically, so the skeleton is one token and no branch.

The four rows carry **different bar widths** — title/subtitle 180/120, 220/90, 150/130,
200/100 — so the block reads as text of varying length rather than as a striped pattern. The
app repeats that cycle for lists longer than four.

### 12.2 Loading more — a page in flight below existing rows (`scCQy`)

Real rows, then one skeleton row, then a footer: `h_flex gap 10, padding [14,0], justify
center, items center` holding a 18×18 spinner and a 12/normal `text-secondary` label. The
spinner is an `accent` ring, `innerRadius 0.8` and `sweepAngle 270` — a three-quarter arc one
eighth of its diameter thick, rotating.

The skeleton row between the last real row and the footer is part of the specimen: an
in-flight page shows one row of what is coming, not only a label.

### 12.3 Shelf skeleton — initial load of a card shelf (`rWHKM`)

`v_flex gap 16, padding 21`: a 140×12 header bar, then `h_flex gap 14` of three card
skeletons, then an 8 px spacer, then the same spinner at 16 with a 12/normal `text-secondary`
hint.

Card skeleton: `v_flex gap 9` — a cover rectangle at the card's own width and 104 high at
radius `radius-m` (8), a 70×10 bar, a 48×8 bar. A shelf skeleton in the app would draw that
cover square at the ShelfCard's own width (§4.2) instead, because that component's square is
its width and a 104 that disagreed would resize the shelf when the real cards arrive.

**Home does not use this form**, and the spinner hint is the only half of §12.3 the app
adopts. Home's shelf has six designed cards to draw while it waits, and `home-feed`'s spec
forbids a skeleton-only section for that reason; replacing real content with its outline
would be a regression. The skeleton shelf is therefore recorded here and built by whichever
surface first has a card shelf with nothing to show.

### 12.4 Empty state — the common form (`g3cg8o`, `wLlbq`, `HnM0j`)

One shape for all three specimens, centred on both axes, `v_flex gap 8, padding 24`:

1. **icon halo** — 56×56 circle filled `bg-sunken`, holding one 24×24 icon in `text-tertiary`
2. a 6 px spacer
3. **title** — 14/600 `text-primary`, one line
4. **detail** — 12/normal `text-secondary`, line-height 1.45, centred, wrapped at **260 px**
5. an 8 px spacer
6. **actions** — `h_flex gap 10`, zero, one or two pill buttons

Pill button: radius 99, padding [9,16], label 12/600 `text-primary` — the label colour is the
same in both variants because `accent` is theme-independent and its foreground has to be too
(the §11 chip states this rule already).

- **primary**: fill `accent`, no border
- **secondary**: fill `bg-sunken`, 1 px `border-hairline`

This is a *second* button geometry beside §6's `BorderedButton` (radius `radius-m`, padding
[8,14], 13/normal), and it does not replace it: the outlined button is a control on a settled
surface, this pill is the call to action on a surface with nothing else on it.

The 14/600 title is the one type row the board introduces that §1's scale does not carry.
It is added to the scale rather than approximated with 13/600, since the board draws it at
every one of the three specimens.

The three specimens, and what each is for:

| specimen | icon | title | detail | actions |
| --- | --- | --- | --- | --- |
| search, no results (`k3uJ8`) | `search-x` | the query, quoted | spelling / try another name | one secondary: clear the search |
| collection, nothing liked (`VvEpE`) | `heart` | the collection is empty | how liking works | primary + secondary |
| offline, load failed (`Vb3RE`) | `cloud-off` | could not load | offline, downloads still play | primary retry + secondary |

The failure specimen is what fixes the rule the app already follows in `LibraryState` and
`SearchState`: **a failure and an empty result are different renderings**. The board gives
them different icons, different copy and different actions, and a surface that drew one for
the other would tell a user their library is empty when the network is down.

### 12.5 Icons the board adds

`search-x` and `cloud-off`, both lucide 24×24 in the `.pen`; `heart` the board already had.
Both are hand-authored into `tools/icons/extract.py`'s `INLINE_ICONS` in the gravity-ui style
the rest of the set uses (16×16 viewBox, one filled evenodd path), because GPUI rasterises an
SVG to an alpha mask and a stroked lucide outline would paint nothing.

The spinner is a third file, `loader-arc`: the §12.2 ring drawn as a filled annulus sector —
270° of a ring whose inner radius is 0.8 of its outer — rotated by an animation rather than
by redrawing it.

---

## 13. Scroll affordances

Source: `ScrollToTop` component (`UbeiB`) and `Screen - Liked (Scrolled)` (`Zd9CE`), which shows
the Liked list one screen down with the thumb (`zSEUR`) and the button (`To Top`, `KkZWB`) placed.

Every `Scroll Area` — the scrolling column and the frame around a windowed list alike — carries
two overlays. Neither is in the column's flow; both are absolutely positioned over it, so §4's
gap and padding hold.

**Scrollbar.** Vertical, at the content card's right edge — *outside* the 21 inset, which is why a
windowed list carries the padding itself. Track transparent. Thumb 6 wide, radius 3, inset 4 from
the edge, `scrollbar-thumb`; `scrollbar-thumb-hover` under the pointer. Length and position follow
the offset. Nothing is drawn when the content fits. Whether it stays or fades after idle is the
OS's "show scroll bars" preference, not the design's.

**ScrollToTop.** 40×40, radius 20, fill `bg-surface`, 1px `border-hairline` inner, shadow
`#00000033` at (0, 10) blur 28 — the context menu's shadow, §`Board - Context Menus`. Icon
`arrow-up` 18×18 in `text-primary`. Hover: fill `bg-sunken`, flat. Placed `space-l` from the
scroll area's right and bottom edges, over the row inset.

Visibility rule: present exactly when the body has scrolled **at least one viewport height** from
the top, absent otherwise. A click returns the body to the top; the header never moved, being a
sibling of the scroll area (§3).

