//! The design tokens from `design/ym-app-design.md` §1.
//!
//! Every colour the design names as a token is a field on [`Tokens`], with a
//! light and a dark value. Theme-independent tokens — `text-on-dark`,
//! `text-on-dark-dim`, `accent`, `logo` and `transparent` — carry the same value
//! in both, so a consumer never has to know which tokens are themed.
//!
//! Four values the design deliberately does *not* tokenise stay literals at the
//! one call site that draws them: `#FFFFFF26` (progress and volume track),
//! `#FFFFFF1F` (guest notice pill), `#1A1A1ACC` (the wave glyph on the hero art)
//! and the hero-art gradient `#FFD02B → #FFEFA8` at 135°.

use gpui::{App, FontWeight, Global, Hsla, Pixels, px, rgb, rgba};

pub const FONT_FAMILY: &str = "Inter";

// --- Numeric tokens (§1, "Numeric") ---------------------------------------

pub const RADIUS_S: Pixels = px(6.);
pub const RADIUS_M: Pixels = px(8.);
pub const RADIUS_L: Pixels = px(12.);
pub const RADIUS_XL: Pixels = px(14.);

pub const SPACE_XS: Pixels = px(7.);
pub const SPACE_S: Pixels = px(10.);
pub const SPACE_M: Pixels = px(14.);
pub const SPACE_L: Pixels = px(21.);
pub const SPACE_XL: Pixels = px(28.);

// --- The menu popup's shadow (design: Board - TrackRow States) ------------
//
// The one drop shadow the design draws. Every other floating surface in the
// app — the account menu, the queue panel — is separated from what is behind
// it by `border_hairline` alone, and those keep that treatment; the track
// menu is drawn with both a hairline and a shadow, so it takes both.
//
// Split into an offset, a blur and a colour rather than one opaque value
// because `gpui::BoxShadow` wants them separately and a consumer that had to
// take them apart again would be free to take them apart differently.

/// The shadow's vertical offset. It has no horizontal offset — the design
/// draws light from directly above.
pub const MENU_SHADOW_OFFSET_Y: Pixels = px(10.);
/// The shadow's blur radius. Its spread is zero.
pub const MENU_SHADOW_BLUR: Pixels = px(28.);

// --- Layout constants the design confirms (§2, §8) ------------------------

pub const NAVBAR_WIDTH: Pixels = px(72.);
/// Pushes the rail clear of the macOS traffic lights.
pub const NAVBAR_TOP_INSET: Pixels = px(42.);
pub const PLAYER_BAR_HEIGHT: Pixels = px(70.);
/// The rail icon, 21×21 (§2).
pub const NAV_ICON_SIZE: Pixels = px(21.);
/// The rail avatar, 32×32 (§2).
pub const AVATAR_SIZE: Pixels = px(32.);
/// The player-bar cover, 52×52 (§8).
pub const COVER_SIZE: Pixels = px(52.);

// --- Type scale (§1, "Typography") ----------------------------------------

/// One row of the design's type scale: a size, a weight and a line-height that
/// belong together. Apply it with [`crate::TypeScaleExt::type_scale`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeScale {
    pub size: Pixels,
    pub weight: FontWeight,
    /// Multiple of the font size, as the design records it.
    pub line_height: f32,
}

impl TypeScale {
    const fn new(size: f32, weight: FontWeight, line_height: f32) -> Self {
        Self {
            size: px(size),
            weight,
            line_height,
        }
    }

    /// The resolved line box.
    pub fn leading(self) -> Pixels {
        px(f32::from(self.size) * self.line_height)
    }
}

