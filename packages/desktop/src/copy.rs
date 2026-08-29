//! Strings more than one surface renders.
//!
//! Copy that belongs to exactly one surface lives beside it. A string two or
//! three surfaces share lives here instead, so it cannot drift into three
//! slightly different spellings that a reader would have to find separately.

/// The label on every "try that again" control: the search failure, the Home
/// shelf failure and the Collection load failure all use it.
pub const RETRY: &str = "Повторить";

/// The line under every failure title: Search, Collection and the playlist
/// screen all draw the design's failure specimen (§12.4), whose detail says the
/// same thing on all three because the remedy is the same on all three.
pub const CONNECTION_HINT: &str = "Проверьте подключение и попробуйте ещё раз";
