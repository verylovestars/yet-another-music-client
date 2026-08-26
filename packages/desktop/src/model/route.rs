/// The screens reachable in the app.
///
/// GPUI has no router, so the active screen is a value owned by
/// [`AppVm`](crate::viewmodel::AppVm) rather than a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    Home,
    Collection,
    /// Reachable both from the rail and from the account menu; both entry
    /// points set this same value, so both light the same rail item.
    Settings,
}

impl Route {
    /// The routes the rail offers, in order — Главное, Коллекция, Настройки.
    pub const IN_NAVBAR: &'static [Self] = &[Self::Home, Self::Collection, Self::Settings];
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

    /// Settings is a rail destination, third and last. The order is pinned
    /// because the rail draws it and the design fixes it.
    #[test]
    fn the_rail_offers_three_destinations_in_the_designed_order() {
        assert_eq!(
            Route::IN_NAVBAR,
            &[Route::Home, Route::Collection, Route::Settings]
        );
    }
}