/// Hero title — `"Моя волна"` (§4.1).
pub const TEXT_HERO: TypeScale = TypeScale::new(26., FontWeight::BOLD, 1.15);
/// The hero title one step down, for a card too narrow to carry the full one.
///
/// The row `Board - Liked Card Responsive States` adds to the scale: its
/// compact Liked card draws the title at 20/700 where the wide one draws 24/700.
/// A token rather than a literal at the card, because the design names the
/// step, and its own row rather than a reuse of [`TEXT_PAGE_TITLE`] because 18
/// and 20 are a visible step apart on the one element a narrow card leads with.
pub const TEXT_HERO_COMPACT: TypeScale = TypeScale::new(20., FontWeight::BOLD, 1.15);
/// Page title in the header (§3).
pub const TEXT_PAGE_TITLE: TypeScale = TypeScale::new(18., FontWeight::BOLD, 1.2);
/// Shelf and section titles (§4.2, §4.3).
pub const TEXT_SECTION_TITLE: TypeScale = TypeScale::new(15., FontWeight::BOLD, 1.2);
/// The title of a loading, empty or failure state (§12.4).
///
/// The one row the loaders-and-empty-states board adds to the scale. It is a
/// token rather than a literal at the component because the design names it,
/// and it is not folded into [`TEXT_BODY_STRONG`] because 14 and 13 are a
/// visible pixel apart at the one place a screen has nothing else on it.
pub const TEXT_STATE_TITLE: TypeScale = TypeScale::new(14., FontWeight::SEMIBOLD, 1.2);
/// Emphatic body: an active tab, a pill label, a name (§5, §6, §7).
pub const TEXT_BODY_STRONG: TypeScale = TypeScale::new(13., FontWeight::SEMIBOLD, 1.35);
/// Row primary text (§4.3).
pub const TEXT_BODY_MEDIUM: TypeScale = TypeScale::new(13., FontWeight::MEDIUM, 1.35);
/// Plain body: an idle tab, a menu item, a select value (§5, §6, §7).
pub const TEXT_BODY: TypeScale = TypeScale::new(13., FontWeight::NORMAL, 1.35);
/// A selected segmented-control label (§6).
pub const TEXT_SMALL_STRONG: TypeScale = TypeScale::new(12., FontWeight::SEMIBOLD, 1.35);
/// Row secondary text, subtitles, chips, counts (§4.2, §4.3, §5).
pub const TEXT_SMALL: TypeScale = TypeScale::new(12., FontWeight::NORMAL, 1.35);
/// Player elapsed/total and the popover login line (§7, §8).
pub const TEXT_MICRO: TypeScale = TypeScale::new(11., FontWeight::NORMAL, 1.3);
/// The seek popups' label (§7, `Board - Player States`, state «Наведение на
/// шкалу»). Line-height 1 because the pill is a fixed 20 px box that centres
/// its own text: a 1.3 line box would be 14 px tall inside it and centre
/// nothing.
pub const TEXT_MICRO_STRONG: TypeScale = TypeScale::new(11., FontWeight::BOLD, 1.);
/// Rail avatar initials (§2). Line-height 1: the box is the avatar.
pub const TEXT_INITIALS_S: TypeScale = TypeScale::new(12., FontWeight::SEMIBOLD, 1.);
/// Popover and Settings avatar initials (§6, §7).
pub const TEXT_INITIALS_M: TypeScale = TypeScale::new(13., FontWeight::SEMIBOLD, 1.);

// --- Colour tokens (§1, "Colour") -----------------------------------------

