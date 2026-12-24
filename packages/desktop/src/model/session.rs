use std::fmt;

use ya_music::{AccessToken, Account as ServiceAccount, SignInFailure};

/// A bound account.
///
/// Cannot be constructed without a token, which is what makes
/// [`Session::Authenticated`] unrepresentable without one. The token is a
/// private field with no public accessor, so no view can reach it.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    summary: ServiceAccount,
    token: AccessToken,
}

impl Account {
    pub fn new(summary: ServiceAccount, token: AccessToken) -> Self {
        Self { summary, token }
    }

    pub fn summary(&self) -> &ServiceAccount {
        &self.summary
    }

    /// The token. Crate-internal on purpose: it exists for the ViewModel to
    /// re-issue requests with, not for anything that renders.
    pub(crate) fn token(&self) -> &AccessToken {
        &self.token
    }

    /// The initials the rail avatar draws, or `None` when this account names
    /// itself in a way that yields no character.
    ///
    /// `ServiceAccount` carries no avatar image — `display_name`, `login`,
    /// `has_plus` and `service_available` are the whole surface — so initials are
    /// the only account-specific mark available without inventing an endpoint.
    pub fn initials(&self) -> Option<String> {
        initials_of(
            self.summary.display_name.as_deref(),
            self.summary.login.as_deref(),
        )
    }

    /// The two lines the account popover's header draws (§7): a name, and a
    /// login below it when there is one worth drawing.
    ///
    /// The login is drawn only when it is present, non-blank *and* different
    /// from the name line. `ServiceAccount::label` already falls back from
    /// `display_name` to `login`, so a login-only account would otherwise print
    /// the same string twice at two sizes — which reads as a rendering fault
    /// rather than as data.
    pub fn identity(&self) -> Identity {
        let name = self.summary.label().map(str::to_string);
        let login = self
            .summary
            .login
            .as_deref()
            .map(str::trim)
            .filter(|login| !login.is_empty())
            .filter(|login| Some(*login) != name.as_deref())
            .map(str::to_string);

        Identity {
            // Reached only when the service returned neither field, which is
            // exactly when `label` returns `None`. It states the fact — there is
            // an account, and the service did not name it — rather than
            // inventing a person.
            name: name.unwrap_or_else(|| UNNAMED_ACCOUNT.to_string()),
            login,
        }
    }
}

/// What the popover header shows when the service named nothing.
pub const UNNAMED_ACCOUNT: &str = "Аккаунт";

/// The account's two identity lines, already resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    /// `None` when there is no login worth a second line.
    pub login: Option<String>,
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn account_of(display_name: Option<&str>, login: Option<&str>) -> Account {
        Account::new(
            ServiceAccount {
                display_name: display_name.map(str::to_string),
                login: login.map(str::to_string),
                has_plus: false,
                service_available: true,
            },
            AccessToken::new("y0_AgAAAABtest"),
        )
    }

    #[test]
    fn both_fields_give_both_lines() {
        let identity = account_of(Some("Анна Ковалёва"), Some("a.kovaleva@yandex.ru")).identity();

        assert_eq!(identity.name, "Анна Ковалёва");
        assert_eq!(identity.login.as_deref(), Some("a.kovaleva@yandex.ru"));
    }

    #[test]
    fn a_login_only_account_does_not_print_it_twice() {
        for display_name in [None, Some(""), Some("   ")] {
            let identity = account_of(display_name, Some("a.kovaleva@yandex.ru")).identity();

            assert_eq!(identity.name, "a.kovaleva@yandex.ru");
            assert_eq!(identity.login, None, "{display_name:?}");
        }
    }

    #[test]
    fn a_name_only_account_draws_one_line() {
        for login in [None, Some(""), Some("  ")] {
            let identity = account_of(Some("Анна Ковалёва"), login).identity();

            assert_eq!(identity.name, "Анна Ковалёва");
            assert_eq!(identity.login, None, "{login:?}");
        }
    }

    #[test]
    fn an_unnamed_account_states_the_fact() {
        let identity = account_of(None, None).identity();

        assert_eq!(identity.name, "Аккаунт");
        assert_eq!(identity.login, None);
    }

    #[test]
    fn the_initials_and_the_name_line_agree() {
        // Both derive from `display_name` then `login`, so the circle can never
        // show a letter the name below it does not start with.
        let account = account_of(None, Some("kovaleva@ya.ru"));

        assert_eq!(account.initials().as_deref(), Some("K"));
        assert!(account.identity().name.starts_with('k'));
    }
}

