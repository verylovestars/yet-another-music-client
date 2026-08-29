use ymapi::ContextRef;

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
    /// One playlist or album, and the first route that is *about something*.
    ///
    /// Reached from content rather than from the rail, so it is deliberately not
    /// in [`Route::IN_NAVBAR`]. The identity travels **inside** the route rather
    /// than beside it: a `route` plus a separate `Option<ContextRef>` field can
    /// be constructed disagreeing with itself — "Settings, and also a playlist" —
    /// and one enum makes that unrepresentable.
    ///
    /// `Copy` survives because [`ContextRef`] is two integers, so
    /// `AppVm::navigate`'s "notify only on a real change" comparison still costs
    /// nothing.
    Context(ContextRef),
}

impl Route {
    /// Whether the rail can show this route as its own destination.
    ///
    /// The rail lights the destination the user came *from* while a non-rail
    /// route shows, so this is the question `AppVm` asks before it records an
    /// origin and the question the rail asks before it compares itself to the
    /// showing route.
    #[must_use]
    pub fn is_rail_destination(self) -> bool {
        Self::IN_NAVBAR.contains(&self)
    }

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

    /// A playlist is a route but never a rail destination, so the rail's list
    /// is unchanged by it and the shell has one question to ask about any route.
    #[test]
    fn a_playlist_is_a_route_but_not_a_destination() {
        let playlist = Route::Context(ContextRef::Playlist {
            uid: 139954184,
            kind: 1632,
        });

        assert!(!playlist.is_rail_destination());
        assert!(!Route::IN_NAVBAR.contains(&playlist));
        for destination in Route::IN_NAVBAR {
            assert!(destination.is_rail_destination());
        }
    }

    /// Two entities are two different routes, which is what makes navigating
    /// between them a change the shell notices.
    #[test]
    fn the_identity_is_part_of_the_route() {
        let one = Route::Context(ContextRef::Album { id: 1 });
        let other = Route::Context(ContextRef::Album { id: 2 });

        assert_ne!(one, other);
        assert_eq!(one, Route::Context(ContextRef::Album { id: 1 }));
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
