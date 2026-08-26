use gpui::Context;

use crate::model::Route;

/// Root-scoped navigation state.
///
/// Owned by the window's root view and read by the navbar and the route outlet,
/// which is why it is an entity rather than a field on `AppLayout`.
#[derive(Debug, Default)]
pub struct AppVm {
    route: Route,
}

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
    }
}