/// The resolved colour palette for one appearance.
///
/// A value, not a lookup: resolving happens once, when the theme changes, so a
/// call site reads a plain colour and cannot forget to branch on the appearance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub bg_shell: Hsla,
    pub bg_surface: Hsla,
    pub bg_sunken: Hsla,
    pub bg_player: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub text_on_dark: Hsla,
    pub text_on_dark_dim: Hsla,
    pub accent: Hsla,
    /// The liked state of a like control, and nothing else.
    ///
    /// Theme-independent on purpose: the heart is drawn on `bg_surface`, on
    /// `bg_sunken` and on the always-dark `bg_player`, and one value clears
    /// WCAG's 3:1 for a graphical object on all six of those grounds — 4.32:1
    /// on `#FFFFFF`, 3.93:1 on `#F4F4F4`, 3.98:1 on `#1C1B19`, 3.68:1 on
    /// `#232220`, 3.89:1 on `#1F1D1A` and 4.47:1 on `#0F0E0D`. A themed pair
    /// would need a second value that no surface is asking for.
    ///
    /// Separate from [`Tokens::accent`], which already means transport and
    /// active — the play button, the selected tab pill, the progress fill. A
    /// liked row painted in the accent reads as a selected row.
    pub like_active: Hsla,
    pub logo: Hsla,
    pub border_hairline: Hsla,
    pub divider: Hsla,
    pub hover_overlay: Hsla,
    pub cover_placeholder: Hsla,
    /// The scrim drawn over cover artwork to carry the hover play glyph.
    ///
    /// Theme-independent, like [`Tokens::like_active`] and for the same kind
    /// of reason: it does not darken a surface, it darkens *artwork*, and the
    /// artwork is whatever the album cover happens to be in either
    /// appearance. A themed pair would be answering a question the artwork
    /// never asks. At 35% black it takes any cover far enough down for white
    /// to clear 4.5:1 on it.
    ///
    /// Distinct from [`Tokens::chip_surface`], whose dark value is the same
    /// 35% black by coincidence. That one is a surface a chip sits on and is
    /// themed; conflating them would give this one a light value of
    /// `#FFFFFF99`, a white scrim under a white glyph.
    pub cover_scrim: Hsla,
    /// The destructive item in a context menu — its label and its glyph.
    ///
    /// Themed, unlike [`Tokens::like_active`]: this one is *text*, so it has to
    /// clear WCAG's 4.5:1 against the popup's own ground, and the popup's
    /// ground is `bg_surface`, which flips. `#C43E2F` on `#FFFFFF` and
    /// `#E06A5C` on `#1C1B19` are the pair the design gives (`Board - Context
    /// Menus` note 4); either value on the other appearance's surface falls
    /// under the threshold.
    ///
    /// Separate from [`Tokens::like_active`], which is also red: that one is a
    /// filled heart, a graphical object at 3:1 that means *you like this*, and
    /// a destructive action painted in it would say the opposite of what it
    /// does.
    pub danger: Hsla,
    /// The dark pill behind a card's «⋯» and heart controls, over artwork
    /// (`Board - Context Menus` note 2, `Board - Entity Cards`).
    ///
    /// Theme-independent, like [`Tokens::cover_scrim`] and for the same reason:
    /// it is a fill drawn on top of somebody's album art, not a surface of the
    /// app, so the ground under it is whatever that cover happens to be and is
    /// the same in both appearances. A themed pair would flip the pill to a
    /// pale fill in light mode over a cover that is still whatever colour it
    /// was, and the white glyph on it would vanish.
    ///
    /// Not `text_primary` at an opacity, though the light value of
    /// `text_primary` is the same `#1A1A1A`: that coincidence holds only in
    /// light mode, and a control that took its fill from a *text* token would
    /// become a near-white pill the moment the theme flipped — a fill and a
    /// text colour are different roles that happen to share a hex.
    pub card_control: Hsla,
    /// The same fill at full opacity, for the «⋯» of a card whose menu is open.
    ///
    /// `Board - Context Menus` note 2: while the menu is open its trigger stays
    /// fully visible. It is a second token rather than the same colour with the
    /// alpha adjusted at the call site, because a call site that computed
    /// `card_control.opacity(1.)` would be deciding a design value in `render`,
    /// where no test can read it.
    pub card_control_open: Hsla,
    /// The track menu's drop shadow, paired with
    /// [`MENU_SHADOW_OFFSET_Y`] and [`MENU_SHADOW_BLUR`].
    ///
    /// Theme-independent: a shadow is cast light, and it reads on both
    /// appearances at 20% black — over `bg_shell` in light, and in dark over a
    /// ground already darker than it is, where it does almost nothing and is
    /// not meant to.
    pub menu_shadow: Hsla,
    /// The scrollbar thumb, and the same thumb under the pointer (design §13).
    ///
    /// Themed: a thumb is drawn over `bg_surface`, so it is black at an alpha
    /// in light and white at the same alpha in dark. Not `toggle_off`, whose
    /// alphas happen to be close — that token is a switch's off state, and a
    /// thumb that borrowed it would move the day the switch was retuned.
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_hover: Hsla,
    pub surface_raise: Hsla,
    pub chip_surface: Hsla,
    pub toggle_off: Hsla,
    pub hero_a: Hsla,
    pub hero_b: Hsla,
    pub transparent: Hsla,
}

