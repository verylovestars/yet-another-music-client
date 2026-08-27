use yandex_music::model::account::status::AccountStatus;

/// The account, reduced to what this app renders.
///
/// Exists so no other package imports the vendor's models, and so nothing that
/// reaches a view can carry a credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSummary {
    /// What to show in the account menu. Falls back through display name, full
    /// name and login before giving up.
    pub display_name: Option<String>,
    pub login: Option<String>,
    /// Whether the account actually holds a Plus subscription. The avatar's Plus
    /// ring is drawn from this and nothing else.
    pub has_plus: bool,
    /// Whether the service considers itself usable for this account at all.
    pub service_available: bool,
}

impl AccountSummary {
    /// The best available human-readable label, or `None` when the service gave
    /// us nothing to show.
    pub fn label(&self) -> Option<&str> {
        // Each candidate is filtered before the fallback, not after it. Filtering
        // the result of `or` instead lets a present-but-blank `display_name`
        // short-circuit and discard a perfectly good login, which is a real
        // shape: the service returns `""` for an account that never set a name.
        [self.display_name.as_deref(), self.login.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .find(|candidate| !candidate.is_empty())
    }
}

impl From<&AccountStatus> for AccountSummary {
    fn from(status: &AccountStatus) -> Self {
        let account = &status.account;

        Self {
            display_name: account
                .display_name
                .clone()
                .or_else(|| account.full_name.clone()),
            login: account.login.clone(),
            has_plus: status.plus.has_plus,
            service_available: account.service_available,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(display_name: Option<&str>, login: Option<&str>) -> AccountSummary {
        AccountSummary {
            display_name: display_name.map(str::to_string),
            login: login.map(str::to_string),
            has_plus: false,
            service_available: true,
        }
    }

    #[test]
    fn the_display_name_wins_over_the_login() {
        assert_eq!(summary(Some("Ada"), Some("ada@ya.ru")).label(), Some("Ada"));
    }

    #[test]
    fn the_login_is_the_fallback() {
        assert_eq!(summary(None, Some("ada@ya.ru")).label(), Some("ada@ya.ru"));
    }

    #[test]
    fn a_blank_label_is_treated_as_absent() {
        assert_eq!(summary(Some("   "), None).label(), None);
        assert_eq!(summary(None, None).label(), None);
        assert_eq!(summary(Some(""), Some("")).label(), None);
    }

    /// A blank display name must not discard the login.
    ///
    /// The service returns `""` rather than omitting the field for an account
    /// that never set a name, and the first version of this function filtered
    /// the result of `or` instead of each candidate — so `("", "ada@ya.ru")`
    /// yielded `None` and every surface drawing an account fell back to its
    /// unnamed placeholder while holding a usable login.
    #[test]
    fn a_blank_display_name_falls_through_to_the_login() {
        assert_eq!(
            summary(Some(""), Some("ada@ya.ru")).label(),
            Some("ada@ya.ru")
        );
        assert_eq!(
            summary(Some("   "), Some("ada@ya.ru")).label(),
            Some("ada@ya.ru")
        );
    }

    #[test]
    fn the_label_is_trimmed() {
        assert_eq!(summary(Some("  Ada  "), None).label(), Some("Ada"));
    }
}
