use std::borrow::Cow;

use anyhow::{Context as _, Result};
use gpui::{AssetSource, SharedString};
use rust_embed::RustEmbed;

/// Every image, icon and font the app renders is embedded in the binary and
/// looked up through this source, e.g. `svg().path("icons/heart.svg")`.
#[derive(RustEmbed)]
#[folder = "assets"]
#[include = "icons/*"]
#[include = "images/*"]
#[include = "fonts/*"]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::get(path).map(|file| file.data))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter(|p| p.starts_with(path))
            .map(|p| SharedString::from(p.to_string()))
            .collect())
    }
}

impl Assets {
    /// The four Inter weights the type scale needs, bundled rather than assumed
    /// installed. GPUI substitutes a missing family silently, so the app would
    /// otherwise look correct only on a machine that happens to have Inter.
    ///
    /// Four static files rather than one variable font: weight instancing is
    /// resolved by three different platform text systems, and static files have
    /// one behaviour everywhere.
    pub const FONTS: &'static [&'static str] = &[
        "fonts/Inter-Regular.ttf",
        "fonts/Inter-Medium.ttf",
        "fonts/Inter-SemiBold.ttf",
        "fonts/Inter-Bold.ttf",
    ];

    /// The bundled font bytes, in the order [`Assets::FONTS`] lists them.
    ///
    /// Fails rather than skipping a missing file: "the fonts did not load" and
    /// "the design is wrong" look identical on screen.
    pub fn fonts() -> Result<Vec<Cow<'static, [u8]>>> {
        Self::FONTS
            .iter()
            .map(|path| {
                Self.load(path)?
                    .with_context(|| format!("bundled font {path} is not embedded"))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_font_is_embedded() {
        let loaded = Assets::fonts().expect("all four weights are embedded");

        assert_eq!(loaded.len(), Assets::FONTS.len());
        for (path, bytes) in Assets::FONTS.iter().zip(&loaded) {
            assert!(!bytes.is_empty(), "{path} embedded as zero bytes");
        }
    }
}
