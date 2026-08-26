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
│  │  │  ├─ Logo  icon audio-waveform 28×28, fill logo
│  │  │  └─ Links  v_flex gap 6  → NavRailItem ×3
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

Icons: Home `house`, Collection `heart`, Settings `settings`.
The active state is a **filled pill**, not merely a colour change — see §9.

---

## 3. Header + search

Fixed row inside the content card, **not sticky**:
`h_flex gap 21, padding [16,21], justify space_between, items center`.

The row measures 64 px on Home/Collection and 54 px on Settings, but that is a *measured*
height, not a property: all three `Header` frames carry identical padding, gap, alignment and
the same 260×32 search field. Height is whatever padding plus the tallest child produce — do
not introduce a header height constant.

- Page Title 18/700 `text-primary`: `"Главное"` / `"Коллекция"` / `"Настройки"`
- Search field: `260×32`, radius-m 8, fill `bg-sunken`, `h_flex gap 8, padding [0,10]`
  - icon `search` 15×15 `text-tertiary`
  - placeholder 12/normal `text-tertiary`: `"Трек, альбом, исполнитель"`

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
→ Like icon `heart` 16 `text-tertiary` → Duration 12/normal `text-tertiary`.
Row fill on hover: `hover-overlay`.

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
  → Like icon `heart` 17 `text-on-dark-dim`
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
- `packages/ui/assets/icons` holds 17 files. The design needs nine more: `search`, `house`,
  `repeat`, `volume-2`, `list-music`, `chevron-down`, `user`, `sun-moon`, `audio-lines`.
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

`audio-lines`, `audio-waveform`, `heart`, `skip-back`, `skip-forward`, `play`, `pause`,
`repeat`, `volume-2`, `list-music`, `search`, `chevron-down`, `user`, `globe`, `sun-moon`,
`log-out`, `house`, `settings`.

Already embedded (17 files): `appearance`, `arrow-right`, `backward-step`, `check`,
`forward-step`, `globe`, `heart`, `logout`, `music-logo`, `music-note`, `next`,
`pause-filled`, `pause`, `play-filled`, `play`, `previous`, `settings`.
