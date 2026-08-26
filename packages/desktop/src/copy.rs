//! Strings more than one surface renders.
//!
//! Copy that belongs to exactly one surface lives beside it. A string two or
//! three surfaces share lives here instead, so it cannot drift into three
//! slightly different spellings that a reader would have to find separately.

/// The label on every "try that again" control: the search failure, the Home
/// shelf failure and the Collection load failure all use it.
pub const RETRY: &str = "Повторить";
