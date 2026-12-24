use gpui::{Context, EventEmitter};

use crate::model::Route;

/// Root-scoped navigation state.
///
/// Owned by the window's root view and read by the navbar and the route outlet,
/// which is why it is an entity rather than a field on `AppLayout`.
#[derive(Debug, Default)]
pub struct AppVm {
    route: Route,
    /// The last rail destination the user was on.
    ///
    /// Not history: there is exactly one level of detail in this app, so a stack
    /// whose depth is always one would be a stack in name only. This is the
    /// answer to two questions that must never disagree — which pill the rail
    /// lights while a non-rail route shows, and where the back control goes.
    origin: Route,
}

/// Emitted when the visible route actually changes.
///
/// A typed event rather than an observation because the reaction is a one-shot
/// side effect — moving keyboard focus — not a repaint, and because it has to
/// carry which route was arrived at. Emitting it here rather than focusing on
/// one caller's path is what makes the guarantee structural: every navigation
/// goes through [`AppVm::navigate`], including the account menu's rows and any
/// caller not yet written.
#[derive(Debug, Clone, Copy)]
pub struct RouteChanged(pub Route);

impl EventEmitter<RouteChanged> for AppVm {}

impl AppVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn route(&self) -> Route {
        self.route
    }

    /// The rail destination that is showing, or that the showing route was
    /// reached from.
    ///
    /// The rail asks this rather than comparing against [`AppVm::route`]
    /// directly, so exactly one pill is lit in every state: a route that is not
    /// a destination would otherwise light none.
    pub fn rail_route(&self) -> Route {
        if self.route.is_rail_destination() {
            self.route
        } else {
            self.origin
        }
    }

    /// Command: switch the visible route.
    ///
    /// Notifying only on a real change keeps a repeated click on the active
    /// navbar link from scheduling a redundant frame.
    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route == route {
            return;
        }

        // Recorded before the move, and only for a destination the rail can
        // show: leaving one playlist for another must not make the first one the
        // place "back" returns to, because the rail cannot represent it and the
        // user never chose it as a place to be.
        if self.route.is_rail_destination() {
            self.origin = self.route;
        }

        self.route = route;
        cx.notify();
        cx.emit(RouteChanged(route));
    }

    /// Command: leave a non-rail route for the destination it was opened from.
    ///
    /// A no-op on a rail destination, which is what makes it safe to bind to a
    /// control that may outlive the route that drew it.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.route.is_rail_destination() {
            return;
        }

        self.navigate(self.origin, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};
    use ya_music::{PlaylistId, TracklistId};

    use super::*;

    const PLAYLIST: Route = Route::Context(TracklistId::Playlist(PlaylistId {
        owner_uid: 139954184,
        kind: 1632,
    }));
    const ALBUM: Route = Route::Context(TracklistId::Album(43481949));

    /// Back returns where the user actually was, not to a hardcoded Home.
    #[gpui::test]
    fn back_returns_to_the_destination_the_detail_was_opened_from(cx: &mut TestAppContext) {
        let app = cx.update(|cx| cx.new(|_| AppVm::new()));

        cx.update(|cx| {
            app.update(cx, |app: &mut AppVm, cx| {
                app.navigate(Route::Collection, cx);
                app.navigate(PLAYLIST, cx);
            });
        });

        app.read_with(cx, |app: &AppVm, _| {
            assert_eq!(app.route(), PLAYLIST);
            assert_eq!(
                app.rail_route(),
                Route::Collection,
                "the rail must light the destination the playlist was opened from"
            );
        });

        cx.update(|cx| app.update(cx, |app: &mut AppVm, cx| app.back(cx)));

        app.read_with(cx, |app: &AppVm, _| {
            assert_eq!(app.route(), Route::Collection)
        });
    }

    /// The Liked screen is the second non-rail route, and it needs **no change
    /// to `AppVm`**: the origin machinery `Route::Context` already uses answers
    /// every question about it. This test is what pins that — a future edit that
    /// special-cased Liked here would have to delete it.
    #[gpui::test]
    fn liked_returns_to_the_destination_it_was_opened_from(cx: &mut TestAppContext) {
        let app = cx.update(|cx| cx.new(|_| AppVm::new()));

        cx.update(|cx| {
            app.update(cx, |app: &mut AppVm, cx| {
                app.navigate(Route::Collection, cx);
                app.navigate(Route::Liked, cx);
            });
        });

        app.read_with(cx, |app: &AppVm, _| {
            assert_eq!(app.route(), Route::Liked);
            assert_eq!(
                app.rail_route(),
                Route::Collection,
                "the rail must light the destination the Liked screen was opened from"
            );
            assert_eq!(
                app.rail_route().title(),
                "Коллекция",
                "the crumb must name where back goes"
            );
        });

        cx.update(|cx| app.update(cx, |app: &mut AppVm, cx| app.back(cx)));

        app.read_with(cx, |app: &AppVm, _| {
            assert_eq!(app.route(), Route::Collection);
            assert_eq!(app.rail_route(), Route::Collection);
        });
    }

    /// One detail route to another leaves the origin alone: the first playlist
    /// was never a place the rail could show, so "back" must not land on it.
    #[gpui::test]
    fn one_detail_route_to_another_keeps_the_origin(cx: &mut TestAppContext) {
        let app = cx.update(|cx| cx.new(|_| AppVm::new()));

        cx.update(|cx| {
            app.update(cx, |app: &mut AppVm, cx| {
                app.navigate(PLAYLIST, cx);
                app.navigate(ALBUM, cx);
            });
        });

        app.read_with(cx, |app: &AppVm, _| {
            assert_eq!(app.route(), ALBUM);
            assert_eq!(app.rail_route(), Route::Home);
        });

        cx.update(|cx| app.update(cx, |app: &mut AppVm, cx| app.back(cx)));

        app.read_with(cx, |app: &AppVm, _| assert_eq!(app.route(), Route::Home));
    }

    /// Exactly one pill is lit in every state there is.
    #[gpui::test]
    fn some_rail_destination_is_always_showing(cx: &mut TestAppContext) {
        let app = cx.update(|cx| cx.new(|_| AppVm::new()));

        for route in [
            Route::Home,
            Route::Search,
            Route::Collection,
            Route::Settings,
            PLAYLIST,
            ALBUM,
            Route::Liked,
        ] {
            cx.update(|cx| app.update(cx, |app: &mut AppVm, cx| app.navigate(route, cx)));

            app.read_with(cx, |app: &AppVm, _| {
                assert!(
                    app.rail_route().is_rail_destination(),
                    "no pill would be lit while {route:?} is showing"
                );
            });
        }
    }

    /// Back from a rail destination is inert rather than a jump to the previous
    /// one: the control is not drawn there, and a stray call must not navigate.
    #[gpui::test]
    fn back_from_a_rail_destination_does_nothing(cx: &mut TestAppContext) {
        let app = cx.update(|cx| cx.new(|_| AppVm::new()));

        cx.update(|cx| {
            app.update(cx, |app: &mut AppVm, cx| {
                app.navigate(Route::Settings, cx);
                app.back(cx);
            });
        });

        app.read_with(cx, |app: &AppVm, _| {
            assert_eq!(app.route(), Route::Settings)
        });
    }
}