/// First character of each of the display name's first two words, uppercased;
/// the login's first character when the display name yields nothing.
///
/// A single-word display name gives one initial. The design shows only a
/// two-word name, and inventing a second character — the word's second letter?
/// the login's first? — would be a guess.
fn initials_of(display_name: Option<&str>, login: Option<&str>) -> Option<String> {
    let from_name: String = display_name
        .unwrap_or_default()
        .split_whitespace()
        .take(2)
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect();

    if !from_name.is_empty() {
        return Some(from_name);
    }

    let from_login: String = login
        .unwrap_or_default()
        .chars()
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();

    (!from_login.is_empty()).then_some(from_login)
}

/// Redacts the token. `AccessToken`'s own `Debug` already does, and this keeps
/// that true if the field type ever changes.
impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account")
            .field("summary", &self.summary)
            .field("token", &"<redacted>")
            .finish()
    }
}

/// What the user has to do while sign-in is in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    /// The request has gone out; there is nothing to show the user yet.
    Starting,
    /// Waiting for the user to confirm in their browser.
    AwaitingConfirmation {
        /// Displayed to the user. Not a secret.
        user_code: String,
        verification_url: String,
    },
}

/// The user session.
///
/// An enum rather than a boolean, so illegal states cannot be built: there is no
/// way to be authenticated without an account, and no way to be authenticating
/// without something in flight.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Session {
    #[default]
    Anonymous,
    Authenticating(SignIn),
    Authenticated(Account),
    Failed(SignInFailure),
}

impl Session {
    pub fn is_authenticated(&self) -> bool {
        matches!(self, Self::Authenticated(_))
    }

    pub fn account(&self) -> Option<&Account> {
        match self {
            Self::Authenticated(account) => Some(account),
            _ => None,
        }
    }

    pub fn failure(&self) -> Option<SignInFailure> {
        match self {
            Self::Failed(reason) => Some(*reason),
            _ => None,
        }
    }

    /// The initials the rail avatar draws, or `None` while there is no account
    /// to derive them from — which is also the case for a bound account whose
    /// display name and login both yield no character.
    pub fn initials(&self) -> Option<String> {
        self.account().and_then(Account::initials)
    }

    /// Whether the account holds Plus.
    ///
    /// `false` for every state but `Authenticated`, so nothing claims Plus
    /// speculatively. Read by the Settings account row, which states the Plus
    /// fact, and by the row that gates `"Высокое качество звука"` on it.
    pub fn has_plus(&self) -> bool {
        self.account()
            .is_some_and(|account| account.summary().has_plus)
    }

    // --- The five permitted transitions -----------------------------------
    //
    // Each returns `None` when the move is not one of the five, rather than
    // silently producing a state the machine does not allow. Nothing else in the
    // app assigns to a `Session` field, so these are the whole surface.

    /// `Anonymous → Authenticating`, and `Failed → Authenticating` for a retry.
    #[must_use]
    pub fn begin_sign_in(&self) -> Option<Self> {
        match self {
            Self::Anonymous | Self::Failed(_) => Some(Self::Authenticating(SignIn::Starting)),
            Self::Authenticating(_) | Self::Authenticated(_) => None,
        }
    }

    /// Progress *within* `Authenticating`: the service has told us what to show.
    #[must_use]
    pub fn awaiting_confirmation(&self, user_code: &str, verification_url: &str) -> Option<Self> {
        match self {
            Self::Authenticating(_) => Some(Self::Authenticating(SignIn::AwaitingConfirmation {
                user_code: user_code.to_string(),
                verification_url: verification_url.to_string(),
            })),
            _ => None,
        }
    }

    /// `Authenticating → Authenticated`.
    #[must_use]
    pub fn confirm(&self, account: Account) -> Option<Self> {
        match self {
            Self::Authenticating(_) => Some(Self::Authenticated(account)),
            _ => None,
        }
    }

    /// `Authenticating → Failed`.
    #[must_use]
    pub fn fail(&self, reason: SignInFailure) -> Option<Self> {
        match self {
            Self::Authenticating(_) => Some(Self::Failed(reason)),
            _ => None,
        }
    }

