/// The screens reachable from the navbar.
///
/// GPUI has no router, so the active screen is a value owned by
/// [`AppVm`](crate::viewmodel::AppVm) rather than a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    Home,
    Collection,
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
}
