use serde::{Deserialize, Serialize};

/// What the user picked in the Appearance control.
///
/// Three modes, exactly as the design names them (§6, §7). Two of them are an
/// answer on their own; the third defers to the operating system.
///
/// Serialised under the same names [`ThemeMode::id`] returns, so the preference
/// file reads by eye and the two spellings cannot drift apart — a unit test in
/// `model::preferences` pins them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    /// Every mode, in the order the Settings segmented control lists them (§6).
    pub const ALL: &'static [Self] = &[Self::System, Self::Light, Self::Dark];

    /// The Russian label, verbatim from the design (§6).
    ///
    /// These agree with `тема` and are therefore feminine. The account popover
    /// (§7) names the same three modes in the neuter, which is a separate
    /// surface with its own copy.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Системная",
            Self::Light => "Светлая",
            Self::Dark => "Тёмная",
        }
    }

    /// The Russian label for the account popover (§7).
    ///
    /// Neuter, to agree with `Оформление`, as against [`ThemeMode::label`]'s
    /// feminine forms which agree with `тема`. Only `"Системное"` is drawn in
    /// the design; the other two are inferred to match its gender. Two spellings
    /// of three modes is what the design asks for, so both live here rather than
    /// one being derived from the other at a call site.
    #[must_use]
    pub fn label_neuter(self) -> &'static str {
        match self {
            Self::System => "Системное",
            Self::Light => "Светлое",
            Self::Dark => "Тёмное",
        }
    }

    /// A stable identifier, for anything that has to name a mode outside the UI.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// The appearance this mode resolves to, given what the system is currently
    /// set to. An explicit mode ignores the system entirely.
    #[must_use]
    pub fn resolve(self, system: Appearance) -> Appearance {
        match self {
            Self::System => system,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }
}

/// A resolved appearance. There are exactly two, so there is nothing else a
/// mode could resolve to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

impl Appearance {
    #[must_use]
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constructed with no `App`, `Window` or `Context` — the point of the layer.
    #[test]
    fn the_labels_are_the_designs_three_russian_names() {
        assert_eq!(ThemeMode::System.label(), "Системная");
        assert_eq!(ThemeMode::Light.label(), "Светлая");
        assert_eq!(ThemeMode::Dark.label(), "Тёмная");
    }

    #[test]
    fn every_mode_is_listed_once() {
        assert_eq!(ThemeMode::ALL.len(), 3);
        for mode in ThemeMode::ALL {
            assert_eq!(
                ThemeMode::ALL.iter().filter(|m| *m == mode).count(),
                1,
                "{mode:?} is listed twice"
            );
        }
    }

    #[test]
    fn an_explicit_mode_ignores_the_system() {
        for system in [Appearance::Light, Appearance::Dark] {
            assert_eq!(ThemeMode::Light.resolve(system), Appearance::Light);
            assert_eq!(ThemeMode::Dark.resolve(system), Appearance::Dark);
        }
    }

    #[test]
    fn the_system_mode_follows_the_system() {
        assert_eq!(
            ThemeMode::System.resolve(Appearance::Dark),
            Appearance::Dark
        );
        assert_eq!(
            ThemeMode::System.resolve(Appearance::Light),
            Appearance::Light
        );
    }

    #[test]
    fn the_default_mode_follows_the_system() {
        assert_eq!(ThemeMode::default(), ThemeMode::System);
    }
}
