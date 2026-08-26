/// The screens reachable in the app.
///
/// GPUI has no router, so the active screen is a value owned by
/// [`AppVm`](crate::viewmodel::AppVm) rather than a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    Home,
    Collection,
    /// Reached from the account menu, not from the navbar rail.
    Settings,
}

impl Route {
    /// The routes the navbar offers, in order.
    pub const IN_NAVBAR: &'static [Self] = &[Self::Home, Self::Collection];
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constructed with no `App`, `Window` or `Context` — the point of the layer.
    #[test]
    fn defaults_to_home() {
        assert_eq!(Route::default(), Route::Home);
        assert_ne!(Route::Home, Route::Collection);
    }

    #[test]
    fn settings_is_not_a_navbar_destination() {
        assert!(!Route::IN_NAVBAR.contains(&Route::Settings));
        assert_eq!(Route::IN_NAVBAR.len(), 2);
    }
}
