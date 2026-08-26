use keyring::{Entry, Error as KeyringError};
use thiserror::Error;

use crate::token::AccessToken;

/// Keychain service name. Namespaced so it cannot collide with another app's
/// entry for the same user.
const SERVICE: &str = "dev.lovestars.music.yandex";
const ACCOUNT: &str = "oauth-access-token";

#[derive(Debug, Error)]
pub enum StorageError {
    /// The platform has no usable credential store, or it refused to open.
    /// Sign-in still works — it just will not survive a restart.
    #[error("the system keychain is unavailable")]
    Unavailable(#[source] KeyringError),

    /// The store exists but rejected this operation.
    #[error("the system keychain refused the operation")]
    Refused(#[source] KeyringError),
}

/// The OAuth token at rest, in the OS keychain.
///
/// Never a file in the repository, never `.env` — which holds development
/// configuration, not user credentials — and never a log line.
///
/// Every operation opens its own entry rather than holding one, so each call is
/// self-contained and can be moved wholesale onto a background executor without
/// the caller worrying whether the platform handle is `Send`.
pub struct TokenStore;

impl TokenStore {
    /// The stored token, or `None` when nothing has been stored yet.
    ///
    /// "Nothing stored" is an ordinary first-run outcome, so it is `Ok(None)`
    /// rather than an error every caller has to pattern-match out of the way.
    pub fn load() -> Result<Option<AccessToken>, StorageError> {
        match Self::entry()?.get_password() {
            Ok(value) => Ok(Some(AccessToken::new(value))),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(StorageError::Refused(error)),
        }
    }

    pub fn save(token: &AccessToken) -> Result<(), StorageError> {
        Self::entry()?
            .set_password(token.expose())
            .map_err(StorageError::Refused)
    }

    /// Remove the token. Removing one that is already absent succeeds.
    pub fn clear() -> Result<(), StorageError> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(StorageError::Refused(error)),
        }
    }

    /// Whether this machine has a credential store at all. Used to decide
    /// whether to tell the user their session will not persist.
    pub fn is_available() -> bool {
        Self::entry().is_ok()
    }

    fn entry() -> Result<Entry, StorageError> {
        Entry::new(SERVICE, ACCOUNT).map_err(StorageError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opening an entry does not read the secret, so this raises no prompt.
    #[test]
    fn availability_is_answerable_without_reading_a_secret() {
        let _ = TokenStore::is_available();
    }

    // There is deliberately no test that reads or writes a real entry. On macOS
    // a test binary reading an item another binary created raises a keychain
    // permission prompt, which would hang `cargo test`.
}
