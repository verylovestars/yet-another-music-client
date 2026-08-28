/// The screens reachable in the app.
///
/// GPUI has no router, so the active screen is a value owned by
/// [`AppVm`](crate::viewmodel::AppVm) rather than a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    Home,
    /// Its own destination rather than a field in every other header: the view
    /// is root-owned, so the query survives leaving and re-entering.
    Search,
    Collection,
    /// Reachable both from the rail and from the account menu; both entry
    /// points set this same value, so both light the same rail item.
    Settings,
}

impl Route {
    /// The routes the rail offers, in order — Главное, Поиск, Коллекция,
    /// Настройки.
    pub const IN_NAVBAR: &'static [Self] =
        &[Self::Home, Self::Search, Self::Collection, Self::Settings];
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

    /// Search and Settings are rail destinations, second and fourth. The order
    /// is pinned because the rail draws it and the design fixes it — a test that
    /// stopped checking the order to accommodate a new item would be worth
    /// nothing.
    #[test]
    fn the_rail_offers_four_destinations_in_the_designed_order() {
        assert_eq!(
            Route::IN_NAVBAR,
            &[
                Route::Home,
                Route::Search,
                Route::Collection,
                Route::Settings
            ]
        );
    }
}