impl Tokens {
    pub fn light() -> Self {
        Self {
            bg_shell: rgb(0xE6E6E6).into(),
            bg_surface: rgb(0xFFFFFF).into(),
            bg_sunken: rgb(0xF4F4F4).into(),
            bg_player: rgb(0x1F1D1A).into(),
            text_primary: rgb(0x1A1A1A).into(),
            text_secondary: rgb(0x666666).into(),
            text_tertiary: rgb(0x8A8A8A).into(),
            text_on_dark: rgb(0xF2F0EC).into(),
            text_on_dark_dim: rgb(0x9C978E).into(),
            accent: rgb(0xFED42B).into(),
            like_active: rgb(0xE5342A).into(),
            logo: rgb(0xD3C417).into(),
            border_hairline: rgba(0x0000001A).into(),
            divider: rgba(0x00000014).into(),
            hover_overlay: rgba(0x0000000D).into(),
            cover_placeholder: rgb(0xDCDCDC).into(),
            cover_scrim: rgba(0x00000059).into(),
            danger: rgb(0xC43E2F).into(),
            card_control: rgba(0x1A1A1AE6).into(),
            card_control_open: rgb(0x1A1A1A).into(),
            menu_shadow: rgba(0x00000033).into(),
            scrollbar_thumb: rgba(0x00000033).into(),
            scrollbar_thumb_hover: rgba(0x00000059).into(),
            surface_raise: rgba(0x00000014).into(),
            chip_surface: rgba(0xFFFFFF99).into(),
            toggle_off: rgba(0x00000026).into(),
            hero_a: rgb(0xFFE6A0).into(),
            hero_b: rgb(0xF3F1EC).into(),
            transparent: rgba(0x00000000).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg_shell: rgb(0x141312).into(),
            bg_surface: rgb(0x1C1B19).into(),
            bg_sunken: rgb(0x232220).into(),
            bg_player: rgb(0x0F0E0D).into(),
            text_primary: rgb(0xF2F0EC).into(),
            text_secondary: rgb(0x9C978E).into(),
            text_tertiary: rgb(0x75716A).into(),
            text_on_dark: rgb(0xF2F0EC).into(),
            text_on_dark_dim: rgb(0x9C978E).into(),
            accent: rgb(0xFED42B).into(),
            like_active: rgb(0xE5342A).into(),
            logo: rgb(0xD3C417).into(),
            border_hairline: rgba(0xFFFFFF1F).into(),
            divider: rgba(0xFFFFFF14).into(),
            hover_overlay: rgba(0xFFFFFF0D).into(),
            cover_placeholder: rgb(0x2A2926).into(),
            cover_scrim: rgba(0x00000059).into(),
            danger: rgb(0xE06A5C).into(),
            card_control: rgba(0x1A1A1AE6).into(),
            card_control_open: rgb(0x1A1A1A).into(),
            menu_shadow: rgba(0x00000033).into(),
            scrollbar_thumb: rgba(0xFFFFFF33).into(),
            scrollbar_thumb_hover: rgba(0xFFFFFF59).into(),
            surface_raise: rgba(0xFFFFFF1A).into(),
            chip_surface: rgba(0x00000059).into(),
            toggle_off: rgba(0xFFFFFF29).into(),
            hero_a: rgb(0x4A3F14).into(),
            hero_b: rgb(0x1C1B19).into(),
            transparent: rgba(0x00000000).into(),
        }
    }
}

