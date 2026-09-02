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
    /// The account's liked tracks, and the first route that is *not* about
    /// something: there is exactly one liked library per account, so a
    /// parameter here would be a field with one legal value that could still be
    /// constructed wrong.
    ///
    /// Reached from the Collection Overview's `Мне нравится` card rather than
    /// from the rail, so — like [`Route::Context`] — it is deliberately not in
    /// [`Route::IN_NAVBAR`]: the rail keeps lighting the destination it was
    /// opened from, and back returns there, with no new navigation mechanism.
    Liked,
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

    /// The rail destination's own name, as a header crumb states it.
    ///
    /// A screen reached from content names the destination its back control
    /// returns to, so the crumb, the lit pill and back all read one value and
    /// cannot disagree. Pure and `&'static str`-out, so it is unit-testable with
    /// no `App`, and it is the only place these four strings are written.
    ///
    /// A non-rail route answers with the destination it is drawn under, which is
    /// the same answer [`navbar_id`](crate::main) gives for it — the matches are
    /// total over `Route` because a route is one type.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Home | Self::Context(_) | Self::Liked => "Главное",
            Self::Search => "Поиск",
            Self::Collection => "Коллекция",
            Self::Settings => "Настройки",
        }
    }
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

    /// The liked tracks are a route but never a rail destination, so the rail's
    /// list is unchanged by it and no fifth pill appears.
    #[test]
    fn liked_is_a_route_but_not_a_destination() {
        assert!(!Route::Liked.is_rail_destination());
        assert!(!Route::IN_NAVBAR.contains(&Route::Liked));
        assert_eq!(
            Route::IN_NAVBAR.len(),
            4,
            "a non-rail route was added to the rail"
        );
    }

    /// Every destination the rail draws has a name a crumb can state, and the
    /// four are distinct — a duplicate would make the crumb ambiguous about
    /// where back goes.
    #[test]
    fn every_rail_destination_has_its_own_title() {
        let titles: Vec<&str> = Route::IN_NAVBAR
            .iter()
            .copied()
            .map(Route::title)
            .collect();

        assert_eq!(titles, ["Главное", "Поиск", "Коллекция", "Настройки"]);
        for title in &titles {
            assert!(!title.is_empty());
        }

        let mut unique = titles.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), titles.len(), "two destinations share a name");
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
