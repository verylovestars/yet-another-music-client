use thiserror::Error;
use yandex_music::error::ClientError;

/// Everything this crate can fail with.
///
/// The variants exist so callers can branch: "the network is down" and "your
/// token was rejected" must never render the same message.
#[derive(Debug, Error)]
pub enum ApiError {
    /// The credentials or token were rejected.
    #[error("the account credentials were rejected")]
    BadCredentials,

    /// Yandex wants a second factor, which is answered in its own web UI.
    #[error("a second authentication factor is required")]
    SecondFactorRequired,

    /// The token was valid once and no longer is.
    #[error("the session has expired")]
    Expired,

    /// The user declined the sign-in request.
    #[error("the sign-in request was denied")]
    Denied,

    /// The sign-in request was not confirmed before it timed out.
    #[error("the sign-in request expired before it was confirmed")]
    AuthorizationExpired,

    /// The request never reached the service.
    #[error("the service could not be reached")]
    Network(#[source] reqwest::Error),

    /// The service was reached and answered with a failure.
    #[error("the service reported an error: {0}")]
    Service(String),

    /// The request needs an account bound to the session and there is none. The
    /// request is *not* issued — this is refused before it goes out.
    #[error("this request requires a signed-in account")]
    RequiresAccount,

    /// Required configuration is absent. See `.env.example`.
    #[error("{0}")]
    Configuration(String),
}

impl From<reqwest::Error> for ApiError {
    fn from(error: reqwest::Error) -> Self {
        // A response the service produced is a service error; anything earlier
        // — DNS, TLS, connect, timeout — is a connectivity failure.
        if error.is_status() || error.is_decode() {
            Self::Service(error.status().map_or_else(
                || "malformed response".to_string(),
                |status| status.to_string(),
            ))
        } else {
            Self::Network(error)
        }
    }
}

impl From<ClientError> for ApiError {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::RequestError { error } => Self::from(error),
            ClientError::YandexMusicError { error } => match error.name.as_str() {
                // The Music API reports an unusable token this way rather than
                // with a distinct HTTP status.
                "session-expired" => Self::Expired,
                "not-authorized" | "unauthorized" => Self::BadCredentials,
                other => Self::Service(other.to_string()),
            },
            ClientError::JsonParseError { .. }
            | ClientError::XmlParseError { .. }
            | ClientError::InvalidHeader { .. } => {
                Self::Service("the response could not be parsed".to_string())
            }
        }
    }
}

/// The reason a sign-in did not succeed, in the terms the UI branches on.
///
/// Separate from [`ApiError`] because session state has to be `Clone` and
/// comparable, which `reqwest::Error` is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    BadCredentials,
    SecondFactorRequired,
    Expired,
    Denied,
    Network,
    Service,
    Configuration,
}

impl AuthFailure {
    /// One sentence the user can act on.
    pub fn message(self) -> &'static str {
        match self {
            Self::BadCredentials => "That account could not be signed in. Try again.",
            Self::SecondFactorRequired => {
                "Yandex needs a second confirmation step. Finish it in the browser, then retry."
            }
            Self::Expired => "The sign-in request timed out. Start it again.",
            Self::Denied => "The sign-in request was declined.",
            Self::Network => "No connection to the service. Check your network and retry.",
            Self::Service => "The service is not responding correctly. Try again later.",
            Self::Configuration => {
                "Sign-in is not configured. Copy .env.example to .env and set the OAuth client."
            }
        }
    }

    /// Whether retrying could plausibly succeed without the user changing
    /// something outside the app.
    pub fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::Network | Self::Service | Self::Expired | Self::SecondFactorRequired
        )
    }
}

impl From<&ApiError> for AuthFailure {
    fn from(error: &ApiError) -> Self {
        match error {
            ApiError::BadCredentials => Self::BadCredentials,
            ApiError::SecondFactorRequired => Self::SecondFactorRequired,
            ApiError::Expired | ApiError::AuthorizationExpired => Self::Expired,
            ApiError::Denied => Self::Denied,
            ApiError::Network(_) => Self::Network,
            ApiError::Configuration(_) => Self::Configuration,
            // An account-bound request refused while anonymous is a programming
            // error rather than a sign-in outcome, but it is not worth panicking
            // over in a UI callback.
            ApiError::Service(_) | ApiError::RequiresAccount => Self::Service,
        }
    }
}

impl From<ApiError> for AuthFailure {
    fn from(error: ApiError) -> Self {
        Self::from(&error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_and_credential_failures_read_differently() {
        assert_ne!(
            AuthFailure::Network.message(),
            AuthFailure::BadCredentials.message()
        );
    }

    #[test]
    fn every_failure_has_a_message() {
        let all = [
            AuthFailure::BadCredentials,
            AuthFailure::SecondFactorRequired,
            AuthFailure::Expired,
            AuthFailure::Denied,
            AuthFailure::Network,
            AuthFailure::Service,
            AuthFailure::Configuration,
        ];

        for failure in all {
            assert!(!failure.message().is_empty(), "{failure:?} has no message");
        }
    }

    #[test]
    fn bad_credentials_are_not_retryable_but_the_network_is() {
        assert!(!AuthFailure::BadCredentials.is_retryable());
        assert!(AuthFailure::Network.is_retryable());
    }

    #[test]
    fn a_rejected_token_maps_to_expired_not_a_network_failure() {
        let error = ApiError::Expired;

        assert_eq!(AuthFailure::from(&error), AuthFailure::Expired);
    }
}
