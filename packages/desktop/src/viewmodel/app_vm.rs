use gpui::{Context, EventEmitter};

use crate::model::Route;

/// Root-scoped navigation state.
///
/// Owned by the window's root view and read by the navbar and the route outlet,
/// which is why it is an entity rather than a field on `AppLayout`.
#[derive(Debug, Default)]
pub struct AppVm {
    route: Route,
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

    /// Command: switch the visible route.
    ///
    /// Notifying only on a real change keeps a repeated click on the active
    /// navbar link from scheduling a redundant frame.
    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route == route {
            return;
        }

        self.route = route;
        cx.notify();
        cx.emit(RouteChanged(route));
    }
}
