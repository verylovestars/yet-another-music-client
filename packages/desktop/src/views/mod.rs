mod page;
pub use page::{route_page, windowed_route_page};

mod home;
pub use home::Home;

mod collection;
pub use collection::Collection;
#[cfg(test)]
pub(crate) fn collection_copy() -> &'static [&'static str] {
    collection::COPY
}

mod settings;
pub use settings::Settings;
#[cfg(test)]
pub(crate) use settings::{AccountAction, QualityControl, account_row, quality_control};