    /// `Authenticated → Anonymous`.
    #[must_use]
    pub fn sign_out(&self) -> Option<Self> {
        match self {
            Self::Authenticated(_) => Some(Self::Anonymous),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Account {
        Account::new(
            ServiceAccount {
                display_name: Some("Ada".to_string()),
                login: Some("ada@ya.ru".to_string()),
                has_plus: true,
                service_available: true,
            },
            AccessToken::new("y0_AgAAAABsecret"),
        )
    }

    fn every_state() -> Vec<Session> {
        vec![
            Session::Anonymous,
            Session::Authenticating(SignIn::Starting),
            Session::Authenticated(account()),
            Session::Failed(SignInFailure::Network),
        ]
    }

    #[test]
    fn a_session_starts_anonymous() {
        assert_eq!(Session::default(), Session::Anonymous);
        assert!(!Session::default().is_authenticated());
    }

    /// The specified transitions, and only those, are permitted.
    #[test]
    fn sign_in_may_begin_only_from_anonymous_or_failed() {
        for state in every_state() {
            let permitted = matches!(state, Session::Anonymous | Session::Failed(_));

            assert_eq!(
                state.begin_sign_in().is_some(),
                permitted,
                "begin_sign_in from {state:?}"
            );
        }
    }

    #[test]
    fn confirming_and_failing_are_only_possible_while_authenticating() {
        for state in every_state() {
            let permitted = matches!(state, Session::Authenticating(_));

            assert_eq!(
                state.confirm(account()).is_some(),
                permitted,
                "confirm from {state:?}"
            );
            assert_eq!(
                state.fail(SignInFailure::Network).is_some(),
                permitted,
                "fail from {state:?}"
            );
        }
    }

    #[test]
    fn signing_out_is_only_possible_while_authenticated() {
        for state in every_state() {
            let permitted = matches!(state, Session::Authenticated(_));

            assert_eq!(
                state.sign_out().is_some(),
                permitted,
                "sign_out from {state:?}"
            );
        }
    }

    #[test]
    fn a_full_sign_in_and_sign_out_round_trip() {
        let session = Session::Anonymous;

        let session = session.begin_sign_in().expect("anonymous may sign in");
        assert_eq!(session, Session::Authenticating(SignIn::Starting));

        let session = session
            .awaiting_confirmation("abcd-efgh", "https://ya.ru/device")
            .expect("progress within authenticating");
        assert!(matches!(
            session,
            Session::Authenticating(SignIn::AwaitingConfirmation { .. })
        ));

        let session = session.confirm(account()).expect("confirmation lands");
        assert!(session.is_authenticated());
        assert!(session.has_plus());

        let session = session.sign_out().expect("authenticated may sign out");
        assert_eq!(session, Session::Anonymous);
    }

    #[test]
    fn a_failed_sign_in_can_be_retried() {
        let session = Session::Failed(SignInFailure::Network);

        assert_eq!(session.failure(), Some(SignInFailure::Network));
        assert!(session.begin_sign_in().is_some());
    }

    #[test]
    fn plus_is_never_claimed_outside_an_authenticated_session() {
        assert!(!Session::Anonymous.has_plus());
        assert!(!Session::Authenticating(SignIn::Starting).has_plus());
        assert!(!Session::Failed(SignInFailure::Service).has_plus());
    }

    #[test]
    fn a_two_word_display_name_gives_two_initials() {
        assert_eq!(
            initials_of(Some("Анна Ковалёва"), Some("a.kovaleva@yandex.ru")),
            Some("АК".to_string())
        );
    }

    /// One word gives one initial: the design shows only a two-word name, and a
    /// second character would have to be invented.
    #[test]
    fn a_single_word_display_name_gives_one_initial() {
        assert_eq!(initials_of(Some("Скриптонит"), None), Some("С".to_string()));
    }

    /// A name of three or more words still gives two.
    #[test]
    fn only_the_first_two_words_contribute() {
        assert_eq!(
            initials_of(Some("Три дня дождя"), None),
            Some("ТД".to_string())
        );
    }

    #[test]
    fn a_missing_display_name_falls_back_to_the_login() {
        assert_eq!(initials_of(None, Some("ada@ya.ru")), Some("A".to_string()));
        assert_eq!(
            initials_of(Some("   "), Some("ada@ya.ru")),
            Some("A".to_string())
        );
    }

    /// Neither field yields a character: the avatar draws the placeholder, so
    /// the derivation has to say so rather than return an empty string.
    #[test]
    fn no_usable_field_yields_nothing() {
        assert_eq!(initials_of(None, None), None);
        assert_eq!(initials_of(Some(""), Some("")), None);
    }

    /// No account at all is the same answer, reached through the session.
    #[test]
    fn an_absent_account_has_no_initials() {
        assert_eq!(Session::Anonymous.initials(), None);
        assert_eq!(Session::Authenticating(SignIn::Starting).initials(), None);
        assert_eq!(
            Session::Authenticated(account()).initials(),
            Some("A".to_string())
        );
    }

    #[test]
    fn the_session_debug_does_not_leak_the_token() {
        let session = Session::Authenticated(account());

        assert!(!format!("{session:?}").contains("y0_AgAAAABsecret"));
    }
}