/// The palette in effect, held as a global so a widget can read it from the
/// context it already has instead of taking it as a builder argument.
///
/// Globals are not auto-tracked, so this value alone cannot repaint anything.
/// It is written only by the theme command in `packages/desktop`, which notifies
/// in the same method; the root view reads that entity in `render`, so the
/// notify repaints the window's view tree and every widget re-reads this global
/// on the way through.
struct ActiveTokens(Tokens);

impl Global for ActiveTokens {}

/// The resolved palette. Callable from `Render::render`, whose `&mut Context<T>`
/// derefs to `App`, and from `RenderOnce::render`, which receives `&mut App`.
///
/// Falls back to the light palette before the theme has published one, which is
/// the state a widget rendered from a bare test context is in.
pub fn tokens(cx: &App) -> Tokens {
    cx.try_global::<ActiveTokens>()
        .map_or_else(Tokens::light, |active| active.0)
}

/// Publish a resolved palette.
///
/// Has exactly one call site, inside the theme command that notifies: writing it
/// from anywhere else changes colours with nothing scheduling a repaint.
pub fn publish_tokens(tokens: Tokens, cx: &mut App) {
    cx.set_global(ActiveTokens(tokens));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every themed token differs between the appearances, and every
    /// theme-independent one does not. A token that is the same in both by
    /// accident is a missing dark value.
    #[test]
    fn the_two_palettes_agree_only_where_the_design_says_they_do() {
        let light = Tokens::light();
        let dark = Tokens::dark();

        let shared = [
            (light.text_on_dark, dark.text_on_dark),
            (light.text_on_dark_dim, dark.text_on_dark_dim),
            (light.accent, dark.accent),
            (light.like_active, dark.like_active),
            (light.logo, dark.logo),
            (light.transparent, dark.transparent),
            (light.cover_scrim, dark.cover_scrim),
            (light.card_control, dark.card_control),
            (light.card_control_open, dark.card_control_open),
            (light.menu_shadow, dark.menu_shadow),
        ];
        for (a, b) in shared {
            assert_eq!(a, b, "a theme-independent token was themed");
        }

        let themed = [
            (light.bg_shell, dark.bg_shell),
            (light.bg_surface, dark.bg_surface),
            (light.bg_sunken, dark.bg_sunken),
            (light.bg_player, dark.bg_player),
            (light.text_primary, dark.text_primary),
            (light.text_secondary, dark.text_secondary),
            (light.text_tertiary, dark.text_tertiary),
            (light.danger, dark.danger),
            (light.border_hairline, dark.border_hairline),
            (light.divider, dark.divider),
            (light.hover_overlay, dark.hover_overlay),
            (light.cover_placeholder, dark.cover_placeholder),
            (light.surface_raise, dark.surface_raise),
            (light.scrollbar_thumb, dark.scrollbar_thumb),
            (light.scrollbar_thumb_hover, dark.scrollbar_thumb_hover),
            (light.chip_surface, dark.chip_surface),
            (light.toggle_off, dark.toggle_off),
            (light.hero_a, dark.hero_a),
            (light.hero_b, dark.hero_b),
        ];
        for (a, b) in themed {
            assert_ne!(a, b, "a themed token fell back to its light value");
        }
    }

    #[test]
    fn the_type_scale_resolves_a_line_box() {
        assert_eq!(TEXT_HERO.leading(), px(26. * 1.15));
        assert_eq!(TEXT_INITIALS_S.leading(), px(12.));
    }
}
