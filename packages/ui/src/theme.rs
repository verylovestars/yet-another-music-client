//! Design tokens ported from the stylesheet the Dioxus build used.
//!
//! The old stylesheet set `html { font-size: 14px }`, so every `rem` token was
//! worth 14px rather than the browser default of 16. GPUI has no cascade, so the
//! tokens are resolved to absolute pixels here and the original `rem` value is
//! kept in a comment next to each one.

use gpui::{Hsla, Pixels, Rgba, hsla, px, rgb, rgba};

pub const FONT_FAMILY: &str = "Helvetica";

pub const SPACE_XXS: Pixels = px(3.5); // 0.25rem
pub const SPACE_XS: Pixels = px(7.); // 0.5rem
pub const SPACE_S: Pixels = px(8.4); // 0.6rem
pub const SPACE_M: Pixels = px(10.5); // 0.75rem
pub const SPACE_L: Pixels = px(21.); // 1.5rem
pub const SPACE_XL: Pixels = px(24.5); // 1.75rem
pub const SPACE_XXL: Pixels = px(28.); // 2rem

pub const RADIUS_XS: Pixels = px(3.5); // 0.25rem
pub const RADIUS_S: Pixels = px(5.25); // 0.375rem
pub const RADIUS_M: Pixels = px(7.); // 0.5rem
pub const RADIUS_L: Pixels = px(10.5); // 0.75rem
pub const RADIUS_XL: Pixels = px(14.); // 1rem

pub const NAVBAR_WIDTH: Pixels = px(72.); // --navbar-collapsed-width
/// Pushes the navbar clear of the macOS traffic lights, like `#navbar { margin-top: 3rem }` did.
pub const NAVBAR_TOP_INSET: Pixels = px(42.); // 3rem
pub const PLAYER_BAR_HEIGHT: Pixels = px(70.); // 5rem

pub const ICON_SIZE: Pixels = px(35.); // 2.5rem
pub const ICON_SIZE_XXS: Pixels = px(17.5); // 1.25rem
pub const NAV_ICON_SIZE: Pixels = px(21.); // 1.5rem
pub const AVATAR_SIZE: Pixels = px(31.5); // 2.25rem
pub const COVER_SIZE: Pixels = px(52.5); // 3.75rem

pub const FONT_SIZE_BASE: Pixels = px(14.);
pub const FONT_SIZE_HEADLINE_XL: Pixels = px(17.5); // 1.25rem
pub const FONT_SIZE_HEADLINE_S: Pixels = px(16.1); // 1.15rem
pub const FONT_SIZE_HEADLINE_XS: Pixels = px(14.); // 1rem

/// Height the sticky page header occupies, mirroring `--sticky-header-height`.
pub const STICKY_HEADER_HEIGHT: Pixels = px(112.); // 5rem + 1.5rem * 2

pub fn background() -> Rgba {
    rgb(0xe6e6e6)
}

/// [`background`] at zero alpha. Gradients must fade towards this rather than a
/// bare transparent black, which GPUI would interpolate through dark greys.
pub fn background_transparent() -> Hsla {
    Hsla {
        a: 0.,
        ..background().into()
    }
}

/// `--route-outlet-background-color`
pub fn content_background() -> Rgba {
    rgb(0xffffff)
}

/// `--outline-color-primary-disabled`
pub fn outline_disabled() -> Rgba {
    rgba(0x0000001a)
}

pub fn primary() -> Rgba {
    rgb(0xfed42b)
}

/// `--logo-color`
pub fn logo() -> Rgba {
    rgb(0xd3c417)
}

pub fn text_primary() -> Rgba {
    rgb(0x1a1a1a)
}

pub fn nav_link_idle() -> Rgba {
    rgb(0x666666)
}

pub fn nav_link_active() -> Rgba {
    rgb(0x1a1a1a)
}

/// `--player-average-color-background`
pub fn player_background() -> Hsla {
    hsla(26. / 360., 0.6, 0.6, 1.)
}

/// `--text-secondary-enabled-color`
pub fn player_title() -> Hsla {
    hsla(0., 0., 1., 0.5)
}

/// `--text-hovered-color`
pub fn player_artist() -> Hsla {
    hsla(0., 0., 0.9, 1.)
}

/// `gainsboro`, the cover art placeholder colour.
pub fn cover_placeholder() -> Rgba {
    rgb(0xdcdcdc)
}

pub fn hover_overlay() -> Rgba {
    rgba(0x0000000d)
}

pub fn active_overlay() -> Rgba {
    rgba(0x0000001a)
}

/// `--text-secondary-color`, for supporting copy inside menus.
pub fn text_secondary() -> Rgba {
    rgb(0x666666)
}

/// Provisional notes on stub surfaces. Deliberately the same muted grey as other
/// supporting copy rather than a warning colour — an unwired picker is not a
/// failure and must not read as one.
pub fn text_provisional() -> Rgba {
    rgb(0x8a8a8a)
}

/// Surface colour for popovers and menus.
pub fn menu_background() -> Rgba {
    rgb(0xffffff)
}

/// Hairline between menu groups.
pub fn divider() -> Rgba {
    rgba(0x00000014)
}

/// Backing for an informational strip on the player bar. Deliberately a neutral
/// wash of the bar itself rather than a warning colour — a preview limit is not
/// a fault.
pub fn notice_overlay() -> Rgba {
    rgba(0x00000026)
}
